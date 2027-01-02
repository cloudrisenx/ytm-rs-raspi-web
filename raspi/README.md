# Nada Pi on a Raspberry Pi, without a screen

ytm-rs running on a Raspberry Pi: music plays from the 3.5 mm jack, a USB sound card or
HDMI, and you control it from a web page on your phone or computer on the same network.

Tested on a Raspberry Pi 2B+ (armv7l) with Raspbian 13 (trixie).

**Most of the code here was written by an AI coding agent**, directed and tried out by the
person who keeps this fork. Not every part has been reviewed line by line or tried with
real accounts and devices, so check it yourself before you rely on it.

## What you need

- A Pi with ALSA (`libasound2`, included in Raspberry Pi OS) and something to hear it on: a speaker on the
  audio jack, a USB sound card, or a TV on HDMI.
- Docker on your computer, to build the program. Nothing is built on the Pi.

## Build (on your computer, in the project folder)

Once, make the cross-compiling image:

```sh
docker build -t ytm-armhf -f raspi/Dockerfile.armv7 raspi
```

After every change to the code or the web page (the page is built into the program):

```sh
docker run --rm -v "$PWD:/src" -v ytm-target:/target -v ytm-cargo:/usr/local/cargo/registry \
  -w /src -e CARGO_TARGET_DIR=/target -e CARGO_PROFILE_RELEASE_LTO=off \
  -e CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 ytm-armhf sh -c \
  "cargo build --release --target armv7-unknown-linux-gnueabihf --no-default-features --features headless --bin aeri-headless && cp /target/armv7-unknown-linux-gnueabihf/release/aeri-headless target/"
```

## Install on the Pi

Replace `pi@PI-ADDRESS` with your Pi's user and address.

1. Copy the program:

   ```sh
   scp target/aeri-headless pi@PI-ADDRESS:
   ssh pi@PI-ADDRESS chmod +x aeri-headless
   ```

2. On the Pi, set the web page's password (8 characters or more):

   ```sh
   nano ~/aeri.env      # one line: AERI_PASSWORD=your-password
   chmod 600 ~/aeri.env
   ```

3. On the Pi, create `/etc/systemd/system/aeri.service` (`sudo nano ...`). Change `pi`
   if your user has another name:

   ```ini
   [Unit]
   Description=Music player (aeri-headless)
   After=network-online.target sound.target
   Wants=network-online.target

   [Service]
   User=pi
   Environment=AERI_PORT=8766
   Environment=AERI_HOST=0.0.0.0
   EnvironmentFile=/home/pi/aeri.env
   ExecStart=/home/pi/aeri-headless
   Restart=always
   RestartSec=5
   CPUSchedulingPolicy=rr
   CPUSchedulingPriority=10

   [Install]
   WantedBy=multi-user.target
   ```

   The two `CPUScheduling` lines let the sound go before everything else on the Pi. The rest of the player gives that priority up when it starts.

4. Start it:

   ```sh
   sudo systemctl daemon-reload
   sudo systemctl enable --now aeri
   ```

Open `http://PI-ADDRESS:8766` and enter the password.

## Update

Build again, copy, and restart the service:

```sh
scp target/aeri-headless pi@PI-ADDRESS:aeri-headless.new
ssh -t pi@PI-ADDRESS "chmod +x aeri-headless.new && mv aeri-headless.new aeri-headless && sudo systemctl restart aeri"
```

## Show it on a screen (optional)

The dashboard can fill a screen plugged into the Pi's HDMI port (a kiosk). There are two:

- [`kiosk/`](kiosk/README.md): a small program of its own, without a browser. Use this one on a
  Pi 2B. It has its own instructions.
- In Chromium, for a Pi 3B or newer: the rest of this section.

