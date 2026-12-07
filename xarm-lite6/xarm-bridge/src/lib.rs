//! TCP-over-XoQ tunnel for UFactory arms (Lite 6 / xArm).
//!
//! One iroh QUIC connection between client and server; every local TCP
//! connection the xArm SDK opens becomes one bidirectional QUIC stream.
//!
//! Stream header (client -> server):
//!   b"XARM" | u8 version | u16 BE target port | u16 BE token len | token bytes
//! Server reply: one status byte (see `STATUS_*`), then raw bytes both ways.

use anyhow::{bail, Result};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

pub const ALPN: &[u8] = b"xoq/tcp/0";
pub const MAGIC: &[u8; 4] = b"XARM";
pub const VERSION: u8 = 1;

pub const STATUS_OK: u8 = 0;
pub const STATUS_BAD_TOKEN: u8 = 1;
pub const STATUS_PORT_NOT_ALLOWED: u8 = 2;
pub const STATUS_ARM_UNREACHABLE: u8 = 3;

/// Ports the xArm Python SDK / UFactory Studio use.
/// 502 control, 503 secondary control, 504 gcode, 30000-30003 reports, 18333 Studio web UI.
pub const DEFAULT_PORTS: &[u16] = &[502, 503, 504, 30000, 30001, 30002, 30003, 18333];

pub fn status_str(s: u8) -> &'static str {
    match s {
        STATUS_OK => "ok",
        STATUS_BAD_TOKEN => "bad token",
        STATUS_PORT_NOT_ALLOWED => "port not allowed by server",
        STATUS_ARM_UNREACHABLE => "server could not reach the arm",
        _ => "unknown status",
    }
}

pub fn parse_ports(s: &str) -> Result<Vec<u16>> {
    let mut out = Vec::new();
    for part in s.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        if let Some((a, b)) = part.split_once('-') {
            let (a, b): (u16, u16) = (a.parse()?, b.parse()?);
            if a > b {
                bail!("bad port range {part}");
            }
            out.extend(a..=b);
        } else {
            out.push(part.parse()?);
        }
    }
    Ok(out)
}

pub async fn write_header<W: AsyncWrite + Unpin>(w: &mut W, port: u16, token: &str) -> Result<()> {
    let mut buf = Vec::with_capacity(9 + token.len());
    buf.extend_from_slice(MAGIC);
    buf.push(VERSION);
    buf.extend_from_slice(&port.to_be_bytes());
    buf.extend_from_slice(&(token.len() as u16).to_be_bytes());
    buf.extend_from_slice(token.as_bytes());
    w.write_all(&buf).await?;
    Ok(())
}

/// Returns (port, token).
pub async fn read_header<R: AsyncRead + Unpin>(r: &mut R) -> Result<(u16, String)> {
    let mut fixed = [0u8; 9];
    r.read_exact(&mut fixed).await?;
    if &fixed[..4] != MAGIC {
        bail!("bad magic");
    }
    if fixed[4] != VERSION {
        bail!("unsupported protocol version {}", fixed[4]);
    }
    let port = u16::from_be_bytes([fixed[5], fixed[6]]);
    let tlen = u16::from_be_bytes([fixed[7], fixed[8]]) as usize;
    if tlen > 1024 {
        bail!("token too long");
    }
    let mut token = vec![0u8; tlen];
    r.read_exact(&mut token).await?;
    Ok((port, String::from_utf8_lossy(&token).into_owned()))
}

/// Constant-time-ish comparison so the token isn't trivially timing-leaked.
pub fn token_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Shovel bytes both ways between a TCP socket and a QUIC stream until both
/// directions close (or either errors). Returns (tcp->quic, quic->tcp) bytes.
pub async fn pipe<QR, QW>(tcp: tokio::net::TcpStream, mut q_recv: QR, mut q_send: QW) -> Result<(u64, u64)>
where
    QR: AsyncRead + Unpin,
    QW: AsyncWrite + Unpin,
{
    tcp.set_nodelay(true)?;
    let (mut t_read, mut t_write) = tcp.into_split();
    let up = async {
        let n = tokio::io::copy(&mut t_read, &mut q_send).await?;
        q_send.shutdown().await?; // QUIC FIN
        anyhow::Ok(n)
    };
    let down = async {
        let n = tokio::io::copy(&mut q_recv, &mut t_write).await?;
        t_write.shutdown().await?;
        anyhow::Ok(n)
    };
    tokio::try_join!(up, down)
}

pub fn init_tracing() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,iroh=warn,xoq=info,netlink_packet_route=error,portmapper=error,iroh::net_report=error".into()),
        )
        .init();
}
