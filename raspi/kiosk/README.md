# The dashboard on the Pi's own screen

A small program that shows the web dashboard on a screen plugged into the Pi, without a browser or
a desktop. It draws with the Pi's graphics chip straight to the screen and talks to `aeri-headless` on the
same Pi. For touch, mouse and keyboard; a keyboard appears on the screen when none is plugged in.

It asks for no password. The player writes a key into its data folder at each start
(`~/.local/share/ytm-rs/kiosk.key`), which only its own user can read, and takes it only from the
Pi itself, never through the tunnel. So run both as the same user.

## Build

From the repository's root, on a computer with Docker:

```sh
docker build -t aeri-kiosk-armhf raspi/kiosk
docker run --rm -v "$PWD:/src" -w /src/raspi/kiosk aeri-kiosk-armhf
```

The program is then `raspi/kiosk/target/armv7-unknown-linux-gnueabihf/release/aeri-kiosk`.

## Install (Raspberry Pi OS Lite, trixie, 32-bit)

```sh
scp raspi/kiosk/target/armv7-unknown-linux-gnueabihf/release/aeri-kiosk raspi/kiosk/aeri-kiosk-native.service pi@PI-ADDRESS:
```

On the Pi (change `pi` in the service if your user has another name):

```sh
sudo apt install --no-install-recommends libinput10 libudev1 libxkbcommon0 xkb-data libfontconfig1 libgbm1 libegl1 libgles2 libgl1-mesa-dri
sudo mv ~/aeri-kiosk-native.service /etc/systemd/system/
sudo systemctl daemon-reload
sudo systemctl disable --now aeri-kiosk.service   # only if the browser kiosk is installed
sudo systemctl enable --now aeri-kiosk-native.service
```

Inter covers Latin, Greek and Cyrillic. For Chinese, Japanese and Korean titles add `fonts-noto-cjk`.
If `aeri.service` sets `AERI_PORT` or `YTM_DATA_DIR`, set the same in this service.

## See and use it from a computer (VNC)

The same screen, in `cage` instead of straight on HDMI. The `wayvnc` package brings services of its own,
which are masked: ours shows the kiosk. Copy `wayvnc.conf` and `aeri-kiosk-vnc.service` to the Pi, then there:

```sh
mkdir -p ~/.config/wayvnc && mv ~/wayvnc.conf ~/.config/wayvnc/config
sudo systemctl mask wayvnc.service wayvnc-control.service wayvnc-generate-keys.service
sudo apt install --no-install-recommends cage wayvnc
sudo mv ~/aeri-kiosk-vnc.service /etc/systemd/system/
sudo systemctl daemon-reload
sudo systemctl start aeri-kiosk-vnc.service   # stops aeri-kiosk-native
```

On the computer, connect TigerVNC Viewer to `PI-ADDRESS:5900` and sign in with the user and password of
the Pi. The connection is encrypted. Keep port 5900 inside the home network: don't forward it in the router. Back to plain HDMI: `sudo systemctl start aeri-kiosk-native.service`.

## Keys and a remote

Arrows move a ring to the next button, row or slider, and Enter presses it. A slider or the lyrics are taken
by Enter, moved by the arrows and let go by Enter. Escape or Backspace goes back.

| Key | Does |
| --- | --- |
| Space | Play or pause |
| Ctrl and ←, → | Previous, next song |
| Ctrl and ↑, ↓ | Volume |
| Page Up, Page Down, Home, End | Scroll the list or the lyrics |
| / | Search |
| Ctrl and −, +, 0 | Fit to screen |

## What is only on the web page

Signing in to accounts, sending files to the Pi and to YouTube Music, exporting a playlist, themes, copying a
link (the kiosk shows it instead), and transfer from other services. Settings are searched when the words are
entered, not as they are typed, and word-by-word lyrics fade in a word at a time instead of sweeping letter by letter.

## Screen saver

After 5 minutes without a touch, the mouse or a key, the screen dims to the song and the time (Settings >
Kiosk: Off, 1, 5, 10 or 30 minutes, and Try it now). The first press or key only brings the page back. It is
kept in `kiosk-saver.json` in the player's data folder. Pinned and hidden playlists, hidden Home sections and your name in a jam are in `kiosk-side.json`,
how lists are sorted in `kiosk-sorts.json`.

The app's name is `app` at the top of `G` in `ui/theme.slint`, and its picture `ui/icon.png`.

## Fit to screen

The kiosk lays itself out for the size the Pi sends. Many TVs then enlarge the picture a little and cut
its edges off, and none tells the Pi so. Settings > Fit to screen shows the size, and Adjust makes the
picture smaller (width and height also apart) and moves it, with a yellow frame at its edges. On a keyboard:
Ctrl and −, Ctrl and +, Ctrl and 0 from anywhere. It is kept in `kiosk-screen.json` in the player's
data folder, for this screen only.

A TV that doesn't report its size gets the adjustment by itself at the start, until it is confirmed once.
With nobody there it closes after a minute.

## Exit to the console

Settings > Kiosk > Exit kiosk, after a question, ends the kiosk and brings the Pi's text console back on the
screen. Music, the web page and HDMI sound keep going. The kiosk comes back after a restart of the Pi, or with
`sudo systemctl start aeri-kiosk-native` (`aeri-kiosk-vnc` under VNC). The service keeps it ended: the kiosk
ends with status 42, which the service lists in `RestartPreventExitStatus`. So copy a new service file along
with a new program.

## Without a screen

Straight on HDMI, the kiosk waits while no screen is plugged in, with nothing drawn or loaded, and comes
up when there is one. Unplugged, it goes back to waiting. The player goes on either way.

It draws with the Pi's graphics chip (`SLINT_BACKEND=linuxkms-femtovg` in the service). If the screen
stays black, `linuxkms-software` draws with the processor: slower, but it takes less memory.

## Try it on a computer

`cargo run --no-default-features --features window` opens it in a window on Linux, next to a running
`aeri-headless`.
