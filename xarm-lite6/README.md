# Lite 6 over XoQ — teleop & remote inference

```
 Lite 6 control box ──Ethernet (USB-Eth adapter)──► LENOVO                    GPU PC
   192.168.1.185                               xarm-bridge-server  ◄─iroh P2P QUIC─►  xarm-bridge-client
   ports 502-504, 30000-30003, 18333           (+ XoQ camera-server)                   listens on 127.0.0.1:<same ports>
                                                                                       └─ xarm SDK / LeRobot / your policy:
                                                                                          XArmAPI("127.0.0.1")
```

The Lite 6 doesn't use a serial/CAN port. Its control box speaks TCP (xArm SDK).
XoQ ships serial/CAN/camera/audio bridges, but no TCP bridge. So `xarm-bridge/` is a small TCP-over-XoQ
tunnel built on XoQ's iroh transport (`xoq::iroh`, ALPN `xoq/tcp/0`). Each TCP connection the SDK opens
becomes a QUIC stream. The SDK needs no changes: you point it at `127.0.0.1`.
A shared token protects it, because anyone with the server ID could otherwise drive the arm.

## 1. Lenovo (arm side)

```bash
# plug the arm's Ethernet (via your USB-Ethernet adapter) and power the control box, then:
./lenovo/setup_arm_link.sh                 # static 192.168.1.100/24 on the wired iface, pings the arm
                                           # (args: [iface] [arm_ip] if the defaults are wrong)
./lenovo/run_server.sh                     # prints Server ID + token
# or run at boot:  ./lenovo/install_service.sh
```

Server ID: `~/.config/xarm-bridge/xarm_bridge_server_id.txt`. Token: `~/.config/xarm-bridge/token`.
The ID stays the same across restarts.

Cameras plugged into the Lenovo (optional, for inference). First build it at the repo root: `(cd .. && cargo build --release --bin camera-server)`
```bash
../target/release/camera-server --list
../target/release/camera-server 2 --key-dir ~/.config/xarm-bridge   # prints a camera server ID
```

## 2. GPU PC

Setting it up with Claude Code? Open a session on the GPU PC and point it at `SETUP_GPU_TOWER.md`.

```bash
git clone https://github.com/jogarulfo/XoQ.git && cd XoQ/xarm-lite6   # this folder lives inside a fork of XoQ
./gpu_pc/install_client.sh                 # builds client, setcap for ports 502-504, pip installs SDK
XARM_BRIDGE_TOKEN=<token> xarm-bridge/target/release/xarm-bridge-client <server-id>
```

Then in another terminal:
```bash
python gpu_pc/teleop_keyboard.py           # keyboard cartesian jog, gripper o/c
python gpu_pc/inference_loop.py --camera xoq:<camera-server-id>    # or --camera 0 for a local cam
```
Put your model into `Policy` in `inference_loop.py`.
LeRobot or anything else built on `xarm-python-sdk` also works if you give it IP `127.0.0.1`.

## Notes
- **Use Ethernet on both PCs if you can.** XoQ's own measurements: WiFi adds 3–90 ms jitter, Ethernet stays around 2 ms.
  Servo mode (`set_servo_angle_j`) is sensitive to jitter.
- Safety: teleop sends every velocity with `duration=0.2s`, so the arm stops on its own if the link drops.
  Inference clamps each joint step (`--max-step-deg`, default 2°).
  Keep the physical E-stop within reach.
- If the two PCs can't reach each other directly, iroh falls back to the relay (`cdn.1ms.ai:3341` by default).
  Use `--iroh-relay <url>` on both sides to choose another relay.
  On the same LAN or Tailscale, they connect directly.
- Tested here: a loopback end-to-end test with a fake arm. It covered data integrity, ports, bad-token rejection
  and about 0.2 ms of added round-trip time. It has not run against the real arm yet.
