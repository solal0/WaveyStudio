//! Sound out of the speakers, for Wavey Studio and Wavey Player: a
//! [`Source`] plays on the chosen output ([`run`]), and [`Mixer`] mixes
//! what a run's sim hears into one stereo stream.
//!
//! Linux talks to the PulseAudio server (PipeWire answers as one) over its
//! own protocol, so there is no ALSA library to build against; Windows and
//! macOS go through `cpal` (WASAPI, Core Audio).
//!
//! wavey: moved out of `wavey_studio` (`audio.rs`, `shell/local_run/sound.rs`)
//! so the Player plays sound without the editor (spec §9.1).

use std::sync::Mutex;

use futures::channel::oneshot;

mod mix;

pub use mix::Mixer;

/// What an output pulls samples from: interleaved `f32` frames at its own
/// channel count and rate.
pub trait Source: Send + 'static {
    fn channels(&self) -> u16;
    fn rate(&self) -> u32;
    /// Fills `out` (whole frames) and says how many frames it wrote; 0 is
    /// the end.
    fn fill(&mut self, out: &mut [f32]) -> usize;
}

/// The output the player picked, `None` for the
/// system's default; read as each output starts.
static OUTPUT_DEVICE: Mutex<Option<String>> = Mutex::new(None);

pub fn set_output_device(device: Option<String>) {
    if let Ok(mut current) = OUTPUT_DEVICE.lock() {
        *current = device;
    }
}

pub(crate) fn output_device() -> Option<String> {
    OUTPUT_DEVICE.lock().ok()?.clone()
}

/// A device the system has: its name (what picks it) and what to show.
#[derive(Clone, Debug, PartialEq)]
pub struct DeviceInfo {
    pub name: String,
    pub description: String,
}

/// The machine's outputs and inputs, each with the default's name.
pub type Devices = (
    Vec<DeviceInfo>,
    Option<String>,
    Vec<DeviceInfo>,
    Option<String>,
);

/// The machine's outputs and inputs (monitors of outputs left out), and
/// which of each is the default; empty where there's no sound server.
pub fn devices() -> Devices {
    output::devices().unwrap_or_default()
}

/// Why an output didn't play. The editor words these in the user's
/// language; `Display` is the English.
#[derive(Clone, Debug, PartialEq)]
pub enum OutputError {
    /// No sound server to talk to (Linux).
    NoServer(String),
    /// No output device at all.
    NoDevice,
    /// The device wouldn't say what it plays.
    NoFormat(String),
    /// The device wants samples in a format this doesn't write.
    Samples(String),
    /// The sound server refused the stream (Linux).
    ServerRefused(String),
    /// The device refused the stream.
    Refused(String),
    /// The stream broke while playing.
    Failed(String),
}

impl std::fmt::Display for OutputError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OutputError::NoServer(err) => write!(f, "no sound server: {err}"),
            OutputError::NoDevice => f.write_str("no output device"),
            OutputError::NoFormat(err) => write!(f, "the output device has no format: {err}"),
            OutputError::Samples(format) => write!(f, "unsupported sample format {format}"),
            OutputError::ServerRefused(err) => {
                write!(f, "the sound server refused the stream: {err}")
            }
            OutputError::Refused(err) => write!(f, "the output refused the stream: {err}"),
            OutputError::Failed(err) => f.write_str(err),
        }
    }
}

impl std::error::Error for OutputError {}

/// Plays `source` on the chosen output (see [`set_output_device`]) until
/// it ends or `stopped` fires; an error when there is no output to play
/// through. Blocks: call it on a thread of its own.
pub fn run(
    source: impl Source,
    stopped: oneshot::Receiver<()>,
    name: &'static str,
) -> Result<(), OutputError> {
    output::run(source, stopped, name)
}

#[cfg(target_os = "linux")]
mod output {
    use futures::channel::oneshot::Receiver;
    use futures::future::{select, Either};
    use pulseaudio::{protocol, AsPlaybackSource, Client};

