<div align="center">
  <img src="raspi/web/icon.png" alt="Nada Pi icon" width="96">
  <h1>Nada Pi</h1>
  <p><strong>YouTube Music on a Raspberry Pi with no screen.</strong></p>
  <p>Music plays from the 3.5 mm jack, and you control it from a web page on your phone or computer. No desktop, no web browser playing in the background.</p>
  <p><strong>This is a fork of <a href="https://github.com/grapedjuice/ytm-rs">ytm-rs</a></strong> (now called Aeri), made for the Raspberry Pi. Some file names still use <code>aeri</code>.</p>

  <p>
    <img src="https://img.shields.io/badge/platform-Raspberry%20Pi%20(armv7%20%7C%20arm64)-ff4e45?style=flat-square" alt="Platform: Raspberry Pi (armv7 and arm64)">
    <img src="https://img.shields.io/badge/built%20with-Rust-333?style=flat-square&logo=rust&logoColor=white" alt="Built with Rust">
    <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0-333?style=flat-square" alt="License: GPL-3.0"></a>
  </p>

  <p>
    <a href="#features">Features</a> ·
    <a href="#screenshots">Screenshots</a> ·
    <a href="https://github.com/cloudrisenx/nada-pi/releases/latest">Download</a> ·
    <a href="#installation">Installation</a> ·
    <a href="#usage">Usage</a> ·
    <a href="#building-from-source">Build from source</a> ·
    <a href="raspi/README.md">Full Pi guide</a>
  </p>
</div>

