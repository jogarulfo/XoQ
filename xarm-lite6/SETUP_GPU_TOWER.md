# Handoff: install the GPU-side bridge on the RTX tower

You are a Claude Code session on the **GPU tower (RTX)**. Your job is to install and verify the
GPU-PC side of this project. Read `README.md` first for the full architecture.

## Context (short)
- A UFactory **Lite 6** arm is plugged by Ethernet into a **Lenovo laptop** (arm IP `192.168.1.185`).
- The Lenovo runs `xarm-bridge-server`, which tunnels the arm's TCP ports (502-504, 30000-30003, 18333)
  over **XoQ / iroh P2P QUIC**. Optionally it also runs XoQ `camera-server` for cameras.
- On this tower, `xarm-bridge-client` listens on `127.0.0.1:<same ports>`, so the stock xArm SDK,
  LeRobot or a policy just uses `XArmAPI("127.0.0.1")`.
- This folder is `xarm-lite6/` inside `jogarulfo/XoQ`, a fork of `haixuanTao/XoQ`. The bridge builds against the XoQ crate at the repo root (`path = "../.."`).
- Status: tested end to end only on loopback with a fake arm. **Never tested against the real arm.**

## What you need from the user
Ask the user for these. Do not guess them, and never commit them:
1. **Server ID**: printed by `./lenovo/run_server.sh` on the Lenovo (also in `~/.config/xarm-bridge/xarm_bridge_server_id.txt` there).
2. **Token**: printed by the same script (`~/.config/xarm-bridge/token` on the Lenovo).
3. Optionally, a **camera server ID** if a camera is plugged into the Lenovo.

## Steps
1. **Check the machine**: `nvidia-smi`, `python3 --version` (3.10+), `git`, `cc`/`build-essential`, `pkg-config`.
   Install missing build tools with apt only after telling the user (it needs sudo).
2. **Get the code** (if not already here): `git clone https://github.com/jogarulfo/XoQ.git && cd XoQ/xarm-lite6`. Run every command below from `xarm-lite6/`.
3. **Python env**: create a venv (`python3 -m venv .venv && source .venv/bin/activate`) so the system Python stays clean.
4. **Build and install**: `./gpu_pc/install_client.sh`.
   It installs rustup if missing, builds `xarm-bridge-client` (release), runs `sudo setcap cap_net_bind_service`
   so the binary can bind ports <1024, and pip installs `xarm-python-sdk opencv-python numpy`.
   Note: `setcap` is lost on every rebuild. Rerun it after `cargo build`.
5. **PyTorch with CUDA**, for the policy: install the wheel that matches the driver's CUDA version shown by `nvidia-smi`
   (see pytorch.org), then check it: `python -c "import torch; print(torch.cuda.is_available(), torch.cuda.get_device_name(0))"`.
   Install `lerobot` only if the user wants it.
   For a Lenovo camera: `pip install xoq-opencv`.
6. **Connect**: `XARM_BRIDGE_TOKEN=<token> xarm-bridge/target/release/xarm-bridge-client <server-id>`.
   Keep it running (tmux or a second terminal). Check the log: it should say whether the link is direct or relayed.
   Relay fallback goes through `cdn.1ms.ai:3341`. Direct is much better, so prefer the same LAN or Tailscale.
7. **Check the arm without moving it**:
   ```bash
   python -c "from xarm.wrapper import XArmAPI; a=XArmAPI('127.0.0.1'); print(a.version, a.angles, a.state); a.disconnect()"
   ```
   It should print the firmware version and joint angles.
8. **Measure latency and jitter**: time about 200 calls to `arm.get_servo_angle()` and report p50/p95/max RTT to the user.
   Note whether this tower is on Ethernet or WiFi (WiFi adds 3 to 90 ms of jitter).

## Safety rules (strict)
- **Do not run anything that moves the arm** (`teleop_keyboard.py`, `inference_loop.py`, any `set_*` motion call)
  unless the user has explicitly confirmed they are next to the arm with the E-stop in reach.
- The first motion test is `python gpu_pc/teleop_keyboard.py` at low speed. Then `inference_loop.py`, starting with
  the stub `Policy` (it holds position), the default `--max-step-deg 2`, and a short `--seconds 10`.
- Do not raise `--max-step-deg` or `--hz` without asking.

## Done when
- `xarm-bridge-client` connects, the SDK reads the arm's state through `127.0.0.1`, and CUDA works in torch.
- Report to the user: whether the link is direct or relayed, the RTT p50/p95/max, the GPU name, and any problems.
- Optional: offer a systemd user service for the client (reads the token from `~/.config/xarm-bridge/token`, chmod 600).
