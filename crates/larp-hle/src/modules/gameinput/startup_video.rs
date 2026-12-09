//! The startup video: an `intro.mp4` beside the layer, played full screen
//! from the title's start in place of the pipeline progress panel and over
//! the title's start screen, until the title is in play.
//!
//! - Where: `LARP_STARTUP_VIDEO` names the file; else `intro.mp4` in the
//!   folder of `larp.exe` or the one above it. `LARP_STARTUP_VIDEO=0` (or
//!   `off`, `false`, `no`) turns it off; with no file there is no video.
//! - Picture and sound come from Media Foundation (the host's): the picture
//!   as RGB32 frames (at most 1280x720, letterboxed by the overlay), the
//!   sound as 16-bit PCM played through WASAPI in shared mode.
//! - It plays (again from its start at its end) until the title is in play,
//!   then it is cut at once, mid-pass too; the in-play check only counts once
//!   the title is let go from its start screen. Esc or Space skips it.
//! - The start screen: while the title is held at its menu for the
//!   pipelines (`larp_gpu::pipeline::holding_input`) it hears nothing; once
//!   it is let go, the stand-in pad presses A once for it
//!   (`LARP_STARTUP_PRESSES`, 0 to 3, default 1), so the start screen is
//!   passed with no key from the player.
//! - With the video on, the title's own Bink intro is skipped too
//!   (`crate::modules::bink`).
//! - Over the video, at the top: "Loading", a percentage and a bar ([`Bar`]):
//!   the pipelines made up to 90%, the world's load after the title is let
//!   go up to 99%, 100% in play.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use larp_gpu::overlay::{self, Painter};

/// The video runs (from its start until it is cut or skipped).
static PLAYING: AtomicBool = AtomicBool::new(false);
static SKIP: AtomicBool = AtomicBool::new(false);
/// The mapped title image, for the in-play check (0: unknown build).
static TITLE_BASE: AtomicUsize = AtomicUsize::new(0);
/// The automatic start-screen presses.
static PRESS: Mutex<Press> = Mutex::new(Press { armed: false, held_seen: false, let_go: None, done: false });

/// The largest picture the video is decoded at; the overlay scales it up.
const MOST: (u32, u32) = (1280, 720);
/// After the title is let go: the first press, the gap between presses and
/// how long each is held.
const FIRST_PRESS: Duration = Duration::from_millis(1500);
const PRESS_GAP: Duration = Duration::from_millis(2500);
const PRESS_HELD: Duration = Duration::from_millis(150);
/// The title let go and still not in play this long after: the video stops
/// (a menu of the title's may be waiting for the player).
const MOST_AFTER_LET_GO: Duration = Duration::from_secs(120);
/// The title is not held at its menu within this long: no press is made.
const NO_HOLD: Duration = Duration::from_secs(90);
/// Build 1.0.2.1, the image the in-play globals are read from.
const BUILD_1_0_2_1: &str = "b99f876b74d4a77f";
/// The load bar: the part of it the pipelines fill, how fast the world's
/// load after them nears 99% (a third of what is left in this long), and
/// how long 100% stays before the bar goes.
const PIPELINES_PART: f64 = 90.0;
const WORLD_LOAD_PACE: f64 = 20.0;
const FULL_SHOWN: Duration = Duration::from_millis(1500);

struct Press {
    armed: bool,
    held_seen: bool,
    let_go: Option<Instant>,
    done: bool,
}

