# Prompt for the Claude session on the RTX tower: build test + remote camera test

Paste this into Claude Code on the tower, followed by the camera server ID the user gives you:

---

You are on the **GPU tower (RTX)**. Run a **first smoke test** of `xarm-lite6/` from the `jogarulfo/XoQ` repo
(a fork of XoQ). **No robot arm is involved in this test. Never run any script that moves an arm.**

Another computer (a Lenovo ThinkPad) is running XoQ `camera-server` on a USB camera (640x480, JPEG mode, over iroh P2P).
The user will give you its **camera server ID** (a 64-character hex string).

## 1. Get the code
```bash
git clone https://github.com/jogarulfo/XoQ.git && cd XoQ
```
(If it's already cloned, run `git pull`.)

## 2. Build test
1. Check the toolchain: `cargo --version` (otherwise install rustup), `cc`, `pkg-config`, `python3 --version` (3.10+), `nvidia-smi`.
   Ask before any `sudo apt install`.
2. Build the bridge:
   `cd xarm-lite6/xarm-bridge && cargo build --release`
   Expected: `target/release/xarm-bridge-client` and `xarm-bridge-server`.
3. Check the binary runs: `./target/release/xarm-bridge-client --help`.
4. Build the camera client example at the repo root:
   `cd ../.. && cargo build --release --example camera_client --features camera-remote`
   (If that fails, read the `[[example]] camera_client` entry in the root `Cargo.toml` to see which features it needs.)
5. Report any build error to the user with its full text. If a system library is missing, say which `apt` package provides it.

## 3. Remote camera test (stream from the ThinkPad)
1. Check the relay from this machine: `curl -m 8 -sS -o /dev/null -w '%{http_code}\n' https://cdn.1ms.ai:3341/`.
   It was **unreachable from the ThinkPad** when this was written ("relay timeout, starting without relay").
   XoQ clients look up the server only by its ID through this relay, so if the relay is down the connection will
   probably fail even on the same LAN. If it fails, report that and do not try to fix it here.
2. Rust check:
   `RUST_LOG=info ./target/release/examples/camera_client <camera-server-id>`
   It should print frames arriving (size and count). Let it run about 10 s, then stop it with Ctrl-C.
3. Python check:
   ```bash
   python3 -m venv .venv && source .venv/bin/activate
   pip install -U pip maturin numpy opencv-python
   (cd packages/cv2 && maturin develop --release)      # builds xoq_cv2 from this exact source
   python - <<'EOF'
   import time, xoq_cv2
   cap = xoq_cv2.VideoCapture("<camera-server-id>")
   n, t0, shape = 0, time.time(), None
   while time.time() - t0 < 10:
       ok, f = cap.read()
       if ok: n += 1; shape = f.shape
   print(f"frames={n} fps={n/10:.1f} shape={shape}")
   EOF
   ```
   Expected: roughly 25-30 fps at shape `(480, 640, 3)`.
4. Optional: save one frame with `cv2.imwrite("frame.png", f)` and show it to the user.

## 4. Report to the user
- Build: passed or failed (with errors), and the Rust and GPU versions (`rustc -V`, `nvidia-smi` GPU name).
- Relay: reachable or not.
- Camera: connected or not, connection type if the logs show it (direct or relay), fps and frame shape.
- Anything that should change in `xarm-lite6/README.md` or the scripts.

Next step after this passes: `xarm-lite6/SETUP_GPU_TOWER.md` (arm bridge, still no motion until the user confirms).
