//! Plays a sound asset for Properties' preview on a `Sound` or an
//! `AudioPlayer`: [`decode`] turns the asset's bytes (OGG Vorbis, MP3, WAV
//! or FLAC, what Roblox accepts) into samples, and [`play`] sends them to
//! the default output from a given frame, on a thread of its own, until
//! they run out or the [`Playback`] is stopped or dropped. Its
//! [`Playback::position`] is where a pause resumes from.
//!
//! wavey: the output itself (and the device list) lives in `wavey_audio`,
//! shared with the Player; this words its errors for the editor.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use futures::channel::oneshot;

pub(crate) use wavey_audio::{devices, DeviceInfo, Devices, Source};
pub(crate) use wavey_sim::audio::{decode, Clip};

/// What the preview's output thread reads: the clip, where it is in it,
/// and how loud.
pub(crate) struct Cursor {
    clip: Arc<Clip>,
    frame: Arc<AtomicUsize>,
    gain: f32,
}

impl Cursor {
    /// The next `frames` frames at the gain (fewer at the end), advancing.
    fn take(&self, frames: usize) -> impl Iterator<Item = f32> + '_ {
        let channels = self.clip.channels as usize;
        let start = self.frame.load(Ordering::Acquire).min(self.clip.frames());
        let end = (start + frames).min(self.clip.frames());
        self.frame.store(end, Ordering::Release);
        self.clip.samples[start * channels..end * channels]
            .iter()
            .map(|s| (s * self.gain).clamp(-1., 1.))
    }
}

impl Source for Cursor {
    fn channels(&self) -> u16 {
        self.clip.channels
    }
    fn rate(&self) -> u32 {
        self.clip.rate
    }
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let channels = self.clip.channels as usize;
        let frames = out.len() / channels;
        let mut n = 0;
        for (slot, sample) in out.iter_mut().zip(self.take(frames)) {
            *slot = sample;
            n += 1;
        }
        n / channels
    }
}

/// A sound playing. Stopping (or dropping) it cuts it off.
pub(crate) struct Playback {
    stop: Option<oneshot::Sender<()>>,
    frame: Arc<AtomicUsize>,
    finished: Arc<AtomicBool>,
    error: Arc<Mutex<Option<String>>>,
}

impl Playback {
    /// The frame the output has reached (handed to the sound server, which
    /// keeps about a tenth of a second queued).
    pub(crate) fn position(&self) -> usize {
        self.frame.load(Ordering::Acquire)
    }

    /// Played to its end, or failed.
    pub(crate) fn is_finished(&self) -> bool {
        self.finished.load(Ordering::Acquire)
    }

    /// Why the output failed, once it has.
    pub(crate) fn error(&self) -> Option<String> {
        self.error.lock().ok()?.clone()
    }
}

impl Drop for Playback {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
    }
}

/// Starts `clip` at frame `from` on the default output at `volume`
/// (Roblox's scale: 1 is the file as it is, louder is clipped).
pub(crate) fn play(clip: Arc<Clip>, from: usize, volume: f32) -> Playback {
    let frame = Arc::new(AtomicUsize::new(from));
    let cursor = Cursor {
        clip,
        frame: frame.clone(),
        gain: volume.max(0.),
    };
    let (stop, stopped) = oneshot::channel();
    let finished = Arc::new(AtomicBool::new(false));
    let error = Arc::new(Mutex::new(None));
    let (done, failed) = (finished.clone(), error.clone());
    std::thread::Builder::new()
        .name("sound-preview".into())
        .spawn(move || {
            if let Err(err) = wavey_audio::run(cursor, stopped, "sound preview") {
                if let Ok(mut slot) = failed.lock() {
                    *slot = Some(localized(err));
                }
            }
            done.store(true, Ordering::Release);
        })
        .expect("spawning the sound preview thread");
    Playback {
        stop: Some(stop),
        frame,
        finished,
        error,
    }
}

/// An output's failure in the editor's language.
fn localized(err: wavey_audio::OutputError) -> String {
    use wavey_audio::OutputError as E;
    match err {
        E::NoServer(err) => t!("misc1-audio-no-server", err = err),
        E::NoDevice => t!("misc1-audio-no-device").into(),
        E::NoFormat(err) => t!("misc1-audio-no-format", err = err),
        E::Samples(format) => t!("misc1-audio-samples", format = format),
        E::ServerRefused(err) => t!("misc1-audio-server-refused", err = err),
        E::Refused(err) => t!("misc1-audio-output-refused", err = err),
        E::Failed(err) => err,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A one-second 440 Hz mono WAV, built by hand.
    fn tone_wav() -> Vec<u8> {
        let rate = 8000u32;
        let samples: Vec<i16> = (0..rate)
            .map(|i| {
                ((i as f32 / rate as f32 * 440. * std::f32::consts::TAU).sin() * 16000.) as i16
            })
            .collect();
        let data = (samples.len() * 2) as u32;
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&rate.to_le_bytes());
        wav.extend_from_slice(&(rate * 2).to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data.to_le_bytes());
        for s in samples {
            wav.extend_from_slice(&s.to_le_bytes());
        }
        wav
    }

    #[test]
    fn a_wav_decodes_to_its_length_and_rate() {
        let clip = decode(tone_wav()).unwrap();
        assert_eq!((clip.channels, clip.rate), (1, 8000));
        assert!((clip.seconds() - 1.).abs() < 0.01);
        let peak = clip.samples.iter().fold(0f32, |m, s| m.max(s.abs()));
        assert!((peak - 16000. / 32768.).abs() < 0.01);
    }

    #[test]
    fn something_else_is_refused() {
        assert!(decode(b"not audio at all".to_vec()).is_err());
    }

    #[test]
    fn a_cursor_walks_from_where_it_starts_at_the_gain() {
        let clip = Arc::new(Clip {
            samples: vec![0.1, 0.2, 0.3, 0.4, 0.5, 0.6],
            channels: 2,
            rate: 10,
        });
        let cursor = Cursor {
            clip,
            frame: Arc::new(AtomicUsize::new(1)),
            gain: 2.,
        };
        let got: Vec<f32> = cursor.take(5).collect();
        assert_eq!(got, vec![0.6, 0.8, 1., 1.]);
        assert_eq!(cursor.frame.load(Ordering::Acquire), 3);
        assert_eq!(cursor.take(1).count(), 0);
    }
}