fn off(value: &str) -> bool {
    matches!(value.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no")
}

/// The video file, if the video is on: looked for once.
pub(crate) fn file() -> Option<&'static PathBuf> {
    static FILE: OnceLock<Option<PathBuf>> = OnceLock::new();
    FILE.get_or_init(|| {
        let asked = std::env::var("LARP_STARTUP_VIDEO").ok();
        if asked.as_deref().is_some_and(off) {
            tracing::info!("startup video: off (LARP_STARTUP_VIDEO=0)");
            return None;
        }
        let mut places = Vec::new();
        if let Some(path) = asked.filter(|v| !v.trim().is_empty()) {
            places.push(PathBuf::from(path.trim()));
        }
        if let Ok(exe) = std::env::current_exe()
            && let Some(dir) = exe.parent()
        {
            places.push(dir.join("intro.mp4"));
            if let Some(up) = dir.parent() {
                places.push(up.join("intro.mp4"));
            }
        }
        let found = places.into_iter().find(|p| p.is_file());
        match &found {
            Some(path) => tracing::info!(path = %path.display(), "startup video: found"),
            None => tracing::info!("startup video: no intro.mp4 beside larp.exe or above it, none is played"),
        }
        found
    })
    .as_ref()
}

/// Whether the startup video is on (a file to play).
pub(crate) fn on() -> bool {
    file().is_some()
}

/// How many start-screen presses are made.
fn presses() -> u32 {
    std::env::var("LARP_STARTUP_PRESSES").ok().and_then(|v| v.trim().parse::<u32>().ok()).unwrap_or(1).min(3)
}

/// Starts the video and arms the start-screen press, just before the
/// title's code runs. `hash` and `base` are the title image's.
pub(super) fn start(hash: &str, base: usize) {
    let Some(path) = file().cloned() else {
        return;
    };
    if hash.to_ascii_lowercase().starts_with(BUILD_1_0_2_1) {
        TITLE_BASE.store(base, Ordering::Release);
    } else {
        tracing::warn!("startup video: not build 1.0.2.1, it is not cut when the title is in play (Esc skips it)");
    }
    if presses() > 0 {
        PRESS.lock().unwrap_or_else(|e| e.into_inner()).armed = true;
    }
    PLAYING.store(true, Ordering::Release);
    larp_gpu::pipeline::hide_progress(true);
    let spawned = std::thread::Builder::new().name("larp-startup-video".into()).spawn(move || {
        let started = Instant::now();
        let outcome = play(&path);
        PLAYING.store(false, Ordering::Release);
        overlay::hide();
        larp_gpu::pipeline::hide_load_bar();
        larp_gpu::pipeline::hide_progress(false);
        match outcome {
            Ok(why) => tracing::info!(
                ms = started.elapsed().as_millis() as u64,
                frames = FRAMES_SHOWN.load(Ordering::Relaxed),
                why,
                "startup video: ended"
            ),
            Err(error) => tracing::warn!(%error, "startup video: could not be played"),
        }
    });
    if let Err(error) = spawned {
        PLAYING.store(false, Ordering::Release);
        larp_gpu::pipeline::hide_progress(false);
        tracing::warn!(%error, "startup video: no thread for it");
    }
}

/// The title is in play (no front end, pause or map, and a local player).
fn in_play() -> bool {
    match TITLE_BASE.load(Ordering::Acquire) {
        0 => false,
        base => crate::vehicle::in_play_at(base),
    }
}

/// Whether the stand-in pad presses A now for the title's start screen:
/// asked at every input poll.
pub(super) fn press_a() -> bool {
    let mut p = PRESS.lock().unwrap_or_else(|e| e.into_inner());
    if !p.armed || p.done {
        return false;
    }
    if larp_gpu::pipeline::holding_input() {
        p.held_seen = true;
        p.let_go = None;
        return false;
    }
    // The title's threads wait for the pipelines while it is held, so its
    // polls may never fall inside the hold: the hold having been is enough.
    if larp_gpu::pipeline::held_once() {
        p.held_seen = true;
    }
    let now = Instant::now();
    if !p.held_seen {
        // Not held yet: the press waits for the hold, or gives up.
        static FIRST_ASK: OnceLock<Instant> = OnceLock::new();
        if now.duration_since(*FIRST_ASK.get_or_init(Instant::now)) > NO_HOLD {
            p.done = true;
            tracing::info!("startup video: the title was never held at its menu, no start-screen press is made");
        }
        return false;
    }
    let let_go = *p.let_go.get_or_insert_with(|| {
        tracing::info!("startup video: the title is let go, pressing A for its start screen");
        now
    });
    if in_play() {
        p.done = true;
        return false;
    }
    let since = now.duration_since(let_go);
    let count = presses();
    let Some(after_first) = since.checked_sub(FIRST_PRESS) else {
        return false;
    };
    let n = (after_first.as_millis() / PRESS_GAP.as_millis()) as u32;
    if n >= count {
        p.done = true;
        tracing::info!(presses = count, "startup video: start-screen presses made");
        return false;
    }
    after_first - PRESS_GAP * n < PRESS_HELD
}

