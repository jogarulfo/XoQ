#!/usr/bin/env bash
# On the GPU PC: build the client, allow it to bind ports 502-504, install the xArm SDK.
# Clone with: git clone https://github.com/jogarulfo/XoQ.git  (this is xarm-lite6/ inside a fork of XoQ).
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
command -v cargo >/dev/null || curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
source "$HOME/.cargo/env" 2>/dev/null || true
(cd "$HERE/../xarm-bridge" && cargo build --release --bin xarm-bridge-client)
BIN="$HERE/../xarm-bridge/target/release/xarm-bridge-client"
sudo setcap 'cap_net_bind_service=+ep' "$BIN"   # ports <1024 without root
pip install -U xarm-python-sdk opencv-python numpy
echo "Done. Run:  XARM_BRIDGE_TOKEN=<token> $BIN <server-id>"