    use super::{DeviceInfo, Devices, OutputError, Source};

    fn text(s: &std::ffi::CStr) -> String {
        s.to_string_lossy().into_owned()
    }

    pub(super) fn devices() -> Option<Devices> {
        let client = Client::from_env(c"wavey").ok()?;
        futures::executor::block_on(async move {
            let info = client.server_info().await.ok()?;
            let sinks = client.list_sinks().await.ok()?;
            let sources = client.list_sources().await.ok()?;
            let outputs = sinks
                .iter()
                .map(|sink| DeviceInfo {
                    name: text(&sink.name),
                    description: sink
                        .description
                        .as_deref()
                        .map_or_else(|| text(&sink.name), text),
                })
                .collect();
            let inputs = sources
                .iter()
                .filter(|source| source.monitor_of_sink_index.is_none())
                .map(|source| DeviceInfo {
                    name: text(&source.name),
                    description: source
                        .description
                        .as_deref()
                        .map_or_else(|| text(&source.name), text),
                })
                .collect();
            Some((
                outputs,
                info.default_sink_name.as_deref().map(text),
                inputs,
                info.default_source_name.as_deref().map(text),
            ))
        })
    }

    pub(super) fn run(
        mut source: impl Source,
        stopped: Receiver<()>,
        _name: &'static str,
    ) -> Result<(), OutputError> {
        let client =
            Client::from_env(c"wavey").map_err(|err| OutputError::NoServer(err.to_string()))?;
        let (channels, rate) = (source.channels(), source.rate());
        let params = protocol::PlaybackStreamParams {
            sample_spec: protocol::SampleSpec {
                format: protocol::SampleFormat::Float32Le,
                channels: channels as u8,
                sample_rate: rate,
            },
            channel_map: if channels == 1 {
                protocol::ChannelMap::mono()
            } else {
                protocol::ChannelMap::stereo()
            },
            cvolume: Some(protocol::ChannelVolume::norm(channels as u8)),
            // `PULSE_SINK` pins the sink (a null sink to record from,
            // say), over the chosen output.
            sink_name: Some(
                std::env::var("PULSE_SINK")
                    .ok()
                    .filter(|s| !s.is_empty())
                    .or_else(super::output_device)
                    .and_then(|s| std::ffi::CString::new(s).ok())
                    .unwrap_or_else(|| protocol::DEFAULT_SINK.to_owned()),
            ),
            // A tenth of a second queued, not the server's default two: a
            // pause stops close to what was heard.
            buffer_attr: protocol::stream::BufferAttr {
                target_length: rate * channels as u32 * 4 / 10,
                ..Default::default()
            },
            flags: protocol::stream::StreamFlags {
                adjust_latency: true,
                ..Default::default()
            },
            ..Default::default()
        };
        let frame_bytes = channels as usize * 4;
        let mut samples = Vec::new();
        let source = move |buf: &mut [u8]| {
            let frames = buf.len() / frame_bytes;
            samples.resize(frames * channels as usize, 0f32);
            let n = source.fill(&mut samples) * channels as usize;
            for (slot, sample) in buf.as_chunks_mut::<4>().0.iter_mut().zip(&samples[..n]) {
                *slot = sample.to_le_bytes();
            }
            n * 4
        };
        futures::executor::block_on(async move {
            let stream = client
                .create_playback_stream(params, source.as_playback_source())
                .await
                .map_err(|err| OutputError::ServerRefused(err.to_string()))?;
            match select(Box::pin(stream.play_all()), stopped).await {
                Either::Left((played, _)) => {
                    played.map_err(|err| OutputError::Failed(err.to_string()))?
                }
                // Stopped: drop what the server still has queued at once.
                Either::Right(_) => {
                    let _ = stream.flush().await;
                }
            }
            let _ = stream.delete().await;
            Ok(())
        })
    }
}

