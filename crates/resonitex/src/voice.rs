//! Microphone recording for voice messages.
//!
//! cpal's stream is not `Send`, so the device and stream live on a dedicated
//! thread. The UI only keeps a stop channel and a join handle; stopping returns
//! a mono 16-bit WAV clip.

use std::io::Cursor;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;

use cpal::SampleFormat;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

pub struct VoiceRecorder {
    stop: Sender<()>,
    handle: thread::JoinHandle<Result<Vec<u8>, String>>,
    started: Instant,
}

impl VoiceRecorder {
    pub fn start() -> Result<Self, String> {
        let (ready_tx, ready_rx) = mpsc::channel::<Result<u32, String>>();
        let (stop_tx, stop_rx) = mpsc::channel::<()>();
        let handle = thread::Builder::new()
            .name("resonitex-voice".into())
            .spawn(move || record(ready_tx, stop_rx))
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
                let _ = handle.join();
                Err("The microphone did not start.".into())
            }
        }
    }

    pub fn elapsed(&self) -> std::time::Duration {
        self.started.elapsed()
    }

    pub fn stop(self) -> Result<(Vec<u8>, u64), String> {
        let _ = self.stop.send(());
        let started = self.started;
        let bytes = self
            .handle
            .join()
            .map_err(|_| "Microphone thread panicked.".to_string())??;
        Ok((bytes, started.elapsed().as_millis() as u64))
    }

    /// Stop the microphone and discard the clip.
    pub fn cancel(self) {
        let _ = self.stop.send(());
        let _ = self.handle.join();
    }
}

fn record(ready: Sender<Result<u32, String>>, stop: Receiver<()>) -> Result<Vec<u8>, String> {
    let host = cpal::default_host();
    let device = host
        .default_input_device()
        .ok_or_else(|| "No microphone was found.".to_string())?;
    let config = device
        .default_input_config()
        .map_err(|error| format!("Could not read the microphone format: {error}"))?;
    let sample_rate = config.sample_rate();
    let channels = config.channels() as usize;
    let sample_format = config.sample_format();
    let stream_config: cpal::StreamConfig = config.clone().into();
    let samples = Arc::new(Mutex::new(Vec::<f32>::new()));
    let sink = samples.clone();
    let error_callback = |error| tracing::warn!(%error, "microphone stream error");
    let stream = match sample_format {
        SampleFormat::F32 => device.build_input_stream(
            stream_config.clone(),
            move |data: &[f32], _| push_f32(&sink, data, channels),
            error_callback,
            None,
        ),
        SampleFormat::I16 => device.build_input_stream(
            stream_config.clone(),
            move |data: &[i16], _| push_i16(&sink, data, channels),
            error_callback,
            None,
        ),
        SampleFormat::U16 => device.build_input_stream(
            stream_config.clone(),
            move |data: &[u16], _| push_u16(&sink, data, channels),
            error_callback,
            None,
        ),
        other => {
            let _ = ready.send(Err(format!(
                "Unsupported microphone sample format: {other:?}"
            )));
            return Err("Unsupported microphone sample format.".into());
        }
    }
    .map_err(|error| format!("Could not open the microphone: {error}"))?;
    stream
        .play()
        .map_err(|error| format!("Could not start the microphone: {error}"))?;
    let _ = ready.send(Ok(sample_rate));
    let _ = stop.recv();
    drop(stream);
    let samples = samples
        .lock()
        .map_err(|_| "Microphone buffer was poisoned.".to_string())?
        .clone();
    encode_wav(&samples, sample_rate)
}

fn push_f32(sink: &Arc<Mutex<Vec<f32>>>, data: &[f32], channels: usize) {
    let Ok(mut sink) = sink.lock() else { return };
    push_frames(&mut sink, data, channels, |sample| sample);
}

fn push_i16(sink: &Arc<Mutex<Vec<f32>>>, data: &[i16], channels: usize) {
    let Ok(mut sink) = sink.lock() else { return };
    push_frames(&mut sink, data, channels, |sample| {
        sample as f32 / i16::MAX as f32
    });
}

fn push_u16(sink: &Arc<Mutex<Vec<f32>>>, data: &[u16], channels: usize) {
    let Ok(mut sink) = sink.lock() else { return };
    push_frames(&mut sink, data, channels, |sample| {
        (sample as f32 - 32768.0) / 32768.0
    });
}

fn push_frames<T: Copy>(
    sink: &mut Vec<f32>,
    data: &[T],
    channels: usize,
    convert: impl Fn(T) -> f32,
) {
    if channels == 0 {
        return;
    }
    for frame in data.chunks(channels) {
        let sum: f32 = frame.iter().copied().map(&convert).sum();
        sink.push(sum / frame.len() as f32);
    }
}

fn encode_wav(samples: &[f32], sample_rate: u32) -> Result<Vec<u8>, String> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut writer = hound::WavWriter::new(&mut cursor, spec)
            .map_err(|error| format!("Could not create the voice clip: {error}"))?;
        for sample in samples {
            let value = (sample.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
            writer
                .write_sample(value)
                .map_err(|error| format!("Could not encode the voice clip: {error}"))?;
        }
        writer
            .finalize()
            .map_err(|error| format!("Could not finish the voice clip: {error}"))?;
    }
    Ok(cursor.into_inner())
}