/// When the title was let go (for the video's own limit).
fn let_go() -> Option<Instant> {
    PRESS.lock().unwrap_or_else(|e| e.into_inner()).let_go
}

/// Esc or Space pressed (an edge): the video is skipped.
pub(super) fn key_changed(was_down: bool, is_down: bool) {
    if !was_down && is_down && PLAYING.load(Ordering::Acquire) && !SKIP.swap(true, Ordering::AcqRel) {
        tracing::info!("startup video: skipped");
    }
}

/// Why the video stops between two frames, if it does.
fn stop_now() -> Option<&'static str> {
    if SKIP.load(Ordering::Acquire) {
        return Some("skipped");
    }
    if let_go().is_some() && in_play() {
        return Some("the title is in play");
    }
    if let_go().is_some_and(|at| at.elapsed() > MOST_AFTER_LET_GO) {
        return Some("the title was let go long ago and is still not in play");
    }
    None
}

fn play(path: &std::path::Path) -> windows::core::Result<&'static str> {
    use windows::Win32::Media::MediaFoundation::*;
    use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
    use windows::Win32::System::Variant::VT_I8;
    use windows::core::{GUID, HSTRING};

    // SAFETY: COM and Media Foundation calls on this thread, with live
    // objects and buffers locked while they are read.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET)?;
        let mut attributes = None;
        MFCreateAttributes(&mut attributes, 2)?;
        let attributes = attributes.ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?;
        attributes.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1)?;
        let reader = MFCreateSourceReaderFromURL(&HSTRING::from(path.as_os_str()), &attributes)?;

        let video_stream = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
        let audio_stream = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
        reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
        reader.SetStreamSelection(video_stream, true)?;

        // The picture: RGB32, at most `MOST`, its shape kept.
        let native = reader.GetCurrentMediaType(video_stream)?;
        let size = native.GetUINT64(&MF_MT_FRAME_SIZE)?;
        let (nw, nh) = ((size >> 32) as u32, size as u32);
        let scale = (f64::from(MOST.0) / f64::from(nw.max(1))).min(f64::from(MOST.1) / f64::from(nh.max(1))).min(1.0);
        let want = (((f64::from(nw) * scale) as u32) & !1, ((f64::from(nh) * scale) as u32) & !1);
        let rgb = MFCreateMediaType()?;
        rgb.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        rgb.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
        rgb.SetUINT64(&MF_MT_FRAME_SIZE, (u64::from(want.0) << 32) | u64::from(want.1))?;
        if reader.SetCurrentMediaType(video_stream, None, &rgb).is_err() {
            // Not scaled: at the video's own size.
            rgb.DeleteItem(&MF_MT_FRAME_SIZE)?;
            reader.SetCurrentMediaType(video_stream, None, &rgb)?;
        }
        let current = reader.GetCurrentMediaType(video_stream)?;
        let size = current.GetUINT64(&MF_MT_FRAME_SIZE)?;
        let (width, height) = ((size >> 32) as u32, size as u32);
        let stride = current.GetUINT32(&MF_MT_DEFAULT_STRIDE).map_or((width * 4) as i32, |s| s as i32);

        // The sound: 16-bit PCM at the video's own rate and channels.
        let mut sound = None;
        if reader.SetStreamSelection(audio_stream, true).is_ok() {
            let pcm = MFCreateMediaType()?;
            pcm.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
            pcm.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)?;
            pcm.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
            if reader.SetCurrentMediaType(audio_stream, None, &pcm).is_ok() {
                let t = reader.GetCurrentMediaType(audio_stream)?;
                let channels = t.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)?;
                let rate = t.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)?;
                sound = Some((channels as u16, rate));
            } else {
                reader.SetStreamSelection(audio_stream, false)?;
            }
        }
        tracing::info!(native_width = nw, native_height = nh, width, height, ?sound, "startup video: playing");

        // The streams' real numbers, to tell the samples apart.
        let mut kinds: Vec<(u32, bool)> = Vec::new();
        let mut is_video = |index: u32| -> bool {
            if let Some(&(_, v)) = kinds.iter().find(|(i, _)| *i == index) {
                return v;
            }
            let v = reader
                .GetCurrentMediaType(index)
                .and_then(|t| t.GetGUID(&MF_MT_MAJOR_TYPE))
                .is_ok_and(|g: GUID| g == MFMediaType_Video);
            kinds.push((index, v));
            v
        };

        let audio = sound.map(|(channels, rate)| {
            let (tx, rx) = mpsc::channel::<Vec<u8>>();
            let thread = std::thread::Builder::new()
                .name("larp-startup-video-sound".into())
                .spawn(move || {
                    if let Err(error) = sound_out(&rx, channels, rate) {
                        tracing::warn!(%error, "startup video: no sound");
                    }
                })
                .ok();
            (tx, thread)
        });
        let sender: Option<&Sender<Vec<u8>>> = audio.as_ref().map(|(tx, _)| tx);

        let mut bar = Bar::default();
        let mut clock = Instant::now();
        let mut ended_video = false;
        let mut ended_audio = sound.is_none();
        let why = loop {
            if let Some(why) = stop_now() {
                break why;
            }
            if ended_video && ended_audio {
                if let Some(why) = stop_now() {
                    break why;
                }
                let mut at = PROPVARIANT::default();
                (*at.Anonymous.Anonymous).vt = VT_I8;
                (*at.Anonymous.Anonymous).Anonymous.hVal = 0;
                reader.SetCurrentPosition(&GUID::zeroed(), &at)?;
                clock = Instant::now();
                ended_video = false;
                ended_audio = sound.is_none();
                continue;
            }
            let mut index = 0u32;
            let mut flags = 0u32;
            let mut stamp = 0i64;
            let mut sample: Option<IMFSample> = None;
            reader.ReadSample(
                MF_SOURCE_READER_ANY_STREAM.0 as u32,
                0,
                Some(&mut index),
                Some(&mut flags),
                Some(&mut stamp),
                Some(&mut sample),
            )?;
            let video = is_video(index);
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                if video {
                    ended_video = true;
                } else {
                    ended_audio = true;
                }
            }
            let Some(sample) = sample else {
                continue;
            };
            let buffer = sample.ConvertToContiguousBuffer()?;
            if video {
                let due = clock + Duration::from_nanos(stamp.max(0) as u64 * 100);
                let pixels = frame(&buffer, width, height, stride)?;
                if let Some(wait) = due.checked_duration_since(Instant::now()) {
                    std::thread::sleep(wait);
                }
                let pixels = Arc::new(pixels);
                let painter: Painter = Arc::new(move |_, _| Some((width, height, (*pixels).clone())));
                overlay::show_stretched_painted(painter);
                bar.update();
                FRAMES_SHOWN.fetch_add(1, Ordering::Relaxed);
            } else if let Some(tx) = sender {
                let mut at = std::ptr::null_mut();
                let mut len = 0u32;
                buffer.Lock(&mut at, None, Some(&mut len))?;
                let bytes = std::slice::from_raw_parts(at, len as usize).to_vec();
                buffer.Unlock()?;
                let _ = tx.send(bytes);
            }
        };
        // The sound ends with the picture.
        if let Some((tx, thread)) = audio {
            SOUND_STOP.store(true, Ordering::Release);
            drop(tx);
            if let Some(thread) = thread {
                let _ = thread.join();
            }
        }
        drop(reader);
        let _ = MFShutdown();
        Ok(why)
    }
}