#[cfg(not(target_os = "linux"))]
mod output {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use cpal::{FromSample, SizedSample};
    use futures::channel::oneshot::Receiver;

    use super::{DeviceInfo, Devices, OutputError, Source};

    fn list(devices: impl Iterator<Item = cpal::Device>) -> Vec<DeviceInfo> {
        devices
            .filter_map(|d| d.name().ok())
            .map(|name| DeviceInfo {
                description: name.clone(),
                name,
            })
            .collect()
    }

    pub(super) fn devices() -> Option<Devices> {
        let host = cpal::default_host();
        Some((
            list(host.output_devices().ok()?),
            host.default_output_device().and_then(|d| d.name().ok()),
            list(host.input_devices().ok()?),
            host.default_input_device().and_then(|d| d.name().ok()),
        ))
    }

    pub(super) fn run(
        source: impl Source,
        stopped: Receiver<()>,
        name: &'static str,
    ) -> Result<(), OutputError> {
        let host = cpal::default_host();
        let picked = super::output_device().and_then(|want| {
            host.output_devices()
                .ok()?
                .find(|d| d.name().ok().as_deref() == Some(want.as_str()))
        });
        let device = picked
            .or_else(|| host.default_output_device())
            .ok_or(OutputError::NoDevice)?;
        let config = device
            .default_output_config()
            .map_err(|err| OutputError::NoFormat(err.to_string()))?;
        let (done_tx, done_rx) = futures::channel::oneshot::channel();
        let stream = match config.sample_format() {
            cpal::SampleFormat::F32 => build::<f32>(&device, &config.into(), source, done_tx, name),
            cpal::SampleFormat::I16 => build::<i16>(&device, &config.into(), source, done_tx, name),
            cpal::SampleFormat::U16 => build::<u16>(&device, &config.into(), source, done_tx, name),
            other => return Err(OutputError::Samples(format!("{other:?}"))),
        }?;
        stream
            .play()
            .map_err(|err| OutputError::Failed(err.to_string()))?;
        // Either the end or a stop; dropping the stream silences it.
        futures::executor::block_on(futures::future::select(done_rx, stopped));
        Ok(())
    }

    /// An output stream that walks the source at the device's rate
    /// (linear resampling, since the device rate rarely matches) and its
    /// channel count, and says when the source ends.
    fn build<T: SizedSample + FromSample<f32>>(
        device: &cpal::Device,
        config: &cpal::StreamConfig,
        mut source: impl Source,
        done: futures::channel::oneshot::Sender<()>,
        name: &'static str,
    ) -> Result<cpal::Stream, OutputError> {
        let out_channels = config.channels as usize;
        let step = source.rate() as f64 / config.sample_rate.0 as f64;
        let channels = source.channels() as usize;
        let mut done = Some(done);
        // Two source frames, interpolated between; `phase` is how far along.
        let mut pair = vec![0f32; 2 * channels];
        let mut have = source.fill(&mut pair);
        let mut phase = 0f64;
        device
            .build_output_stream(
                config,
                move |out: &mut [T], _| {
                    for frame in out.chunks_mut(out_channels) {
                        if have < 2 {
                            frame.fill(T::from_sample(0.));
                            if let Some(done) = done.take() {
                                let _ = done.send(());
                            }
                            continue;
                        }
                        let t = phase as f32;
                        for (channel, slot) in frame.iter_mut().enumerate() {
                            let c = channel.min(channels - 1);
                            let (a, b) = (pair[c], pair[channels + c]);
                            *slot = T::from_sample(a + (b - a) * t);
                        }
                        phase += step;
                        while phase >= 1. && have == 2 {
                            phase -= 1.;
                            pair.copy_within(channels.., 0);
                            have = 1 + source.fill(&mut pair[channels..]);
                        }
                    }
                },
                move |err| eprintln!("{name}: {err}"),
                None,
            )
            .map_err(|err| OutputError::Refused(err.to_string()))
    }
}