> [!NOTE]
> **Music RasPi is now Nada Pi.** The repository is now `cloudrisenx/nada-pi`; old links redirect here. This project started as a fork of [ytm-rs (Aeri)](https://github.com/grapedjuice/ytm-rs) and has since gone its own way: a headless player with a web dashboard, a native TV kiosk, your own FLAC files and bit-perfect output. The new name and icon make clear that it is a separate project, so please report problems here, not to the Aeri authors. It is still built on their work and stays under GPL-3.0. File and service names (`aeri-headless`, `aeri`) are unchanged, so an installed Pi updates as before.

> [!IMPORTANT]
> **Most of the code written for the Raspberry Pi in this fork was written by an AI coding agent.** It was directed, run and tried out on a Pi 2B+ by the person who keeps this fork. Not every part has been reviewed line by line, and not every feature has been tried with real accounts and devices. Read the code you rely on, and keep your own backups. The changes to ytm-rs's files are small and listed in [What this fork changes](#what-this-fork-changes).

<p align="center">
  <img src="docs/screenshots/desktop-home.png" alt="Home in the web dashboard: mood filters, Quick picks, albums, the sidebar and the player bar" width="100%">
</p>

## Why Nada Pi

The desktop app draws its own window, so it needs a screen. Nada Pi keeps its player and serves the controls as a web page instead, so a small Pi beside your speakers is enough.

| | Nada Pi | ytm-rs desktop |
| --- | --- | --- |
| Runs on | Raspberry Pi, no screen | Windows, macOS, Linux |
| Controlled from | Any browser on your network | The app window |
| Sound comes out of | The Pi's audio jack, AirPlay or Chromecast | The computer or AirPlay |

## What this fork changes

- **No screen:** a new program, `aeri-headless`, plays on the Pi and serves the web dashboard. It is in [raspi/](raspi/), with `src/headless.rs` tying it to the ytm-rs code.
- **Sign-in from another computer:** a Chrome extension sends your sign-in to the Pi.
- **Changes to ytm-rs files:** the `headless` build feature, a patched `vendor/alsa/` for correct timing on 32-bit Debian, and small edits in `src/`. [What lives where](raspi/README.md#what-lives-where) lists them.

The desktop app's own README is kept in [docs/README.ytm-rs.md](docs/README.ytm-rs.md).

## Table of contents

- [Why Nada Pi](#why-nada-pi)
- [What this fork changes](#what-this-fork-changes)
- [Features](#features)
- [Screenshots](#screenshots)
- [Installation](#installation)
- [Usage](#usage)
- [Building from source](#building-from-source)
- [Notes](#notes)
- [Contributing](#contributing)
- [License](#license)
- [Acknowledgements](#acknowledgements)

## Features

**Listening**
- **Your music feed:** Home with its shelves and mood chips, Explore, and Speed dial pins.
- **Search:** songs, albums, artists and playlists, with suggestions and your recent searches (kept on your device), and artist and album pages.
- **Your library:** liked songs, albums, artists, playlists, podcasts, uploads and history. Create, rename, reorder and delete your own playlists.
- **Playback:** queue with drag to reorder, song radio, autoplay, shuffle and Smart shuffle, repeat, gapless playback, crossfade and a sleep timer.
- **Sound:** volume normalization, a 10-band equalizer with presets, reverb, balance, mono, crossfeed, speed and Skip silence.
- **Screen (Pi 3B or newer):** the dashboard full screen on an HDMI screen, with an on-screen keyboard.
- **Play on:** the audio jack or HDMI, or AirPlay and Chromecast speakers on your network.
- **Downloads:** save songs, albums and playlists on the Pi's card.

**Lyrics and looks**
- **Lyrics:** word-by-word karaoke lyrics where the source has them, with source choice, timing offset, romanization and translation.
- **Song details:** comments, related songs and credits.
- **A dashboard for phones and computers:** a layout modeled on the desktop app, with a sidebar on wide screens and a full-screen Now playing on phones.

**Together and across services**
- **Listen together:** share a code and hear the same song as your friends.
- **Transfer from Spotify:** move playlists and Liked Songs over, and keep them in sync.
- **Scrobbling:** ListenBrainz. Last.fm is off in the ready-made program: it needs an API key built in, and Last.fm now asks for a Pro subscription to make one ([build it yourself](raspi/README.md) if you have a key).
- **SponsorBlock:** skips the non-music parts of music videos.
- **Remote and Stream Deck:** remote control on port 26540.

**New in 0.3.1** (in the web dashboard; the kiosk has them since 0.3.2)
- **Aeri Link:** turn it on in **Settings › Connections**, pair the Aeri phone app, then control the Pi from the phone and move music between them. The dashboard cannot control the phone yet.
- **Sound:** bass boost and preset buttons.
- **Radio and queue:** chips that change the kind of radio, and a setting to keep the order of added songs.
- **Library:** older listening history as you scroll, a **Shuffle** button on Listen again, like count, upload date and **Not interested**.
- **Network and looks:** DNS over HTTPS (**Settings › Advanced**) and an optional waveform on the seek bar (not drawn for FLAC and other lossless songs on a 32-bit Pi).

**On your phone**
- **Media controls:** the song, with play, pause, skip and seek, in the phone's notification and lock screen after one tap on the dashboard. They follow the next song while the page is in the background.
- **Install as an app:** opened over HTTPS, the dashboard installs to the home screen and runs full screen.

Not available without a screen: Discord, themes, the mini player, music videos, song recognition, Sing and desktop notifications.

## Screenshots

The screenshots are of a player that is not signed in to any account.

<p align="center">
  <img src="docs/screenshots/desktop-now-playing.png" alt="Now playing on a computer: the cover, rating buttons and the Up next queue" width="49%">
  <img src="docs/screenshots/desktop-settings.png" alt="Sound settings: volume normalization, balance, crossfeed and the sound output" width="49%">
</p>

<p align="center">
  <img src="docs/screenshots/phone-home.png" alt="Home on a phone" width="32%">
  <img src="docs/screenshots/phone-now-playing.png" alt="Now playing on a phone" width="32%">
  <img src="docs/screenshots/phone-lyrics.png" alt="Synced lyrics on a phone" width="32%">
</p>

The [kiosk](raspi/kiosk/README.md) on a TV over HDMI, without a browser:

<p align="center">
  <img src="docs/screenshots/kiosk-home.png" alt="Home on the kiosk" width="32%">
  <img src="docs/screenshots/kiosk-now-playing.png" alt="Now playing on the kiosk, with Up next" width="32%">
  <img src="docs/screenshots/kiosk-lyrics.png" alt="Lyrics word by word on the kiosk" width="32%">
</p>

## Installation

You need a Raspberry Pi with a speaker on the audio jack (tested on a Pi 2B+ with Raspbian 13), and a computer with Docker. Nothing is built on the Pi. The ready-made programs are for Raspberry Pi OS based on Debian 13 (trixie), 32-bit and 64-bit; see below.

### 32-bit or 64-bit

Run `dpkg --print-architecture` on the Pi to see which one its system is.

| System | Raspberry Pi | State |
| --- | --- | --- |
| **32-bit** (`armhf`) | Pi 2 or newer | Ready-made program. Tested on a Pi 2B+; not tried on newer ones. |
| **64-bit** (`arm64`) | Pi 3 or newer | Ready-made programs since 0.3.0. The player only starts in an emulated arm64 container and the kiosk has never been run at all: nothing is tested on a 64-bit Pi, so sound, screen and speed are unknown. |
| 32-bit, ARMv6 | Pi 1, Zero, Zero W | Does not work. |

### Memory use

Measured on a Pi 2B (920 MB of usable memory, 32-bit) on December 25, 2026, as resident memory (RSS) while a song played.

| Program | Memory |
| --- | --- |
| Player and web dashboard (`aeri-headless`), 2 minutes after a start | 31 MB |
| Player and web dashboard, after an hour of use | 57 MB |
| [Kiosk](raspi/kiosk/README.md) on an HDMI screen (`aeri-kiosk`), optional | 94 MB, highest seen 122 MB |
| **Both together** | **125 to 151 MB** |

The kiosk was drawing with the graphics chip, whose buffers may take some more. With the screen unplugged it closes and only waits for a screen. Your numbers may differ with long queues or effects turned on; those were not measured.

### Steps for 32-bit

1. Download `aeri-headless-armv7.tar.xz` from the [latest release](https://github.com/cloudrisenx/nada-pi/releases/latest) and unpack it with `tar -xf aeri-headless-armv7.tar.xz -C target` (make the `target` folder first), or [build it](#building-from-source) on your computer.
2. Copy it to the Pi:

   ```sh
   scp target/aeri-headless pi@PI-ADDRESS:
   ssh pi@PI-ADDRESS chmod +x aeri-headless
   ```

3. Set a password and add the service, as in [Install on the Pi](raspi/README.md#install-on-the-pi).
4. Open `http://PI-ADDRESS:8766` and enter the password.

On a 64-bit system take `aeri-headless-arm64.tar.xz` instead (untested on real hardware). The release also has the kiosk, `aeri-kiosk-armv7.tar.xz` and `aeri-kiosk-arm64.tar.xz`, with its service files; see [the kiosk's README](raspi/kiosk/README.md).

## Usage

| To… | Do this |
| --- | --- |
| **Sign in to YouTube Music** | Load `raspi/extension` in Chrome on your computer and click **Send to Pi**. |
| **Sign in without the extension** | Paste the cookie in the Library page. See [Sign in to your accounts](raspi/README.md#sign-in-to-your-accounts). |
| **Transfer from Spotify** | Open **Settings › Connections**, sign in to Spotify (or send the sign-in with the extension), then pick a playlist or Liked Songs. |
| **Listen together** | Open **Listen together**, start a room and share the code. |
| **Change the sound** | Open **Settings** for the equalizer, crossfade, speed and the output speaker. |
| **Show it on a screen** | Plug a screen and a mouse into the Pi and run [the kiosk script](raspi/README.md#show-it-on-a-screen-optional). |
| **Open it from outside home** | See [the nginx and Cloudflare Tunnel setup](raspi/README.md#open-it-from-outside-your-home-optional). |

## Building from source

You need [Docker](https://docs.docker.com/get-docker/). In the project folder, make the cross-compiling image once:

```sh
docker build -t ytm-armhf -f raspi/Dockerfile.armv7 raspi
```

Then, after every change to the code or the web page (the page is built into the program):

```sh
docker run --rm -v "$PWD:/src" -v ytm-target:/target -v ytm-cargo:/usr/local/cargo/registry \
  -w /src -e CARGO_TARGET_DIR=/target -e CARGO_PROFILE_RELEASE_LTO=off \
  -e CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 ytm-armhf sh -c \
  "cargo build --release --target armv7-unknown-linux-gnueabihf --no-default-features --features headless --bin aeri-headless && cp /target/armv7-unknown-linux-gnueabihf/release/aeri-headless target/"
```

Everything written for the Pi is in [raspi/](raspi/). The desktop app still builds from the same source; see the [ytm-rs README](docs/README.ytm-rs.md).

## Notes

- A Pi 2 is slow for a few things: transpose stutters, MP3 downloads and Premium high quality are slow, and there is a short sound hiccup now and then. See [Limits on a Pi 2](raspi/README.md#limits-on-a-pi-2).
- Most of the Pi code was written by an AI coding agent (see the note at the top). Not every feature has been tried with real accounts and devices yet, AirPlay and Chromecast speakers among them.
- A sign-in cookie gives full access to the account. Send it only over your home network or https, and never share it.
- Listen together uses the relay run by the developer of ytm-rs, which receives your name in the room, the queue and the play state, never audio or account details.
- [Privacy](PRIVACY.md) lists the services ytm-rs talks to and why.
- Nada Pi is an unofficial client. Changes to YouTube Music or other services can affect playback, sign-in or lyrics.

## Contributing

See [Contributing](CONTRIBUTING.md). The desktop app and its translations are developed in [ytm-rs](https://github.com/grapedjuice/ytm-rs).

## License

[GPL-3.0](LICENSE), the same as ytm-rs.

## Acknowledgements

- [ytm-rs](https://github.com/grapedjuice/ytm-rs) by grapedjuice and its contributors: the player, the YouTube Music client and everything this is built on.
- [rodio](https://github.com/RustAudio/rodio) and Symphonia for audio, and [tiny_http](https://github.com/tiny-http/tiny-http) for the dashboard.
- Signed-in stream URLs are decoded with yt-dlp's [EJS](https://github.com/yt-dlp/ejs) solver running in QuickJS.
- Listen together runs on a relay built with [workers-rs](https://github.com/cloudflare/workers-rs).
- Font: Inter (SIL OFL 1.1). Icons: Lucide.
