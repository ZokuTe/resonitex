//! Microphone recording for voice messages.
//!
//! cpal's stream is not `Send`, so the device and stream live on a dedicated
//! thread. The UI only keeps a stop channel and a join handle; stopping returns
//! a mono 16-bit WAV clip.

use std::fmt;
use std::io::Cursor;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use cpal::SampleFormat;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

pub const MAX_VOICE_WAV_BYTES: usize = 10 * 1024 * 1024;
const WAV_HEADER_BYTES: usize = 44;
const MAX_VOICE_SAMPLES: usize = (MAX_VOICE_WAV_BYTES - WAV_HEADER_BYTES) / 2;
const STOP_POLL: Duration = Duration::from_millis(100);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VoiceError {
    Mic(String),
    TooLong,
}

impl fmt::Display for VoiceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Mic(message) => f.write_str(message),
            Self::TooLong => f.write_str("The voice clip is too long."),
        }
    }
}

impl std::error::Error for VoiceError {}

enum StopSignal {
    User,
    Stream(String),
}

pub struct VoiceRecorder {
    stop: Sender<StopSignal>,
    handle: thread::JoinHandle<Result<Vec<u8>, VoiceError>>,
    started: Instant,
}

impl VoiceRecorder {
    pub fn start() -> Result<Self, String> {
        let (ready_tx, ready_rx) = mpsc::channel::<Result<u32, String>>();
        let (stop_tx, stop_rx) = mpsc::channel::<StopSignal>();
        let record_stop = stop_tx.clone();
        let handle = thread::Builder::new()
            .name("resonitex-voice".into())
            .spawn(move || record(ready_tx, stop_rx, record_stop))
            .map_err(|error| format!("Could not start the microphone thread: {error}"))?;
        match ready_rx.recv() {
            Ok(Ok(_)) => Ok(Self {
                stop: stop_tx,
                handle,
                started: Instant::now(),
            }),
            Ok(Err(error)) => {
                let _ = handle.join();
                Err(error)
            }
            Err(_) => {
                let message = match handle.join() {
                    Ok(Err(VoiceError::Mic(message))) => Some(message),
                    _ => None,
                };
                Err(message.unwrap_or_else(|| "The microphone did not start.".into()))
            }
        }
    }

    pub fn elapsed(&self) -> std::time::Duration {
        self.started.elapsed()
    }

    pub fn is_finished(&self) -> bool {
        self.handle.is_finished()
    }

    pub fn stop(self) -> Result<(Vec<u8>, u64), VoiceError> {
        let _ = self.stop.send(StopSignal::User);
        let started = self.started;
        let bytes = self
            .handle
            .join()
            .map_err(|_| VoiceError::Mic("Microphone thread panicked.".to_string()))??;
        Ok((bytes, started.elapsed().as_millis() as u64))
    }

    /// Stop the microphone and discard the clip.
    pub fn cancel(self) {
        let _ = self.stop.send(StopSignal::User);
        let _ = self.handle.join();
    }
}

struct Capture {
    samples: Mutex<Vec<f32>>,
    overflow: AtomicBool,
    max_samples: usize,
}

impl Capture {
    fn new(max_samples: usize) -> Self {
        Self {
            samples: Mutex::new(Vec::new()),
            overflow: AtomicBool::new(false),
            max_samples,
        }
    }

    fn push_f32(&self, data: &[f32], channels: usize) {
        self.push(data, channels, |sample| sample);
    }

    fn push_i16(&self, data: &[i16], channels: usize) {
        self.push(data, channels, |sample| sample as f32 / i16::MAX as f32);
    }

    fn push_u16(&self, data: &[u16], channels: usize) {
        self.push(data, channels, |sample| (sample as f32 - 32768.0) / 32768.0);
    }

    fn push<T: Copy>(&self, data: &[T], channels: usize, convert: impl Fn(T) -> f32) {
        if channels == 0 {
            return;
        }
        let Ok(mut sink) = self.samples.lock() else {
            return;
        };
        let frames = data.len().div_ceil(channels);
        let room = self.max_samples.saturating_sub(sink.len());
        if frames > room {
            self.overflow.store(true, Ordering::Relaxed);
        }
        for frame in data.chunks(channels).take(room) {
            let sum: f32 = frame.iter().copied().map(&convert).sum();
            sink.push(sum / frame.len() as f32);
        }
    }
}

fn stream_error_callback(stop_tx: Sender<StopSignal>) -> impl FnMut(cpal::Error) + Send + 'static {
    move |error| {
        tracing::warn!(%error, "microphone stream error");
        let _ = stop_tx.send(StopSignal::Stream(format!(
            "Microphone stream error: {error}"
        )));
    }
}

