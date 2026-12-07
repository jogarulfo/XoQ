#!/usr/bin/env bash
# Install as a systemd *user* service that starts at boot (survives logout).
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
mkdir -p ~/.config/systemd/user
cat > ~/.config/systemd/user/xarm-bridge.service <<UNIT
[Unit]
Description=xArm Lite 6 XoQ bridge server
After=network-online.target

[Service]
Environment=ARM_IP=${ARM_IP:-192.168.1.185}
ExecStart=$HERE/run_server.sh
Restart=always
RestartSec=2

[Install]
WantedBy=default.target
UNIT
systemctl --user daemon-reload
systemctl --user enable --now xarm-bridge
loginctl enable-linger "$USER"
sleep 8
journalctl --user -u xarm-bridge -n 20 --no-pager | grep -E 'Server ID|Token|reachable' || true
echo "Server ID also in ~/.config/xarm-bridge/xarm_bridge_server_id.txt"
