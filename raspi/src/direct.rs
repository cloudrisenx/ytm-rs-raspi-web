//! Pi fork: a FLAC file of My files played straight to a USB sound card opened direct (`hw:`),
//! decoded on a thread of its own and written to ALSA as it is: the file's own rate and
//! samples, no mixer, no resampling. The Pi 2B+ can't feed 176.4/192 kHz through the usual
//! engine in time; this way it can. `AERI_DIRECT=0` turns it off. See raspi/README.md.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use alsa::pcm::{Access, Format, HwParams, PCM};
use alsa::{Direction, ValueOr};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

/// The file the backend is about to start as `generation`, if it's one of My files.
static OFFER: Mutex<Option<(u64, PathBuf)>> = Mutex::new(None);

/// No seek asked for.
const NO_SEEK: u64 = u64::MAX;

/// The backend starts song `id` as `generation`: the audio thread may play its file direct.
pub fn offer(generation: u64, id: &str) {
    *OFFER.lock().unwrap() = crate::player::local_source::path(id).map(|p| (generation, p));
}

/// The generation that failed direct: opened again, it plays the usual way.
static REFUSED: AtomicU64 = AtomicU64::new(0);

/// The file offered for `generation`, unless `AERI_DIRECT=0` or it failed direct before.
pub fn take(generation: u64) -> Option<PathBuf> {
    let offered = OFFER.lock().unwrap().take().filter(|(g, _)| *g == generation && REFUSED.load(Ordering::Relaxed) != generation).map(|(_, p)| p);
    offered.filter(|_| std::env::var("AERI_DIRECT").map_or(true, |v| v != "0"))
}

pub fn refuse(generation: u64) {
    REFUSED.store(generation, Ordering::Relaxed);
}

/// What the audio thread and the writing thread share.
#[derive(Default)]
struct Ctl {
    stop: AtomicBool,
    paused: AtomicBool,
    /// Where to go, ms (`NO_SEEK`: nowhere).
    seek: AtomicU64,
    /// f32 bits; 1.0 leaves the samples as they are.
    gain: AtomicU32,
    /// Heard so far (what's gone out of the card), ms.
    pos_ms: AtomicU64,
    /// Played to the end.
    done: AtomicBool,
    failed: Mutex<Option<String>>,
}

/// A song playing direct. Dropping it stops it and lets go of the card.
pub struct Direct {
    ctl: Arc<Ctl>,
    thread: Option<std::thread::JoinHandle<()>>,
    pub duration: Option<Duration>,
    pub rate: u32,
}

impl Direct {
    pub fn pause(&self, paused: bool) {
        self.ctl.paused.store(paused, Ordering::Relaxed);
    }

    pub fn seek(&self, to: Duration) {
        self.ctl.seek.store(to.as_millis() as u64, Ordering::Relaxed);
        self.ctl.pos_ms.store(to.as_millis() as u64, Ordering::Relaxed);
    }

    pub fn set_gain(&self, gain: f32) {
        self.ctl.gain.store(gain.to_bits(), Ordering::Relaxed);
    }

    pub fn position(&self) -> Duration {
        Duration::from_millis(self.ctl.pos_ms.load(Ordering::Relaxed))
    }

    pub fn done(&self) -> bool {
        self.ctl.done.load(Ordering::Relaxed)
    }

    pub fn failed(&self) -> Option<String> {
        self.ctl.failed.lock().unwrap().take()
    }
}

impl Drop for Direct {
    fn drop(&mut self) {
        self.ctl.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        log::info!("audio: direct output ended");
    }
}

/// The ALSA format for a file `bits` deep: 16-bit as it is, deeper in 32-bit words.
fn format_for(bits: u32) -> Format {
    if bits <= 16 { Format::S16LE } else { Format::S32LE }
}

/// `samples` (full-scale i32, as symphonia gives them) as stereo, at `gain`: 1.0 leaves them
/// untouched, so the file's bits go out as they are.
fn to_stereo(samples: &[i32], channels: usize, gain: f32, out: &mut Vec<i32>) {
    out.clear();
    let scale = |s: i32| if gain >= 1.0 { s } else { (f64::from(s) * f64::from(gain)) as i32 };
    if channels == 1 {
        out.extend(samples.iter().flat_map(|&s| [scale(s); 2]));
    } else {
        out.extend(samples.iter().map(|&s| scale(s)));
    }
}

