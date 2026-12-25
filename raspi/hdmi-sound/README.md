# Sound over HDMI for a TV that doesn't say what it is

A TV tells the Pi over the HDMI cable which pictures and which sound it takes (its EDID). Some TVs and
adapters send nothing. The picture still comes, but Linux takes such a screen for one without speakers,
and sound over HDMI doesn't open.

This small service answers in the TV's place: 1280x720 and stereo.

## Do you need it?

Only with a picture and no sound. With the TV plugged in and turned on, run on the Pi:

```sh
cat /sys/class/drm/card*-HDMI-A-1/status      # connected
wc -c < /sys/class/drm/card*-HDMI-A-1/edid    # 0: the TV says nothing, this helps
```

128 or more: the TV does answer, and the service would leave it alone. Look elsewhere for the problem.

## Install

From the repository's root, on your computer:

```sh
scp -r raspi/hdmi-sound pi@PI-ADDRESS:
ssh -t pi@PI-ADDRESS "sudo sh hdmi-sound/install.sh"
```

It takes about 15 seconds, then tries the sound and says whether it opens. After that, pick HDMI under
Audio output in the dashboard. The test uses `aplay` (`sudo apt install alsa-utils`) and fails while
music already plays over HDMI.

It runs as root, because only root may write the answer, and starts at every boot.

## What it does

Every 2 seconds it looks whether a screen is plugged in. When one is, and sends no EDID, it

- gives the kernel `tv-720p.edid` for it, and holds the port on so that the kernel doesn't ask again;
- restarts the [kiosk](../kiosk/README.md) if it runs: sound needs the screen to be set up anew. The
  screen goes black for a moment. The player is not restarted.

Unplugged, it takes all of that back, so another screen can answer for itself. The player notices both
by itself: see "Sound over HDMI" in [`raspi/README.md`](../README.md#sound-over-hdmi).

While it is in use the picture is 1280x720. For another size, put your own 128 or 256-byte EDID file in
the place of `/usr/local/lib/hdmi-sound/tv-720p.edid` and restart `hdmi-sound`.

It is made for the Pi's first HDMI port, and was tried on a Raspberry Pi 2B with one TV.

## Remove

```sh
ssh -t pi@PI-ADDRESS "sudo sh hdmi-sound/install.sh remove"
```

## If it doesn't work

`journalctl -u hdmi-sound` shows "The TV doesn't say what it is" each time it steps in. No such line
means that the TV answers, or that the Pi sees no screen: check the cable, and turn the TV on first.