Install [the program](#install-on-the-pi) first, then, from your computer:

```sh
scp raspi/kiosk.sh raspi/aeri-kiosk.service pi@PI-ADDRESS:
ssh -t pi@PI-ADDRESS "sudo sh kiosk.sh"
```

It installs `cage` and `chromium` (about 250 MB) and starts at every boot. A mouse or a
touchscreen is enough: without a real keyboard, one appears on the screen when you click a
text field. Enter the dashboard password the first time.

Chromium stutters on a Pi 2B. It has not been tried on a Pi 3B or newer yet.

### Turn the screen off and on

For the kiosk in Chromium (the small program's service is `aeri-kiosk-native`). These stop only the screen. The music and the web page keep running.

| To | Run on your computer |
| --- | --- |
| Turn it off now | `ssh -t pi@PI-ADDRESS "sudo systemctl stop aeri-kiosk"` |
| Turn it on again | `ssh -t pi@PI-ADDRESS "sudo systemctl start aeri-kiosk"` |
| Keep it off, also after a restart | `ssh -t pi@PI-ADDRESS "sudo systemctl disable --now aeri-kiosk"` |
| Have it start at boot again | `ssh -t pi@PI-ADDRESS "sudo systemctl enable --now aeri-kiosk"` |
| Uninstall it | `ssh -t pi@PI-ADDRESS "sudo sh kiosk.sh remove"` |

With the screen off, the HDMI port may show the Pi's text console or nothing.

## Sound over HDMI

Pick **HDMI** under Audio output in the player bar. It is listed only while a screen is plugged in
that has told the Pi what it is. A TV that gives a picture but no sound may not do that:
[`hdmi-sound/`](hdmi-sound/README.md) helps then.

- **Unplugged** while it plays: after about 6 seconds the song pauses at its place, and the
  dashboard says so. Nothing is skipped, and the sound doesn't move to another speaker. A TV that
  lets go for a few seconds, as when it changes its input, doesn't pause the music.
- **Plugged in again**: HDMI is still the output picked, and Play goes on from the same place. No
  restart is needed, also when the Pi started without a screen.

## Sign in to your accounts

The Pi has no screen, so a small Chrome extension sends it your sign-in. On your
computer, open `chrome://extensions`, turn on Developer mode, click **Load unpacked**
and pick the `raspi/extension` folder. Then click the extension's icon:

- **Send to Pi** for YouTube Music.
- **Send Spotify sign-in** to move Spotify playlists over.

If you aren't signed in yet, it opens the sign-in page; sign in and click again.
Without the extension, you can paste the cookie in the Library or Transfer page.

For Spotify only, the Pi can show the sign-in page inside the dashboard. That needs a
headless browser on the Pi, which is optional:

```sh
sudo apt-get install -y --no-install-recommends chromium-headless-shell
```

Google refuses sign-ins from a headless browser, so YouTube Music has no such option.

A sign-in cookie gives full access to the account. Send it only over your home network
or https, and never share it.

## Open it from outside your home (optional)

`raspi/nginx-music-raspi.conf` puts the dashboard behind nginx for a Cloudflare Tunnel:
change `server_name` to your own host name, copy it to `/etc/nginx/sites-enabled/`, run
`sudo nginx -t && sudo systemctl reload nginx`, and point the tunnel at port 80. The
password is then the only thing between the internet and your accounts, so use a long one
or add an access policy in front.

## Features

- Home, Explore, search, artists, albums, queue, radio, the Library tabs, history.
- Playlists (create, rename, delete, reorder), downloads, Speed dial pins, save and subscribe.
- Lyrics with source choice, timing, romanization and translation; comments, related songs, credits.
- Gapless, crossfade, sleep timer, equalizer, speed, reverb and other sound settings.
- Songs and artists to hide, playlists that resume where they were left, and a sound of its own for a song.
- Songs uploaded to your YouTube Music library (up to 300 MB each).
- AirPlay and Chromecast speakers; remote control on port 26540.
- What you play on your Discord profile, as "Listening to Nada Pi": Settings > Connections > Discord. It needs no Discord app on the Pi, but uses a part of Discord's API that isn't documented, so it can stop working.
- Listen together, transfer and sync from Spotify, ListenBrainz, Last.fm, SponsorBlock.

Not available without a screen: themes, the mini player, music videos, song
recognition, Sing and desktop notifications.

## Your own FLAC files (optional)

Make a `hires` folder in the Pi's home folder (`/home/pi/hires`), copy your FLAC files into it in album folders such as `Artist - Album/Song.flac`, and restart the player. The Library page then has **My files**, and the files are added once to Settings > Connections > Audio sources. To use other folders, set `AERI_LOCAL_MUSIC` in `aeri.env` (folders separated by `:`).

**Adding and deleting.** **Add FLAC files** in My files copies files from the phone or computer the dashboard is open on, and **Add a folder** takes a whole folder (not on phones). Each file goes into its album's folder by its tags (`Unsorted` if the file has none), and plays without a restart. A file that is there already is never replaced, and 500 MB of the disk is kept free. The menu beside a song or an album shows its folder and deletes it from the Pi for good, after asking.

**Playing them.** A song in My files plays as itself, with its album queued after it, its cover and tags from the file, and lyrics found by title and artist. It is liked as the YouTube Music song it matches (same title, same artist, length within a few seconds), found once in the background; if nothing matches, the like button stays empty.

**From a YouTube Music search.** When the song you play is also in your files (same title, same artist, length within a few seconds), the player uses your file, and the title, artist, cover and like stay YouTube Music's. The badge under the song ("FLAC · 24-bit · 96 kHz") shows what plays. Click it to open **Audio quality**: your file, YouTube Music in Opus, or YouTube Music in AAC. The song goes on from the same second. In a jam everyone hears YouTube Music's recording, so the choice is left out there.

**Which source plays.** A song you pick plays from My files if it is there. If not, the player asks YouTube Music for Opus (48 kHz). If YouTube refuses that stream after its first 1 MiB, the player gets a new visitor ID and the song goes on in Opus. If four new IDs in a row are refused too, it switches to AAC (44.1 kHz, over HLS) and keeps using AAC until the `aeri` service restarts. With Premium and high quality audio on, the signed-in player is still tried first.

**Bit-perfect.** With a USB sound card as the output, a FLAC file plays straight to the card at the file's own sample rate (`direct.rs`, see "Direct output" below). Open the Audio output menu in the player bar: **Bit-perfect** turns off crossfeed, equalizer, reverb, speed and normalization (and brings your settings back when switched off).

**Other sources.** Settings > Connections > Audio sources takes the address of any source: a server that answers three GETs with JSON, `{address}/manifest.json` (its name), `{address}/search?q=` (the tracks it has for "title artist") and `{address}/stream/{id}` (the audio file, or a DASH manifest of FLAC). The one for My files is `http://127.0.0.1:8770`. Plain `http` is only taken from this Pi and the home network. The details are at the top of `src/sources.rs`.

## Tidal (optional)

With a Tidal subscription of your own, open Settings > Connections > **Tidal**, press **Sign in** and approve the link in any browser. Tidal then comes after My files and before YouTube Music: a song it has plays as 16-bit 44.1 kHz FLAC, matched by title, artist and length. Mixes, the queue, likes and lyrics stay YouTube Music's. Only whole, unprotected files are played.

It uses [tidlers](https://codeberg.org/tomkoid/tidlers), an unofficial library. It is not affiliated with Tidal, can stop working at any time, and may be against Tidal's terms of use.

## The Pi as a speaker (optional)

With `shairport-sync` installed (`sudo apt install shairport-sync`, and `sudo systemctl disable --now shairport-sync`, so that only the player starts it), Settings > Sound > **Raspi as a speaker** shows the Pi as an AirPlay speaker named "Raspi" on the network. Sound from the computer plays on the output picked in the player bar; picking another output moves it (the computer has to play again). While it is on, the sound card is the speaker's: the Pi's own player waits, and play, next and previous are refused. AirPlay is 16-bit 44.1 kHz, so FLAC files at higher rates are for the Pi's own player.

## Limits on a Pi 2

The Pi 2 has a 900 MHz processor. On a Pi 2B+:

| Feature | What happens | Advice |
| --- | --- | --- |
| Transpose | Playback stutters (measured at 0.69x speed) | Keep it at 0 |
| Speed 1.25x with **Keep pitch** | Slightly slow (measured at 1.18x) | Turn **Keep pitch** off if it matters |
| Downloading as MP3 | The Pi converts the audio itself, very slowly | Use the default format |
| High quality audio (Premium) | Slow to prepare; songs start in standard quality meanwhile | Leave it off |
| Downloading all liked songs | A large library is heavy on the processor and SD card | Download playlists you need |
| Images and GIFs in comments | Not shown | |
| Short sound hiccups | One now and then, for example around a song change | |

Gapless, and crossfade together with the equalizer, reverb and volume normalization,
keep up on a Pi 2B+.

Remote control listens only on the Pi itself. For a Stream Deck on your computer, keep a
tunnel open: `ssh -N -L 26540:127.0.0.1:26540 pi@PI-ADDRESS`.

Last.fm needs your own API key from <https://www.last.fm/api/account/create>: add
`-e YTM_LASTFM_API_KEY=... -e YTM_LASTFM_API_SECRET=...` to the build command.

Listen together uses the relay run by the developer of ytm-rs. It receives your name in
the room, the queue and the play state, never audio or account details. To use your own
relay (`server/`), add `Environment=YTM_JAM_SERVER=wss://...` to the service.

## Troubleshooting

| Problem | Try |
| --- | --- |
| The page doesn't open | `systemctl status aeri`, then `journalctl -u aeri -n 50` |
| The service stops right away | The password is shorter than 8 characters, or port 8766 is taken |
| No sound | Pick the headphone jack in `sudo raspi-config` (System Options, Audio) |
| The first song is slow to start | Wait a moment; the first song after a start takes longer |
| A song keeps loading and there is no sound | Build again from the latest version, [copy it](#update) and restart `aeri` |

## License

Based on [ytm-rs](https://github.com/grapedjuice/ytm-rs), GPL-3.0.

## What lives where

Everything written for the Pi is in `raspi/`: the program (`src/`), the web page
(`web/`), the native kiosk (`kiosk/`), sound for a TV that doesn't say what it is
(`hdmi-sound/`), the sign-in extension and the Dockerfiles. `src/headless.rs` outside it only
lists the parts of ytm-rs the Pi program uses.

Changes to ytm-rs's own files: `Cargo.toml` and `Cargo.lock` (the `headless` feature),
`README.md` (the original is `docs/README.ytm-rs.md`), `.gitignore`, `.gitattributes` and
`.github/labeler.yml`. Added outside `raspi/`: `vendor/alsa/` (correct timestamps on 32-bit
Debian), `.github/workflows/raspi.yml` and `docs/screenshots/`. The few core files the Pi needs
changed are copies in `raspi/src/`; see the next section.

## Bit-perfect output (USB DAC)

With a sound card that takes the song's own sample rate (a USB DAC opened as `hw:`), the player opens it at that rate (44.1, 48, 96 kHz ...) and in the deepest stereo whole-number format it lists, so the song is not resampled. Pick the card with the speaker button in the player bar (above the volume): the built-in jack is listed twice (through ALSA and direct), a USB card once, direct. A USB card behind ALSA's mixer (`dmix`) can fail to open and leave the player stuck, so it is not offered.

Nothing in `src/` is changed for the Pi except the file `src/headless.rs` (the Pi's own entry point, not in upstream). The few core files the Pi needs changed are copies kept here, in [`src/`](src): `audio.rs` and `improve.rs` (the output rate and the card kept open), `backend.rs`, `downloads.rs`, `lastfm.rs`, `playlist_export.rs` and `proxy.rs` (small edits for a build without a screen), `ytdlp.rs` (32-bit ARM gets the Python yt-dlp, which needs `python3`), and `resample_tests.rs` (the tests of that `audio.rs`). `src/headless.rs` points its `mod` lines at them with `#[path]`. After merging a newer ytm-rs, `diff src/audio.rs raspi/src/audio.rs` (and the same for each) shows what a copy changes; carry the upstream edits into the copy. All the differences are also saved in [`patches/pi-fork-core.patch`](patches/pi-fork-core.patch).

A USB card opened direct stays open while nothing plays (opened at start, and not let go after 30 seconds), streaming silence: many DACs hiss or hum through the speakers when the stream is closed. The cost is a little CPU and a card that never sleeps. The built-in jack and HDMI are let go as before.

Limits: a song that follows the last without a gap, or a crossfade, keeps the earlier rate (resampled); a change of rate reopens the card, so there is a short pause. Volume under 100 %, volume normalization and the equalizer still change the samples.

## Direct output (USB DAC)

The Pi 2B+ can't feed 176.4 or 192 kHz through the usual audio engine in time (it underruns and goes silent), so the engine is held to 96 kHz (`AERI_MAX_RATE`). FLAC files from My files skip the engine instead: on a USB card opened direct, a thread of their own ([`src/direct.rs`](src/direct.rs)) reads the file from disk, decodes it and writes it to ALSA at the file's own rate, 16-bit files as S16_LE and deeper ones as S32_LE, with a 200 ms buffer. At 100 % volume the samples go out unchanged. Pause, seek, volume, position and the end of the song work as usual.

It is used only when nothing changes the sound: speed and pitch at 1x, the equalizer, stereo settings and reverb off, and no volume normalization on the song. Otherwise, with the built-in jack, HDMI or network speakers, for songs from YouTube, and if the card or the file won't open, the song plays through the usual engine. Each song reopens the card at its own rate, so there is a short pause between songs (no gapless or crossfade). Switching the output mid-song reopens the song where it was. Set `AERI_DIRECT=0` to turn it off. The log shows `audio: direct output 192000 Hz S32 for ...` when it starts and `audio: direct output ended` when it stops.