/// The load bar over the video: how far the start is, as a percentage
/// that never goes back. Updated at each frame; shown again only when the
/// percentage changes.
#[derive(Default)]
struct Bar {
    shown: Option<u8>,
    held_seen: bool,
    let_go: Option<Instant>,
    full_since: Option<Instant>,
    gone: bool,
}

impl Bar {
    fn update(&mut self) {
        if self.gone {
            return;
        }
        let now = Instant::now();
        if larp_gpu::pipeline::holding_input() {
            self.held_seen = true;
            self.let_go = None;
        } else if self.held_seen && self.let_go.is_none() {
            self.let_go = Some(now);
        }
        let (made, of) = larp_gpu::pipeline::load_count();
        let percent = percent(in_play(), self.let_go.map(|at| now.duration_since(at)), made, of)
            .max(self.shown.unwrap_or(0));
        if percent >= 100 && self.full_since.get_or_insert(now).elapsed() >= FULL_SHOWN {
            larp_gpu::pipeline::hide_load_bar();
            self.gone = true;
            return;
        }
        if self.shown != Some(percent) {
            self.shown = Some(percent);
            larp_gpu::pipeline::show_load_bar(percent);
        }
    }
}

/// How far the start is: 100 in play; after the title is let go
/// (`since_let_go`), from [`PIPELINES_PART`] towards 99; before, the
/// pipelines `made` of `of` in [`PIPELINES_PART`].
fn percent(in_play: bool, since_let_go: Option<Duration>, made: u64, of: u64) -> u8 {
    if in_play {
        return 100;
    }
    let p = match since_let_go {
        Some(t) => PIPELINES_PART + (99.0 - PIPELINES_PART) * (1.0 - (-t.as_secs_f64() / WORLD_LOAD_PACE).exp()),
        None if of == 0 => 0.0,
        None => made.min(of) as f64 / of as f64 * PIPELINES_PART,
    };
    p.clamp(0.0, 99.0) as u8
}