fn record(
    ready: Sender<Result<u32, String>>,
    stop: Receiver<StopSignal>,
    stop_tx: Sender<StopSignal>,
) -> Result<Vec<u8>, VoiceError> {
    let host = cpal::default_host();
    let device = host
        .default_input_device()
        .ok_or_else(|| VoiceError::Mic("No microphone was found.".to_string()))?;
    let config = device.default_input_config().map_err(|error| {
        VoiceError::Mic(format!("Could not read the microphone format: {error}"))
    })?;
    let sample_rate = config.sample_rate();
    let channels = config.channels() as usize;
    let sample_format = config.sample_format();
    let stream_config: cpal::StreamConfig = config.clone().into();
    let capture = Arc::new(Capture::new(MAX_VOICE_SAMPLES));
    let stream = match sample_format {
        SampleFormat::F32 => {
            let sink = capture.clone();
            device.build_input_stream(
                stream_config.clone(),
                move |data: &[f32], _| sink.push_f32(data, channels),
                stream_error_callback(stop_tx.clone()),
                None,
            )
        }
        SampleFormat::I16 => {
            let sink = capture.clone();
            device.build_input_stream(
                stream_config.clone(),
                move |data: &[i16], _| sink.push_i16(data, channels),
                stream_error_callback(stop_tx.clone()),
                None,
            )
        }
        SampleFormat::U16 => {
            let sink = capture.clone();
            device.build_input_stream(
                stream_config.clone(),
                move |data: &[u16], _| sink.push_u16(data, channels),
                stream_error_callback(stop_tx.clone()),
                None,
            )
        }
        other => {
            let _ = ready.send(Err(format!(
                "Unsupported microphone sample format: {other:?}"
            )));
            return Err(VoiceError::Mic(
                "Unsupported microphone sample format.".into(),
            ));
        }
    }
    .map_err(|error| VoiceError::Mic(format!("Could not open the microphone: {error}")))?;
    stream
        .play()
        .map_err(|error| VoiceError::Mic(format!("Could not start the microphone: {error}")))?;
    let _ = ready.send(Ok(sample_rate));
    let mut stream_error = None;
    loop {
        match stop.recv_timeout(STOP_POLL) {
            Ok(StopSignal::User) => break,
            Ok(StopSignal::Stream(message)) => {
                stream_error = Some(message);
                break;
            }
            Err(RecvTimeoutError::Timeout) => {
                if capture.overflow.load(Ordering::Relaxed) {
                    break;
                }
            }
            Err(RecvTimeoutError::Disconnected) => {
                stream_error = Some("Microphone stop channel was disconnected.".into());
                break;
            }
        }
    }
    drop(stream);
    if let Some(message) = stream_error {
        if capture.overflow.load(Ordering::Relaxed) {
            return Err(VoiceError::TooLong);
        }
        return Err(VoiceError::Mic(message));
    }
    if capture.overflow.load(Ordering::Relaxed) {
        return Err(VoiceError::TooLong);
    }
    let samples = {
        let Ok(mut sink) = capture.samples.lock() else {
            return Err(VoiceError::Mic("Microphone buffer was poisoned.".into()));
        };
        std::mem::take(&mut *sink)
    };
    encode_wav(&samples, sample_rate)
}

fn encode_wav(samples: &[f32], sample_rate: u32) -> Result<Vec<u8>, VoiceError> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut cursor = Cursor::new(Vec::with_capacity(WAV_HEADER_BYTES + samples.len() * 2));
    {
        let mut writer = hound::WavWriter::new(&mut cursor, spec).map_err(|error| {
            VoiceError::Mic(format!("Could not create the voice clip: {error}"))
        })?;
        let count = u32::try_from(samples.len()).map_err(|_| VoiceError::TooLong)?;
        let mut sample_writer = writer.get_i16_writer(count);
        for sample in samples {
            let value = (sample.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
            sample_writer.write_sample(value);
        }
        sample_writer.flush().map_err(|error| {
            VoiceError::Mic(format!("Could not encode the voice clip: {error}"))
        })?;
        writer.finalize().map_err(|error| {
            VoiceError::Mic(format!("Could not finish the voice clip: {error}"))
        })?;
    }
    Ok(cursor.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_wav_round_trips_and_clips_samples() {
        let samples = [0.0, 1.0, -1.0, 0.5, -0.5, 2.0, -2.0];
        let wav = encode_wav(&samples, 48_000).expect("encode wav");
        assert_eq!(wav.len(), WAV_HEADER_BYTES + samples.len() * 2);
        let mut reader = hound::WavReader::new(Cursor::new(wav)).expect("open wav");
        let spec = reader.spec();
        assert_eq!(spec.channels, 1);
        assert_eq!(spec.sample_rate, 48_000);
        assert_eq!(spec.bits_per_sample, 16);
        let decoded: Vec<i16> = reader
            .samples::<i16>()
            .map(|sample| sample.expect("decode sample"))
            .collect();
        assert_eq!(
            decoded,
            vec![0, 32767, -32767, 16383, -16383, 32767, -32767]
        );
    }

    #[test]
    fn capture_downmixes_and_caps_samples() {
        let capture = Capture::new(2);
        capture.push_f32(&[1.0, 0.0, 0.5, 0.5, 0.25, 0.75], 2);
        assert!(capture.overflow.load(Ordering::Relaxed));
        let samples = capture.samples.lock().expect("samples").clone();
        assert_eq!(samples, vec![0.5, 0.5]);

        let capture = Capture::new(4);
        capture.push_f32(&[1.0, 0.0], 2);
        assert!(!capture.overflow.load(Ordering::Relaxed));
        let samples = capture.samples.lock().expect("samples").clone();
        assert_eq!(samples, vec![0.5]);
    }
}
