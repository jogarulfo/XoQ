#!/usr/bin/env bash
# Give the wired (USB-Ethernet or RJ45) interface a static IP on the arm's subnet.
# Usage: ./setup_arm_link.sh [iface] [arm_ip]
#   iface  : auto-detected newest wired iface if omitted (plug the adapter first)
#   arm_ip : default 192.168.1.185 (UFactory default; check the sticker on the control box)
set -euo pipefail
ARM_IP="${2:-192.168.1.185}"
IFACE="${1:-}"
if [ -z "$IFACE" ]; then
  # prefer USB ethernet adapters (enx*), else first non-wifi ethernet
  IFACE=$(ls /sys/class/net | grep -E '^enx' | head -1 || true)
  [ -z "$IFACE" ] && IFACE=$(ls /sys/class/net | grep -E '^(en|eth)' | head -1)
fi
SUBNET="${ARM_IP%.*}"
HOST_IP="${SUBNET}.100"
echo "Interface: $IFACE   host IP: $HOST_IP/24   arm: $ARM_IP"
nmcli con delete xarm-link >/dev/null 2>&1 || true
nmcli con add type ethernet ifname "$IFACE" con-name xarm-link \
  ipv4.method manual ipv4.addresses "$HOST_IP/24" ipv4.never-default yes ipv6.method disabled
nmcli con up xarm-link
sleep 2
ping -c 3 -W 1 "$ARM_IP" && echo "Arm reachable ✔" || echo "Arm not answering ping — check cable, power, and IP."
