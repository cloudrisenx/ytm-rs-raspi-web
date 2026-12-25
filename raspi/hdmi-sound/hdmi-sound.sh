#!/bin/sh
# Sound over HDMI to a TV that doesn't tell the Pi what it is (no EDID): Linux then takes it for one
# without speakers. While such a TV is plugged in, this answers in its place: 1280x720 and stereo.
# A TV that does answer is left alone. Run by hdmi-sound.service, as root.
set -u
edid=${1:-/usr/local/lib/hdmi-sound/tv-720p.edid}
sys=$(ls -d /sys/class/drm/card*-HDMI-A-1 | head -1)
name=${sys##*/}
override=/sys/kernel/debug/dri/${name%%-*}
override=/sys/kernel/debug/dri/${override##*card}/HDMI-A-1/edid_override
held=

let_go() {
  [ -n "$held" ] || return 0
  printf reset > "$override"
  echo detect > "$sys/status"
  held=
}
trap 'let_go; exit 0' TERM INT

# The plug's own pin: once held, the kernel no longer looks at it.
plugged() {
  line=$(grep '|hpd ' /sys/kernel/debug/gpio | head -1)
  case $line in
    *' lo '*'ACTIVE LOW'*) return 0 ;;
    *'ACTIVE LOW'*) return 1 ;;
    *' hi '*) return 0 ;;
  esac
  return 1
}

while :; do
  if ! plugged; then
    let_go
  elif [ -z "$held" ] && [ "$(cat "$sys/status")" = connected ] && [ "$(wc -c < "$sys/edid")" -eq 0 ]; then
    cat "$edid" > "$override"
    # Held on: otherwise the kernel asks the TV again every few seconds, and forgets this.
    echo on-digital > "$sys/status"
    held=1
    echo "The TV doesn't say what it is: using 1280x720 with stereo sound."
    # The screen must be set up anew before sound can go with the picture.
    systemctl --no-block try-restart aeri-kiosk-native.service aeri-kiosk-vnc.service
  fi
  sleep 2 & wait $!
done
