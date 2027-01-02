//! Microphone capture. A stream exists only while Neo is listening, and audio stays in memory.
use crate::security::permissions::Prompt;
use cpal::{
    traits::{DeviceTrait, HostTrait, StreamTrait},
    Device, FromSample, Sample, SampleFormat, SizedSample, Stream, StreamConfig,
};
use serde::Serialize;
use std::{
    str::FromStr,
    sync::{
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
        Arc, Mutex, PoisonError,
    },
    thread,
    time::{Duration, Instant},
};

/// The sample rate Whisper expects (step 7).
const TARGET_RATE: u32 = 16_000;
const MAX_LENGTH: Duration = Duration::from_secs(30);

/// Decides when someone has finished a sentence, from a loudness reading every 100 ms.
#[derive(Default)]
struct Endpoint {
    readings: u32,
    spoken: u32,
    quiet: u32,
    /// The background noise of the room.
    floor: Option<f32>,
}

impl Endpoint {
    fn finished(&mut self, level: f32) -> bool {
        self.readings += 1;
        let floor = self.floor.map_or(level.min(0.1), |f| f.min(level));
        self.floor = Some(floor);
        if level > (floor * 3.0).max(0.08) {
            self.spoken += 1;
            self.quiet = 0;
        } else {
            self.quiet += 1;
        }
        // A second and a bit of quiet ends a sentence; a single click is not one.
        if self.quiet >= 12 && self.spoken >= 3 {
            return true;
        }
        if self.quiet >= 12 {
            self.spoken = 0;
        }
        // Give up on silence after 8 seconds, and on endless noise after 15.
        (self.spoken == 0 && self.readings >= 80) || self.readings >= 150 && self.spoken > 0
    }
}

#[derive(Serialize)]
pub struct Microphone {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Default, Serialize)]
pub struct Status {
    pub listening: bool,
    pub message: String,
    /// The words from the last recording. Kept in memory only.
    pub transcript: Option<String>,
    /// A risky action waiting for the user's click.
    pub confirm: Option<Prompt>,
}

/// What became of a recording: a line for the user and, if any were found, the words.
pub struct Outcome {
    pub message: String,
    pub transcript: Option<String>,
    pub confirm: Option<Prompt>,
}

impl Outcome {
    pub fn message(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            transcript: None,
            confirm: None,
        }
    }
}

pub enum Event {
    Status(Status),
    /// Loudness from 0 to 1, about ten times a second.
    Level(f32),
}

#[derive(Default)]
struct Inner {
    stop: Option<Sender<()>>,
    status: Status,
}

#[derive(Clone, Default)]
pub struct Recorder(Arc<Mutex<Inner>>);

/// A poisoned lock must never leave the microphone impossible to stop.
fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn microphones() -> Result<Vec<Microphone>, String> {
    let devices = cpal::default_host()
        .input_devices()
        .map_err(|e| readable("list", e))?;
    Ok(devices
        .filter_map(|d| {
            let id = d.id().ok()?.to_string();
            let name = d.description().ok()?.name().to_string();
            // "Monitor" sources record what the speakers play, not a microphone.
            (!id.ends_with(".monitor")).then_some(Microphone { id, name })
        })
        .collect())
}

impl Recorder {
    pub fn status(&self) -> Status {
        lock(&self.0).status.clone()
    }

    pub fn is_listening(&self) -> bool {
        lock(&self.0).stop.is_some()
    }

    /// Starts recording on its own thread. `finish` turns the audio into the final message.
    /// Problems are reported through `notify`.
    pub fn start(
        &self,
        device_id: Option<String>,
        finish: impl FnOnce(Vec<f32>) -> Outcome + Send + 'static,
        notify: impl Fn(Event) + Send + 'static,
    ) {
        self.begin(device_id, false, finish, notify);
    }

    /// Like `start`, but ends by itself once the speaker falls quiet.
    pub fn start_until_quiet(
        &self,
        device_id: Option<String>,
        finish: impl FnOnce(Vec<f32>) -> Outcome + Send + 'static,
        notify: impl Fn(Event) + Send + 'static,
    ) {
        self.begin(device_id, true, finish, notify);
    }

    fn begin(
        &self,
        device_id: Option<String>,
        until_quiet: bool,
        finish: impl FnOnce(Vec<f32>) -> Outcome + Send + 'static,
        notify: impl Fn(Event) + Send + 'static,
    ) {
        let (tx, rx) = mpsc::channel();
        {
            let mut inner = lock(&self.0);
            if inner.stop.is_some() {
                return;
            }
            inner.stop = Some(tx);
        }
        let shared = self.0.clone();
        thread::spawn(move || {
            let set_status = |status: Status| {
                lock(&shared).status = status.clone();
                notify(Event::Status(status));
            };
            let result = record(device_id.as_deref(), until_quiet, &rx, &notify, set_status);
            let outcome = match result {
                Ok(samples) if is_silent(&samples) => {
                    Outcome::message("No sound was heard. Check that the microphone is not muted.")
                }
                Ok(samples) => {
                    // The slot stays taken, so a new recording cannot start meanwhile.
                    set_status(Status {
                        message: "Turning speech into text…".into(),
                        ..Status::default()
                    });
                    finish(samples)
                }
                Err(message) => Outcome::message(message),
            };
            let status = Status {
                listening: false,
                message: outcome.message,
                transcript: outcome.transcript,
                confirm: outcome.confirm,
            };
            {
                let mut inner = lock(&shared);
                inner.stop = None;
                inner.status = status.clone();
            }
            notify(Event::Status(status));
        });
    }

