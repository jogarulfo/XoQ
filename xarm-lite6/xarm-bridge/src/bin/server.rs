//! Runs on the machine physically wired to the arm (the Lenovo).
//! Accepts XoQ/iroh connections and forwards each stream to <arm-ip>:<port>.

use anyhow::Result;
use clap::Parser;
use std::{path::PathBuf, sync::Arc, time::Duration};
use tokio::{io::AsyncWriteExt, net::TcpStream};
use xarm_bridge::*;
use xoq::iroh::IrohServerBuilder;

#[derive(Parser, Debug)]
#[command(about = "xArm / Lite 6 TCP bridge server (XoQ iroh P2P)")]
struct Args {
    /// IP of the arm control box (UFactory default is 192.168.1.185 — check the label on the box)
    #[arg(long, default_value = "192.168.1.185")]
    arm_ip: String,
    /// Ports clients may tunnel to (comma list / ranges)
    #[arg(long, default_value = "502,503,504,30000-30003,18333")]
    ports: String,
    /// Shared secret clients must present (or env XARM_BRIDGE_TOKEN). Strongly recommended.
    #[arg(long, env = "XARM_BRIDGE_TOKEN", default_value = "")]
    token: String,
    /// Directory holding the persistent identity key (keeps the server ID stable across restarts)
    #[arg(long, default_value = ".")]
    key_dir: PathBuf,
    /// Iroh relay URL (used for NAT traversal / fallback). Defaults to XoQ's relay.
    #[arg(long)]
    iroh_relay: Option<String>,
}

#[tokio::main]
async fn main() -> Result<()> {
    init_tracing();
    let args = Args::parse();
    let ports = Arc::new(parse_ports(&args.ports)?);
    let token = Arc::new(args.token.clone());
    let arm_ip = Arc::new(args.arm_ip.clone());

    if token.is_empty() {
        tracing::warn!("No --token set: anyone who learns the server ID can drive the arm!");
    }

    // Quick reachability probe — purely informational.
    match tokio::time::timeout(Duration::from_secs(2), TcpStream::connect((arm_ip.as_str(), 502))).await {
        Ok(Ok(_)) => tracing::info!("Arm reachable at {}:502", arm_ip),
        _ => tracing::warn!(
            "Arm NOT reachable at {}:502 yet (cable / IP / subnet?). Will keep trying per connection.",
            arm_ip
        ),
    }

    std::fs::create_dir_all(&args.key_dir)?;
    let key_path = args.key_dir.join(".xarm_bridge_server_key");
    let mut b = IrohServerBuilder::new().alpn(ALPN).identity_path(&key_path);
    if let Some(r) = &args.iroh_relay {
        b = b.relay_url(r.clone());
    }
    let server = b.bind().await?;
    let id = server.id().to_string();
    std::fs::write(args.key_dir.join("xarm_bridge_server_id.txt"), format!("{id}\n"))?;

    println!();
    println!("  xArm bridge server ready");
    println!("  Server ID : {id}");
    println!("  Arm       : {arm_ip}  ports {:?}", ports);
    println!("  On the GPU PC run:  xarm-bridge-client {id} --token <same token>");
    println!();

    while let Some(conn) = server.accept().await? {
        let remote = conn.remote_id();
        tracing::info!("Peer connected: {remote}");
        let (ports, token, arm_ip) = (ports.clone(), token.clone(), arm_ip.clone());
        tokio::spawn(async move {
            let conn = Arc::new(conn);
            loop {
                let stream = match conn.accept_stream().await {
                    Ok(s) => s,
                    Err(e) => {
                        tracing::info!("Peer {remote} gone: {e}");
                        break;
                    }
                };
                let (ports, token, arm_ip, conn) = (ports.clone(), token.clone(), arm_ip.clone(), conn.clone());
                tokio::spawn(async move {
                    let _keep = conn; // keep connection alive while stream runs
                    if let Err(e) = handle_stream(stream, &ports, &token, &arm_ip).await {
                        tracing::warn!("stream error: {e:#}");
                    }
                });
            }
        });
    }
    Ok(())
}

async fn handle_stream(stream: xoq::iroh::IrohStream, ports: &[u16], token: &str, arm_ip: &str) -> Result<()> {
    let (mut send, mut recv) = stream.split();
    let (port, given) = read_header(&mut recv).await?;

    if !token_eq(&given, token) {
        send.write_all(&[STATUS_BAD_TOKEN]).await?;
        let _ = send.shutdown().await;
        anyhow::bail!("rejected stream: bad token");
    }
    if !ports.contains(&port) {
        send.write_all(&[STATUS_PORT_NOT_ALLOWED]).await?;
        let _ = send.shutdown().await;
        anyhow::bail!("rejected stream: port {port} not allowed");
    }
    let tcp = match tokio::time::timeout(Duration::from_secs(3), TcpStream::connect((arm_ip, port))).await {
        Ok(Ok(t)) => t,
        Ok(Err(e)) => {
            send.write_all(&[STATUS_ARM_UNREACHABLE]).await?;
            let _ = send.shutdown().await;
            anyhow::bail!("connect {arm_ip}:{port}: {e}");
        }
        Err(_) => {
            send.write_all(&[STATUS_ARM_UNREACHABLE]).await?;
            let _ = send.shutdown().await;
            anyhow::bail!("connect {arm_ip}:{port}: timeout");
        }
    };
    send.write_all(&[STATUS_OK]).await?;
    tracing::info!("tunnel open -> {arm_ip}:{port}");
    let (up, down) = pipe(tcp, recv, send).await?;
    tracing::info!("tunnel closed {arm_ip}:{port} (arm->peer {up} B, peer->arm {down} B)");
    Ok(())
}