/// One frame as the overlay's RGBA pixels, from RGB32 (B, G, R, X) rows
/// `stride` bytes apart (a negative stride: bottom row first).
///
/// # Safety
/// `buffer` holds a `width` x `height` RGB32 frame.
unsafe fn frame(
    buffer: &windows::Win32::Media::MediaFoundation::IMFMediaBuffer,
    width: u32,
    height: u32,
    stride: i32,
) -> windows::core::Result<Vec<[u8; 4]>> {
    let (w, h) = (width as usize, height as usize);
    let mut at = std::ptr::null_mut();
    let mut len = 0u32;
    // SAFETY: the caller's; the buffer is read only while it is locked.
    unsafe {
        buffer.Lock(&mut at, None, Some(&mut len))?;
        let bytes = std::slice::from_raw_parts(at, len as usize);
        let pitch = stride.unsigned_abs() as usize;
        let mut out = Vec::with_capacity(w * h);
        if pitch >= w * 4 && bytes.len() >= pitch * (h - 1) + w * 4 {
            for y in 0..h {
                let row = if stride < 0 { h - 1 - y } else { y };
                let line = &bytes[row * pitch..row * pitch + w * 4];
                out.extend(line.chunks_exact(4).map(|p| [p[2], p[1], p[0], 255]));
            }
        } else {
            out.resize(w * h, [0, 0, 0, 255]);
        }
        buffer.Unlock()?;
        Ok(out)
    }
}

/// Frames handed to the overlay (for the log and the test).
static FRAMES_SHOWN: AtomicUsize = AtomicUsize::new(0);