    /// Closes the question `id` with `message`. Returns the new status if it was showing.
    pub fn answered(&self, id: u64, message: &str) -> Option<Status> {
        let mut inner = lock(&self.0);
        if inner.status.confirm.as_ref().map(|p| p.id) != Some(id) {
            return None;
        }
        inner.status.confirm = None;
        inner.status.message = message.into();
        Some(inner.status.clone())
    }

    /// Records the result of a command that was not spoken.
    pub fn publish(&self, outcome: Outcome) -> Status {
        let mut inner = lock(&self.0);
        // A recording that began meanwhile keeps its own status.
        if inner.stop.is_none() {
            inner.status = Status {
                listening: false,
                message: outcome.message,
                transcript: outcome.transcript,
                confirm: outcome.confirm,
            };
        }
        inner.status.clone()
    }

    /// Forgets the last message and transcript.
    pub fn forget(&self) {
        lock(&self.0).status = Status::default();
    }

    pub fn stop(&self) {
        if let Some(stop) = &lock(&self.0).stop {
            // An error means the thread is already finishing.
            let _ = stop.send(());
        }
    }
}

fn readable(action: &str, error: cpal::Error) -> String {
    eprintln!("microphone {action}: {error}");
    "Could not use the microphone. Check that it is connected and allowed.".into()
}

fn pick_device(id: Option<&str>) -> Result<Device, String> {
    let host = cpal::default_host();
    match id {
        // A chosen microphone is never silently replaced by another one.
        Some(id) => cpal::DeviceId::from_str(id)
            .ok()
            .and_then(|id| host.device_by_id(&id))
            .ok_or_else(|| "The chosen microphone is not connected.".to_string()),
        None => host
            .default_input_device()
            .ok_or_else(|| "No microphone was found.".to_string()),
    }
}

fn open<T>(
    device: &Device,
    config: StreamConfig,
    buffer: Arc<Mutex<Vec<f32>>>,
    failed: Arc<Mutex<bool>>,
) -> Result<Stream, cpal::Error>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let channels = usize::from(config.channels);
    let limit = config.sample_rate as usize * MAX_LENGTH.as_secs() as usize;
    device.build_input_stream(
        config,
        move |data: &[T], _: &_| {
            let mut samples = lock(&buffer);
            let room = limit.saturating_sub(samples.len());
            samples.extend(data.chunks_exact(channels).take(room).map(|frame| {
                frame.iter().map(|s| f32::from_sample(*s)).sum::<f32>() / channels as f32
            }));
        },
        move |error| {
            eprintln!("microphone stream: {error}");
            use cpal::ErrorKind::{DeviceChanged, RealtimeDenied, Xrun};
            if !matches!(error.kind(), DeviceChanged | RealtimeDenied | Xrun) {
                *lock(&failed) = true;
            }
        },
        None,
    )
}

/// Records until stopped or the time limit, then returns 16 kHz mono audio.
fn record(
    device_id: Option<&str>,
    until_quiet: bool,
    stop: &Receiver<()>,
    notify: &impl Fn(Event),
    set_status: impl Fn(Status),
) -> Result<Vec<f32>, String> {
    let device = pick_device(device_id)?;
    let supported = device
        .default_input_config()
        .map_err(|e| readable("config", e))?;
    let format = supported.sample_format();
    let mut config = supported.config();
    // Ask for 20 ms chunks. The server's default can hold back seconds of audio, which
    // would freeze the level meter and cut off the end of a recording.
    config.buffer_size = cpal::BufferSize::Fixed(config.sample_rate / 50);
    let buffer = Arc::new(Mutex::new(Vec::new()));
    let failed = Arc::new(Mutex::new(false));
    let (b, f) = (buffer.clone(), failed.clone());
    let stream = match format {
        SampleFormat::F32 => open::<f32>(&device, config, b, f),
        SampleFormat::I16 => open::<i16>(&device, config, b, f),
        SampleFormat::U16 => open::<u16>(&device, config, b, f),
        SampleFormat::I32 => open::<i32>(&device, config, b, f),
        SampleFormat::U8 => open::<u8>(&device, config, b, f),
        _ => return Err("This microphone uses an unsupported audio format.".into()),
    }
    .map_err(|e| readable("open", e))?;
    stream.play().map_err(|e| readable("start", e))?;
    set_status(Status {
        listening: true,
        message: "Listening".into(),
        transcript: None,
        confirm: None,
    });

    let started = Instant::now();
    let mut heard = 0;
    let mut endpoint = Endpoint::default();
    while started.elapsed() < MAX_LENGTH {
        match stop.recv_timeout(Duration::from_millis(100)) {
            Err(RecvTimeoutError::Timeout) => {}
            Ok(()) | Err(RecvTimeoutError::Disconnected) => break,
        }
        if *lock(&failed) {
            return Err("The microphone stopped working. Was it unplugged?".into());
        }
        let level = {
            let samples = lock(&buffer);
            let level = loudness(&samples[heard..]);
            heard = samples.len();
            level
        };
        notify(Event::Level(level));
        if until_quiet && endpoint.finished(level) {
            break;
        }
    }
    drop(stream); // Releases the microphone.
    let samples = std::mem::take(&mut *lock(&buffer));
    Ok(resample(&samples, config.sample_rate, TARGET_RATE))
}