/// Opens `path` and the card `device` ("hw:CARD=XI1,DEV=0") at the file's own rate, from `at`.
/// Fails (for the usual engine to play it) on a file it can't decode, more than two
/// channels, or a card that won't take the rate or format.
pub fn start(path: &Path, device: &str, at: Duration, gain: f32) -> anyhow::Result<Direct> {
    let file = std::fs::File::open(path)?;
    let mut hint = Hint::new();
    hint.with_extension("flac");
    let probed = symphonia::default::get_probe().format(&hint, MediaSourceStream::new(Box::new(file), Default::default()), &FormatOptions::default(), &MetadataOptions::default())?;
    let format = probed.format;
    let track = format.default_track().ok_or_else(|| anyhow::anyhow!("no audio track"))?;
    let params = track.codec_params.clone();
    let rate = params.sample_rate.ok_or_else(|| anyhow::anyhow!("no sample rate"))?;
    let bits = params.bits_per_sample.unwrap_or(16);
    let channels = params.channels.map_or(2, |c| c.count());
    anyhow::ensure!((1..=2).contains(&channels), "{channels} channels");
    let decoder = symphonia::default::get_codecs().make(&params, &DecoderOptions::default())?;
    let duration = params.n_frames.map(|n| Duration::from_secs_f64(n as f64 / f64::from(rate)));

    let pcm = PCM::new(device, Direction::Playback, false)?;
    let fmt = format_for(bits);
    {
        let hw = HwParams::any(&pcm)?;
        hw.set_access(Access::RWInterleaved)?;
        hw.set_format(fmt)?;
        hw.set_channels(2)?;
        hw.set_rate_resample(false)?;
        hw.set_rate(rate, ValueOr::Nearest)?;
        // Deep enough that the Pi keeps up at 192 kHz, short enough for pause and skip to feel quick.
        hw.set_buffer_time_near(200_000, ValueOr::Nearest)?;
        hw.set_period_time_near(50_000, ValueOr::Nearest)?;
        pcm.hw_params(&hw)?;
    }
    let got = pcm.hw_params_current()?.get_rate()?;
    anyhow::ensure!(got == rate, "card took {got} Hz, not {rate}");
    {
        let (buffer, period) = {
            let hw = pcm.hw_params_current()?;
            (hw.get_buffer_size()?, hw.get_period_size()?)
        };
        let sw = pcm.sw_params_current()?;
        sw.set_start_threshold(buffer - period)?;
        pcm.sw_params(&sw)?;
    }
    log::info!("audio: direct output {rate} Hz {} for {}", if fmt == Format::S16LE { "S16" } else { "S32" }, path.display());

    let ctl = Arc::new(Ctl { seek: AtomicU64::new(if at.is_zero() { NO_SEEK } else { at.as_millis() as u64 }), gain: AtomicU32::new(gain.to_bits()), pos_ms: AtomicU64::new(at.as_millis() as u64), ..Default::default() });
    let c = ctl.clone();
    let thread = std::thread::Builder::new().name("direct".into()).spawn(move || {
        raise_priority();
        if let Err(e) = play(&pcm, fmt, format, decoder, u64::from(rate), channels, &c) {
            log::warn!("audio: direct output failed: {e:#}");
            *c.failed.lock().unwrap() = Some(format!("{e:#}"));
        }
    })?;
    Ok(Direct { ctl, thread: Some(thread), duration, rate })
}

/// A real-time priority if the system allows it without root (an rtprio limit); else as is.
fn raise_priority() {
    let param = libc::sched_param { sched_priority: 10 };
    // SAFETY: plain syscall on this thread with a valid parameter.
    if unsafe { libc::sched_setscheduler(0, libc::SCHED_FIFO, &param) } != 0 {
        // SAFETY: as above.
        unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, -10) };
    }
}