/// Set when the picture ends: the sound stops at once.
static SOUND_STOP: AtomicBool = AtomicBool::new(false);

/// Plays what `rx` brings (16-bit PCM, `channels` x `rate`) on the default
/// output in shared mode, Windows converting it to the mix format.
fn sound_out(rx: &Receiver<Vec<u8>>, channels: u16, rate: u32) -> windows::core::Result<()> {
    use windows::Win32::Media::Audio::*;
    use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};

    let block = usize::from(channels) * 2;
    let format = WAVEFORMATEX {
        wFormatTag: 1, // WAVE_FORMAT_PCM
        nChannels: channels,
        nSamplesPerSec: rate,
        nAvgBytesPerSec: rate * block as u32,
        nBlockAlign: block as u16,
        wBitsPerSample: 16,
        cbSize: 0,
    };
    // SAFETY: COM calls on this thread; the buffer is written only between
    // `GetBuffer` and `ReleaseBuffer`, at most the frames asked for.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = devices.GetDefaultAudioEndpoint(eRender, eConsole)?;
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
            5_000_000,
            0,
            &format,
            None,
        )?;
        let size = client.GetBufferSize()? as usize;
        let render: IAudioRenderClient = client.GetService()?;
        let mut pending: VecDeque<u8> = VecDeque::new();
        let mut started = false;
        let mut open = true;
        loop {
            if SOUND_STOP.load(Ordering::Acquire) || SKIP.load(Ordering::Acquire) {
                break;
            }
            loop {
                match rx.try_recv() {
                    Ok(bytes) => pending.extend(bytes),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        open = false;
                        break;
                    }
                }
            }
            if !open && pending.len() < block {
                break;
            }
            let free = size - client.GetCurrentPadding()? as usize;
            let frames = free.min(pending.len() / block);
            if frames > 0 {
                let data = render.GetBuffer(frames as u32)?;
                let out = std::slice::from_raw_parts_mut(data, frames * block);
                for (o, b) in out.iter_mut().zip(pending.drain(..frames * block)) {
                    *o = b;
                }
                render.ReleaseBuffer(frames as u32, 0)?;
                if !started {
                    client.Start()?;
                    started = true;
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        if started {
            client.Stop()?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `LARP_TEST_MP4=<file> cargo test -p larp-hle startup_video -- --ignored`:
    /// three seconds of the file decoded (and heard).
    #[test]
    #[ignore = "needs LARP_TEST_MP4, a video file"]
    fn a_file_is_decoded_on_its_clock() {
        let path = std::env::var("LARP_TEST_MP4").expect("LARP_TEST_MP4");
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_secs(3));
            SKIP.store(true, Ordering::Release);
        });
        let why = play(std::path::Path::new(&path)).expect("plays");
        let frames = FRAMES_SHOWN.load(Ordering::Relaxed);
        eprintln!("{why}: {frames} frames in 3 s");
        assert_eq!(why, "skipped");
        assert!(frames >= 30, "{frames} frames");
    }

    #[test]
    fn the_load_bar_counts_pipelines_then_the_world_load() {
        assert_eq!(percent(false, None, 0, 0), 0);
        assert_eq!(percent(false, None, 50, 100), 45);
        assert_eq!(percent(false, None, 100, 100), 90);
        assert_eq!(percent(false, Some(Duration::ZERO), 0, 0), 90);
        assert_eq!(percent(false, Some(Duration::from_secs(20)), 0, 0), 95);
        assert_eq!(percent(false, Some(Duration::from_secs(3600)), 0, 0), 99);
        assert_eq!(percent(true, None, 0, 10), 100);
    }

    #[test]
    fn only_an_explicit_off_turns_it_off() {
        for v in ["0", " 0 ", "off", "FALSE", "no"] {
            assert!(off(v), "{v}");
        }
        for v in ["1", "", "C:\\intro.mp4", "on"] {
            assert!(!off(v), "{v}");
        }
    }
}
