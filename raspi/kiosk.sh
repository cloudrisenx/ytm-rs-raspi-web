#!/bin/sh
# Shows the dashboard full screen on the screen plugged into the Pi.
# On the Pi, with aeri-kiosk.service beside this file:  sudo sh kiosk.sh [remove]
set -eu
[ "$(id -u)" = 0 ] || { echo "Run it with sudo." >&2; exit 1; }
unit=/etc/systemd/system/aeri-kiosk.service

if [ "${1:-}" = remove ]; then
  systemctl disable --now aeri-kiosk
  rm "$unit"
  systemctl daemon-reload
  systemctl start getty@tty1
  exit 0
fi

user=${SUDO_USER:?run it with sudo from your own user}
apt-get install -y --no-install-recommends cage chromium
sed "s/^User=pi$/User=$user/" "$(dirname "$0")/aeri-kiosk.service" > "$unit"
systemctl daemon-reload
systemctl enable aeri-kiosk
systemctl restart aeri-kiosk
echo "Kiosk started. Remove it with: sudo sh kiosk.sh remove"
