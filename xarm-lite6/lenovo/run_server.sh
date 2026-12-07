#!/usr/bin/env bash
# Start the bridge on the Lenovo. Token is read from ~/.config/xarm-bridge/token (created on first run).
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
BIN="$HERE/../xarm-bridge/target/release/xarm-bridge-server"
CONF="$HOME/.config/xarm-bridge"; mkdir -p "$CONF"
[ -f "$CONF/token" ] || { head -c 24 /dev/urandom | base64 | tr -d '/+=' > "$CONF/token"; chmod 600 "$CONF/token"; }
export XARM_BRIDGE_TOKEN="$(cat "$CONF/token")"
echo "Token (copy to the GPU PC): $XARM_BRIDGE_TOKEN"
exec "$BIN" --arm-ip "${ARM_IP:-192.168.1.185}" --key-dir "$CONF" "$@"
