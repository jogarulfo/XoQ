//! Runs on the GPU PC. Listens on <bind>:<port> for every xArm port and
//! tunnels each TCP connection to the bridge server over XoQ/iroh.
//! Then just use the stock SDK: `XArmAPI("127.0.0.1")`.

use anyhow::{bail, Result};
use clap::Parser;
use std::{sync::Arc, time::Duration};
use tokio::{
    net::{TcpListener, TcpStream},
    sync::Mutex,
};
use xarm_bridge::*;
use xoq::iroh::{IrohClientBuilder, IrohConnection};

#[derive(Parser, Debug)]
#[command(about = "xArm / Lite 6 TCP bridge client (XoQ iroh P2P)")]
struct Args {
    /// Server ID printed by xarm-bridge-server
    server_id: String,
    /// Local address to listen on (the SDK connects here)
    #[arg(long, default_value = "127.0.0.1")]
    bind: String,
    /// Ports to expose locally (must be allowed by the server)
    #[arg(long, default_value = "502,503,504,30000-30003,18333")]
    ports: String,
    /// Shared secret (or env XARM_BRIDGE_TOKEN)
    #[arg(long, env = "XARM_BRIDGE_TOKEN", default_value = "")]
    token: String,
    /// Iroh relay URL. Defaults to XoQ's relay.
    #[arg(long)]
    iroh_relay: Option<String>,
}

struct Link {
    server_id: String,
    relay: Option<String>,
    conn: Mutex<Option<Arc<IrohConnection>>>,
}

impl Link {
    async fn connect(&self) -> Result<Arc<IrohConnection>> {
        let mut b = IrohClientBuilder::new().alpn(ALPN);
        if let Some(r) = &self.relay {
            b = b.relay_url(r.clone());
        }
        let c = Arc::new(b.connect_str(&self.server_id).await?);
        tracing::info!("Connected to bridge server {}", self.server_id);
        Ok(c)
    }

    /// Get a live connection, (re)connecting if needed.
    async fn get(&self, force_new: bool) -> Result<Arc<IrohConnection>> {
        let mut g = self.conn.lock().await;
        if let Some(c) = g.as_ref() {
            if !force_new && c.connection().close_reason().is_none() {
                return Ok(c.clone());
            }
        }
        *g = None;
        let c = self.connect().await?;
        *g = Some(c.clone());
        Ok(c)
    }

    async fn open_stream(&self) -> Result<xoq::iroh::IrohStream> {
        let c = self.get(false).await?;
        match c.open_stream().await {
            Ok(s) => Ok(s),
            Err(e) => {
                tracing::warn!("open stream failed ({e}), reconnecting");
                self.get(true).await?.open_stream().await
            }
        }
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    init_tracing();
    let args = Args::parse();
    let ports = parse_ports(&args.ports)?;
    let token = Arc::new(args.token.clone());
    let link = Arc::new(Link {
        server_id: args.server_id.clone(),
        relay: args.iroh_relay.clone(),
        conn: Mutex::new(None),
    });

    // Connect eagerly so problems surface at startup, and NAT hole-punching
    // is done before the SDK's (short) connect timeouts kick in.
    if let Err(e) = link.get(false).await {
        tracing::warn!("Initial connect failed: {e:#} (will retry on demand)");
    }

    let mut listeners = Vec::new();
    for &port in &ports {
        let l = match TcpListener::bind((args.bind.as_str(), port)).await {
            Ok(l) => l,
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => bail!(
                "cannot bind {}:{port}: permission denied. Ports <1024 (502-504) need:\n  \
                 sudo setcap 'cap_net_bind_service=+ep' $(which xarm-bridge-client)\n\
                 or: sudo sysctl -w net.ipv4.ip_unprivileged_port_start=0",
                args.bind
            ),
            Err(e) => bail!("cannot bind {}:{port}: {e}", args.bind),
        };
        listeners.push((port, l));
    }

    println!();
    println!("  xArm bridge client ready — arm is now at {}", args.bind);
    println!("  Python:  from xarm.wrapper import XArmAPI; arm = XArmAPI('{}')", args.bind);
    println!();

    let mut tasks = Vec::new();
    for (port, l) in listeners {
        let (link, token) = (link.clone(), token.clone());
        tasks.push(tokio::spawn(async move {
            loop {
                let (tcp, peer) = match l.accept().await {
                    Ok(x) => x,
                    Err(e) => {
                        tracing::warn!("accept on {port}: {e}");
                        tokio::time::sleep(Duration::from_millis(100)).await;
                        continue;
                    }
                };
                let (link, token) = (link.clone(), token.clone());
                tokio::spawn(async move {
                    if let Err(e) = handle_local(tcp, port, &link, &token).await {
                        tracing::warn!("{peer} -> :{port}: {e:#}");
                    }
                });
            }
        }));
    }
    tokio::select! {
        _ = futures_all(tasks) => {}
        _ = tokio::signal::ctrl_c() => tracing::info!("Ctrl-C, exiting"),
    }
    Ok(())
}

async fn futures_all(tasks: Vec<tokio::task::JoinHandle<()>>) {
    for t in tasks {
        let _ = t.await;
    }
}

async fn handle_local(tcp: TcpStream, port: u16, link: &Link, token: &str) -> Result<()> {
    let stream = link.open_stream().await?;
    let (mut send, mut recv) = stream.split();
    write_header(&mut send, port, token).await?;
    let mut status = [0u8; 1];
    tokio::time::timeout(Duration::from_secs(5), recv.read_exact(&mut status)).await??;
    if status[0] != STATUS_OK {
        bail!("server refused :{port}: {}", status_str(status[0]));
    }
    tracing::info!("tunnel open :{port}");
    let (up, down) = pipe(tcp, recv, send).await?;
    tracing::info!("tunnel closed :{port} (sdk->arm {up} B, arm->sdk {down} B)");
    Ok(())
}
