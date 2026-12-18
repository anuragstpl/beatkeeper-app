//! Audio in and out, on the platform's native audio API through cpal
//! (AAudio on Android, Core Audio on iOS).
//!
//! cpal streams must stay on the thread that made them, so one control thread owns
//! them and the Tauri commands talk to it over a channel. The output callback runs
//! the metronome engine; the input callback copies microphone samples into a
//! lock-free ring buffer that a worker thread analyses for pitch.

use beatkeeper_core::{note_reading, Metronome, MetronomeSettings, PitchDetector, Tick};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream, StreamConfig};
use crossbeam_channel::{bounded, unbounded, Receiver, Sender};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Runtime};

type Reply = Sender<Result<(), String>>;

enum Command {
    MetronomeStart(MetronomeSettings, Reply),
    MetronomeUpdate(MetronomeSettings),
    MetronomeStop,
    TunerStart(f32, Reply),
    TunerReference(f32),
    TunerStop,
}

/// Handle kept in Tauri's state; cheap to call from any thread.
pub struct Audio {
    tx: Sender<Command>,
}

impl Audio {
    pub fn spawn<R: Runtime>(app: AppHandle<R>) -> Self {
        let (tx, rx) = unbounded();
        thread::Builder::new()
            .name("audio-control".into())
            .spawn(move || control_loop(app, rx))
            .expect("audio control thread");
        Self { tx }
    }

    fn ask(&self, make: impl FnOnce(Reply) -> Command) -> Result<(), String> {
        let (reply_tx, reply_rx) = bounded(1);
        self.tx.send(make(reply_tx)).map_err(|e| e.to_string())?;
        reply_rx
            .recv_timeout(Duration::from_secs(5))
            .map_err(|_| "The audio system did not answer".to_string())?
    }

    pub fn metronome_start(&self, s: MetronomeSettings) -> Result<(), String> {
        self.ask(|r| Command::MetronomeStart(s, r))
    }
    pub fn metronome_update(&self, s: MetronomeSettings) {
        let _ = self.tx.send(Command::MetronomeUpdate(s));
    }
    pub fn metronome_stop(&self) {
        let _ = self.tx.send(Command::MetronomeStop);
    }
    pub fn tuner_start(&self, a4: f32) -> Result<(), String> {
        self.ask(|r| Command::TunerStart(a4, r))
    }
    pub fn tuner_reference(&self, a4: f32) {
        let _ = self.tx.send(Command::TunerReference(a4));
    }
    pub fn tuner_stop(&self) {
        let _ = self.tx.send(Command::TunerStop);
    }
}

fn control_loop<R: Runtime>(app: AppHandle<R>, rx: Receiver<Command>) {
    let mut output: Option<Output> = None;
    let mut input: Option<Input> = None;
    for cmd in rx {
        match cmd {
            Command::MetronomeStart(s, reply) => {
                if let Some(o) = &output {
                    o.send(EngineMsg::Settings(s));
                    o.send(EngineMsg::Restart);
                    let _ = reply.send(Ok(()));
                } else {
                    match Output::start(app.clone(), s) {
                        Ok(o) => {
                            output = Some(o);
                            let _ = reply.send(Ok(()));
                        }
                        Err(e) => {
                            let _ = reply.send(Err(e));
                        }
                    }
                }
            }
            Command::MetronomeUpdate(s) => {
                if let Some(o) = &output {
                    o.send(EngineMsg::Settings(s));
                }
            }
            Command::MetronomeStop => output = None,
            Command::TunerStart(a4, reply) => {
                if let Some(i) = &input {
                    i.set_reference(a4);
                    let _ = reply.send(Ok(()));
                } else {
                    match Input::start(app.clone(), a4) {
                        Ok(i) => {
                            input = Some(i);
                            let _ = reply.send(Ok(()));
                        }
                        Err(e) => {
                            let _ = reply.send(Err(e));
                        }
                    }
                }
            }
            Command::TunerReference(a4) => {
                if let Some(i) = &input {
                    i.set_reference(a4);
                }
            }
            Command::TunerStop => input = None,
        }
    }
}

// ---------------------------------------------------------------- output ----

enum EngineMsg {
    Settings(MetronomeSettings),
    Restart,
}

