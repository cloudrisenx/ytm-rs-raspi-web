#!/bin/sh
# On the Pi, in this folder:  sudo sh install.sh [remove]
set -eu
[ "$(id -u)" = 0 ] || { echo "Run it with sudo." >&2; exit 1; }
unit=/etc/systemd/system/hdmi-sound.service
dir=/usr/local/lib/hdmi-sound

if [ "${1:-}" = remove ]; then
  systemctl disable --now hdmi-sound.service || true
  rm -f "$unit" "$dir/hdmi-sound.sh" "$dir/tv-720p.edid"
  rmdir "$dir" 2>/dev/null || true
  systemctl daemon-reload
  systemctl try-restart aeri-kiosk-native.service
  echo "Removed."
  exit 0
fi

cd "$(dirname "$0")"
install -D -m 644 hdmi-sound.sh "$dir/hdmi-sound.sh"
install -m 644 tv-720p.edid "$dir/tv-720p.edid"
install -m 644 hdmi-sound.service "$unit"
systemctl daemon-reload
systemctl enable hdmi-sound.service
systemctl restart hdmi-sound.service
echo "Waiting for the screen..."
sleep 15
card=$(aplay -l | sed -n 's/^card [0-9]*: \([^ ]*\) .*hdmi.*/\1/Ip' | head -1)
if timeout 5 aplay -q -D "sysdefault:CARD=$card" -f S16_LE -r 48000 -c 2 -d 1 /dev/zero; then
  echo "OK: sound over HDMI opens. Pick it under Audio output."
else
  echo "HDMI still doesn't take sound. Undo with: sudo sh install.sh remove"
fi