fn play(pcm: &PCM, fmt: Format, mut format: Box<dyn FormatReader>, mut decoder: Box<dyn symphonia::core::codecs::Decoder>, rate: u64, channels: usize, ctl: &Ctl) -> anyhow::Result<()> {
    let track_id = format.default_track().map_or(0, |t| t.id);
    let (io32, io16) = if fmt == Format::S16LE { (None, Some(pcm.io_i16()?)) } else { (Some(pcm.io_i32()?), None) };
    let mut out = Vec::new();
    let mut narrow: Vec<i16> = Vec::new();
    let mut buf: Option<SampleBuffer<i32>> = None;
    // Frames before `skip_to` are dropped (an accurate seek lands a little before it).
    let mut skip_to = 0u64;
    // Frames of the song sent to the card so far (counted here, not from the packets' own stamps).
    let mut played = 0u64;
    let mut stopped = false;
    while !ctl.stop.load(Ordering::Relaxed) {
        let seek = ctl.seek.swap(NO_SEEK, Ordering::Relaxed);
        if seek != NO_SEEK {
            let ts = seek * rate / 1000;
            let to = format.seek(SeekMode::Accurate, SeekTo::TimeStamp { ts, track_id })?;
            decoder.reset();
            let _ = pcm.drop();
            pcm.prepare()?;
            skip_to = to.required_ts;
            played = to.required_ts;
        }
        if ctl.paused.load(Ordering::Relaxed) {
            if !stopped {
                // What the card still holds is dropped: playing again goes on from what was heard.
                let heard = ctl.pos_ms.load(Ordering::Relaxed);
                let _ = pcm.drop();
                let _ = ctl.seek.compare_exchange(NO_SEEK, heard, Ordering::Relaxed, Ordering::Relaxed);
                stopped = true;
            }
            std::thread::sleep(Duration::from_millis(20));
            continue;
        }
        stopped = false;
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(symphonia::core::errors::Error::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                let _ = pcm.drain();
                ctl.done.store(true, Ordering::Relaxed);
                return Ok(());
            }
            Err(e) => return Err(e.into()),
        };
        if packet.track_id() != track_id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(d) => d,
            Err(symphonia::core::errors::Error::DecodeError(e)) => {
                log::debug!("audio: direct output skipped a bad frame: {e}");
                continue;
            }
            Err(e) => return Err(e.into()),
        };
        let b = buf.get_or_insert_with(|| SampleBuffer::new(decoded.capacity() as u64, *decoded.spec()));
        if b.capacity() < decoded.capacity() * channels {
            *b = SampleBuffer::new(decoded.capacity() as u64, *decoded.spec());
        }
        b.copy_interleaved_ref(decoded);
        let frames = (b.samples().len() / channels) as u64;
        let drop = skip_to.saturating_sub(packet.ts()).min(frames) as usize;
        to_stereo(&b.samples()[drop * channels..], channels, f32::from_bits(ctl.gain.load(Ordering::Relaxed)), &mut out);
        played += frames - drop as u64;
        let mut left: &[i32] = &out;
        while !left.is_empty() && !ctl.stop.load(Ordering::Relaxed) {
            let written = match (&io32, &io16) {
                (Some(io), _) => io.writei(left),
                (_, Some(io)) => {
                    narrow.clear();
                    narrow.extend(left.iter().map(|&s| (s >> 16) as i16));
                    io.writei(&narrow)
                }
                _ => unreachable!(),
            };
            match written {
                Ok(n) => left = &left[n * 2..],
                Err(e) => {
                    log::debug!("audio: direct output: {e}");
                    pcm.try_recover(e, true)?;
                }
            }
        }
        let delay = pcm.delay().unwrap_or(0).max(0) as u64;
        ctl.pos_ms.store(played.saturating_sub(delay) * 1000 / rate, Ordering::Relaxed);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_volume_leaves_samples_as_they_are() {
        let mut out = Vec::new();
        to_stereo(&[i32::MIN, -1, 0, 1, i32::MAX, 256], 2, 1.0, &mut out);
        assert_eq!(out, [i32::MIN, -1, 0, 1, i32::MAX, 256]);
        to_stereo(&[7, -9], 1, 1.0, &mut out);
        assert_eq!(out, [7, 7, -9, -9]);
        to_stereo(&[1000, -1000], 2, 0.5, &mut out);
        assert_eq!(out, [500, -500]);
    }

    #[test]
    fn depth_picks_the_format() {
        assert_eq!(format_for(16), Format::S16LE);
        assert_eq!(format_for(24), Format::S32LE);
        assert_eq!(format_for(32), Format::S32LE);
    }
}