struct Output {
    _stream: Stream,
    ctrl: Sender<EngineMsg>,
}

impl Output {
    fn send(&self, m: EngineMsg) {
        let _ = self.ctrl.try_send(m);
    }

    fn start<R: Runtime>(app: AppHandle<R>, settings: MetronomeSettings) -> Result<Self, String> {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or("No speaker or headphones found")?;
        let supported = device
            .default_output_config()
            .map_err(|e| format!("Speaker unavailable: {e}"))?;
        let format = supported.sample_format();
        let config: StreamConfig = supported.config();
        let sample_rate = config.sample_rate as f64;
        let channels = config.channels as usize;

        let mut engine = Metronome::new(sample_rate as f32, settings);
        let (ctrl_tx, ctrl_rx) = bounded::<EngineMsg>(32);
        let (tick_tx, tick_rx) = bounded::<(Tick, Instant)>(128);

        // Fills `buf` (f32, interleaved) and queues each tick with the moment it will be heard.
        let mut fill = move |buf: &mut [f32], ahead: Duration| {
            while let Ok(m) = ctrl_rx.try_recv() {
                match m {
                    EngineMsg::Settings(s) => engine.set_settings(s),
                    EngineMsg::Restart => engine.restart(),
                }
            }
            let now = Instant::now();
            engine.render(buf, channels, |t| {
                let due = now + ahead + Duration::from_secs_f64(t.frame as f64 / sample_rate);
                let _ = tick_tx.try_send((t, due));
            });
        };

        let err_app = app.clone();
        let on_error = move |e: cpal::Error| {
            let _ = err_app.emit("audio-error", e.to_string());
        };

        let stream = match format {
            SampleFormat::F32 => device.build_output_stream::<f32, _, _>(
                config,
                move |data, info| {
                    let ts = info.timestamp();
                    fill(data, ts.playback.duration_since(ts.callback));
                },
                on_error,
                None,
            ),
            SampleFormat::I16 => {
                let mut scratch: Vec<f32> = Vec::with_capacity(16_384);
                device.build_output_stream::<i16, _, _>(
                    config,
                    move |data, info| {
                        scratch.resize(data.len(), 0.0);
                        let ts = info.timestamp();
                        fill(&mut scratch, ts.playback.duration_since(ts.callback));
                        for (o, s) in data.iter_mut().zip(scratch.iter()) {
                            *o = (s * i16::MAX as f32) as i16;
                        }
                    },
                    on_error,
                    None,
                )
            }
            other => return Err(format!("Unsupported speaker format {other:?}")),
        }
        .map_err(|e| format!("Could not open the speaker: {e}"))?;
        stream.play().map_err(|e| format!("Could not start sound: {e}"))?;

        // Deliver ticks to the screen at the moment they are heard, not when computed.
        thread::Builder::new()
            .name("metronome-ticks".into())
            .spawn(move || {
                for (tick, due) in tick_rx {
                    let now = Instant::now();
                    if due > now {
                        thread::sleep(due - now);
                    }
                    let _ = app.emit("metronome-tick", tick);
                }
            })
            .map_err(|e| e.to_string())?;

        Ok(Self { _stream: stream, ctrl: ctrl_tx })
    }
}

// ----------------------------------------------------------------- input ----

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct PitchEvent {
    /// false while nothing clear is playing
    active: bool,
    name: &'static str,
    octave: i32,
    midi: i32,
    cents: f32,
    frequency: f32,
    target: f32,
    clarity: f32,
    level: f32,
}

struct Input {
    _stream: Stream,
    reference: Arc<AtomicU32>,
    stop: Arc<AtomicBool>,
}

impl Input {
    fn set_reference(&self, a4: f32) {
        self.reference.store(a4.clamp(400.0, 480.0).to_bits(), Ordering::Relaxed);
    }