/// Root-mean-square loudness, scaled so that normal speech fills the meter.
fn loudness(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let mean = samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32;
    (mean.sqrt() * 8.0).min(1.0)
}

/// Downsampling averages each window (a simple low-pass); upsampling interpolates.
fn resample(input: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to || input.is_empty() {
        return input.to_vec();
    }
    let step = f64::from(from) / f64::from(to);
    let length = (input.len() as f64 / step) as usize;
    (0..length)
        .map(|i| {
            let position = i as f64 * step;
            let start = position as usize;
            if step > 1.0 {
                let end = (((i + 1) as f64 * step) as usize).clamp(start + 1, input.len());
                input[start..end].iter().sum::<f32>() / (end - start) as f32
            } else {
                let next = input[(start + 1).min(input.len() - 1)];
                input[start] + (next - input[start]) * (position - start as f64) as f32
            }
        })
        .collect()
}

fn is_silent(samples: &[f32]) -> bool {
    samples.iter().all(|s| s.abs() < 0.01)
}

pub fn summary(samples: &[f32]) -> String {
    let seconds = samples.len() as f32 / TARGET_RATE as f32;
    format!("Recorded {seconds:.1} seconds.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resamples_to_the_right_length_and_value() {
        for from in [8_000, 16_000, 44_100, 48_000] {
            let out = resample(&vec![0.5; from as usize], from, TARGET_RATE);
            assert_eq!(out.len(), TARGET_RATE as usize, "from {from}");
            assert!(out.iter().all(|s| (s - 0.5).abs() < 1e-6));
        }
        assert!(resample(&[], 48_000, TARGET_RATE).is_empty());
    }

    #[test]
    fn notices_the_end_of_a_sentence() {
        let ends_at = |levels: &[(f32, u32)]| {
            let mut endpoint = Endpoint::default();
            levels
                .iter()
                .flat_map(|&(level, n)| std::iter::repeat_n(level, n as usize))
                .position(|level| endpoint.finished(level))
        };
        // Quiet, a sentence, then quiet again.
        assert_eq!(ends_at(&[(0.01, 10), (0.6, 15), (0.01, 30)]), Some(36));
        // Nothing said: give up after 8 seconds. A click does not count.
        assert_eq!(ends_at(&[(0.01, 100)]), Some(79));
        assert_eq!(ends_at(&[(0.01, 5), (0.9, 1), (0.01, 100)]), Some(79));
        // Speech that never pauses is cut off.
        assert_eq!(ends_at(&[(0.01, 5), (0.6, 300)]), Some(149));
    }

    #[test]
    fn measures_loudness_and_silence() {
        assert_eq!(loudness(&[]), 0.0);
        assert_eq!(loudness(&[1.0; 10]), 1.0);
        assert!(is_silent(&[0.0; 16_000]) && !is_silent(&[0.2; 100]));
        assert_eq!(summary(&[0.2; 32_000]), "Recorded 2.0 seconds.");
    }

    // Needs a real or virtual microphone.
    #[test]
    #[ignore]
    fn records_from_the_default_microphone() {
        assert!(!microphones().unwrap().is_empty());
        let recorder = Recorder::default();
        let (tx, rx) = mpsc::channel();
        recorder.start(
            None,
            |samples| Outcome::message(summary(&samples)),
            move |event| {
                if let Event::Status(status) = event {
                    tx.send(status).unwrap();
                }
            },
        );
        let wait = Duration::from_secs(5);
        assert!(rx.recv_timeout(wait).unwrap().listening);
        thread::sleep(Duration::from_secs(1));
        recorder.stop();
        rx.recv_timeout(wait).unwrap(); // "Turning speech into text"
        let done = rx.recv_timeout(wait).unwrap();
        println!("{}", done.message);
        assert!(!done.listening && !recorder.is_listening());
        let seconds: f32 = done
            .message
            .trim_start_matches("Recorded ")
            .trim_end_matches(" seconds.")
            .parse()
            .expect(&done.message);
        assert!((0.8..1.3).contains(&seconds), "{}", done.message);
    }
}