    fn start<R: Runtime>(app: AppHandle<R>, a4: f32) -> Result<Self, String> {
        let host = cpal::default_host();
        let device = host.default_input_device().ok_or("No microphone found")?;
        let supported = device
            .default_input_config()
            .map_err(|e| format!("Microphone unavailable: {e}"))?;
        let format = supported.sample_format();
        let config: StreamConfig = supported.config();
        let sample_rate = config.sample_rate as f32;
        let channels = (config.channels as usize).max(1);

        let (mut producer, mut consumer) = rtrb::RingBuffer::<f32>::new(sample_rate as usize * 2);
        let err_app = app.clone();
        let on_error = move |e: cpal::Error| {
            let _ = err_app.emit("audio-error", e.to_string());
        };
        let stream = match format {
            SampleFormat::F32 => device.build_input_stream::<f32, _, _>(
                config,
                move |data, _| {
                    for frame in data.chunks(channels) {
                        let _ = producer.push(frame.iter().sum::<f32>() / channels as f32);
                    }
                },
                on_error,
                None,
            ),
            SampleFormat::I16 => device.build_input_stream::<i16, _, _>(
                config,
                move |data, _| {
                    for frame in data.chunks(channels) {
                        let sum: f32 = frame.iter().map(|&s| s as f32 / i16::MAX as f32).sum();
                        let _ = producer.push(sum / channels as f32);
                    }
                },
                on_error,
                None,
            ),
            other => return Err(format!("Unsupported microphone format {other:?}")),
        }
        .map_err(|e| format!("Could not open the microphone: {e}"))?;
        stream.play().map_err(|e| format!("Could not start the microphone: {e}"))?;

        let reference = Arc::new(AtomicU32::new(a4.clamp(400.0, 480.0).to_bits()));
        let stop = Arc::new(AtomicBool::new(false));
        let (reference2, stop2) = (reference.clone(), stop.clone());

        thread::Builder::new()
            .name("tuner".into())
            .spawn(move || {
                // ~64 ms windows (lowest note ~31 Hz at 48 kHz), analysed about 20 times a second.
                let window = if sample_rate > 50_000.0 { 6144 } else { 3072 };
                let hop = (sample_rate / 20.0) as usize;
                let mut detector = PitchDetector::new(sample_rate, window);
                let mut buf: Vec<f32> = Vec::with_capacity(window * 2);
                let mut fresh = 0usize;
                let mut recent: Vec<f32> = Vec::with_capacity(5);
                let mut last_quiet_emit = Instant::now() - Duration::from_secs(1);
                while !stop2.load(Ordering::Relaxed) {
                    while let Ok(s) = consumer.pop() {
                        buf.push(s);
                        fresh += 1;
                    }
                    if buf.len() > window {
                        buf.drain(..buf.len() - window);
                    }
                    if buf.len() < window || fresh < hop {
                        thread::sleep(Duration::from_millis(8));
                        continue;
                    }
                    fresh = 0;
                    let a4 = f32::from_bits(reference2.load(Ordering::Relaxed));
                    match detector.detect(&buf) {
                        Some(p) if p.clarity > 0.8 => {
                            // median of the last few readings steadies the needle
                            if recent.len() == 5 {
                                recent.remove(0);
                            }
                            recent.push(p.frequency);
                            let mut sorted = recent.clone();
                            sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
                            let f = sorted[sorted.len() / 2];
                            let n = note_reading(f, a4);
                            let _ = app.emit(
                                "tuner-pitch",
                                PitchEvent {
                                    active: true,
                                    name: n.name,
                                    octave: n.octave,
                                    midi: n.midi,
                                    cents: n.cents,
                                    frequency: n.frequency,
                                    target: n.target,
                                    clarity: p.clarity,
                                    level: p.rms,
                                },
                            );
                        }
                        other => {
                            recent.clear();
                            if last_quiet_emit.elapsed() > Duration::from_millis(250) {
                                last_quiet_emit = Instant::now();
                                let level = other.map(|p| p.rms).unwrap_or_else(|| {
                                    (buf.iter().map(|s| s * s).sum::<f32>() / buf.len() as f32).sqrt()
                                });
                                let _ = app.emit(
                                    "tuner-pitch",
                                    PitchEvent {
                                        active: false,
                                        name: "",
                                        octave: 0,
                                        midi: 0,
                                        cents: 0.0,
                                        frequency: 0.0,
                                        target: 0.0,
                                        clarity: 0.0,
                                        level,
                                    },
                                );
                            }
                        }
                    }
                }
            })
            .map_err(|e| e.to_string())?;

        Ok(Self { _stream: stream, reference, stop })
    }
}

impl Drop for Input {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}
