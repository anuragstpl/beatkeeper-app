//! Sample-accurate metronome.
//!
//! Time is counted in samples, never in timers: the gap until the next tick is a
//! fractional sample count that is decremented once per rendered frame. Tick
//! positions therefore never drift, however long it plays, and the engine keeps
//! perfect time whether the screen is on, off, or the app is in the background.

use crate::sounds::{ClickLevel, SoundBank, SoundKind};
use serde::{Deserialize, Serialize};

pub const MIN_BPM: f32 = 20.0;
pub const MAX_BPM: f32 = 300.0;
pub const MAX_BEATS: usize = 16;
pub const MAX_VOICES: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BeatLevel {
    Accent,
    Normal,
    Mute,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MetronomeSettings {
    pub bpm: f32,
    /// One entry per beat in the bar; its length is the time signature's top number.
    pub beats: Vec<BeatLevel>,
    /// Clicks per beat: 1 quarters, 2 eighths, 3 triplets, 4 sixteenths.
    pub subdivision: u8,
    pub sound: SoundKind,
    /// 0.0 ..= 1.0
    pub volume: f32,
}

impl Default for MetronomeSettings {
    fn default() -> Self {
        Self {
            bpm: 120.0,
            beats: vec![BeatLevel::Accent, BeatLevel::Normal, BeatLevel::Normal, BeatLevel::Normal],
            subdivision: 1,
            sound: SoundKind::Woodblock,
            volume: 0.9,
        }
    }
}

impl MetronomeSettings {
    /// Clamp every field into a range the engine can play.
    pub fn sanitized(mut self) -> Self {
        if !self.bpm.is_finite() {
            self.bpm = 120.0;
        }
        self.bpm = self.bpm.clamp(MIN_BPM, MAX_BPM);
        if self.beats.is_empty() {
            self.beats.push(BeatLevel::Accent);
        }
        self.beats.truncate(MAX_BEATS);
        self.subdivision = self.subdivision.clamp(1, 4);
        if !self.volume.is_finite() {
            self.volume = 0.9;
        }
        self.volume = self.volume.clamp(0.0, 1.0);
        self
    }

    pub fn steps_per_bar(&self) -> usize {
        self.beats.len() * self.subdivision as usize
    }
}

/// One tick of the metronome, reported to the UI so the beat dots can light up.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tick {
    /// Beat within the bar, from 0.
    pub beat: usize,
    /// Subdivision within the beat; 0 is the beat itself.
    pub sub: u8,
    pub accent: bool,
    pub muted: bool,
    /// Frame offset inside the buffer that produced this tick.
    pub frame: usize,
}

#[derive(Clone, Copy)]
struct Voice {
    kind: SoundKind,
    level: ClickLevel,
    pos: usize,
}

pub struct Metronome {
    sample_rate: f64,
    settings: MetronomeSettings,
    /// Samples (fractional) until the next tick fires.
    until_next: f64,
    /// Position in the bar, counted in subdivision steps.
    step: usize,
    bank: SoundBank,
    voices: [Option<Voice>; MAX_VOICES],
}

impl Metronome {
    pub fn new(sample_rate: f32, settings: MetronomeSettings) -> Self {
        Self {
            sample_rate: sample_rate as f64,
            settings: settings.sanitized(),
            until_next: 0.0,
            step: 0,
            bank: SoundBank::new(sample_rate),
            voices: [None; MAX_VOICES],
        }
    }

    pub fn settings(&self) -> &MetronomeSettings {
        &self.settings
    }

    /// Samples between two ticks at the current tempo and subdivision.
    pub fn step_samples(&self) -> f64 {
        self.sample_rate * 60.0 / self.settings.bpm as f64 / self.settings.subdivision as f64
    }

    /// Start again from beat one; the first tick plays on the next rendered frame.
    pub fn restart(&mut self) {
        self.until_next = 0.0;
        self.step = 0;
    }

    /// Change settings while playing. A tempo change stretches the wait for the
    /// next tick, so speeding up or slowing down takes effect at once and stays on the grid.
    pub fn set_settings(&mut self, settings: MetronomeSettings) {
        let settings = settings.sanitized();
        let old_step = self.step_samples();
        let old_sub = self.settings.subdivision as usize;
        self.settings = settings;
        let new_step = self.step_samples();
        if self.until_next > 0.0 {
            self.until_next *= new_step / old_step;
        }
        let new_sub = self.settings.subdivision as usize;
        if new_sub != old_sub {
            // Keep the current beat, continue on its next subdivision grid.
            let beat = self.step / old_sub;
            self.step = beat * new_sub;
        }
        let total = self.settings.steps_per_bar();
        self.step %= total;
    }

    /// Fill an interleaved buffer. `on_tick` is called for every tick that starts in it.
    pub fn render(&mut self, out: &mut [f32], channels: usize, mut on_tick: impl FnMut(Tick)) {
        let channels = channels.max(1);
        let frames = out.len() / channels;
        let volume = self.settings.volume;
        for f in 0..frames {
            while self.until_next <= 0.0 {
                self.fire(f, &mut on_tick);
                self.until_next += self.step_samples();
            }
            self.until_next -= 1.0;

            let mut s = 0.0f32;
            for slot in self.voices.iter_mut() {
                if let Some(v) = slot {
                    let clip = self.bank.clip(v.kind, v.level);
                    if v.pos < clip.len() {
                        s += clip[v.pos];
                        v.pos += 1;
                    } else {
                        *slot = None;
                    }
                }
            }
            let s = (s * volume).clamp(-1.0, 1.0);
            for c in 0..channels {
                out[f * channels + c] = s;
            }
        }
    }

    fn fire(&mut self, frame: usize, on_tick: &mut impl FnMut(Tick)) {
        let sub_count = self.settings.subdivision as usize;
        let beat = self.step / sub_count;
        let sub = (self.step % sub_count) as u8;
        let beat_level = self.settings.beats.get(beat).copied().unwrap_or(BeatLevel::Normal);
        let level = match (sub, beat_level) {
            (_, BeatLevel::Mute) => None,
            (0, BeatLevel::Accent) => Some(ClickLevel::Accent),
            (0, BeatLevel::Normal) => Some(ClickLevel::Beat),
            _ => Some(ClickLevel::Sub),
        };
        if let Some(level) = level {
            self.start_voice(Voice { kind: self.settings.sound, level, pos: 0 });
        }
        on_tick(Tick {
            beat,
            sub,
            accent: sub == 0 && beat_level == BeatLevel::Accent,
            muted: level.is_none(),
            frame,
        });
        self.step = (self.step + 1) % self.settings.steps_per_bar();
    }

    fn start_voice(&mut self, v: Voice) {
        if let Some(slot) = self.voices.iter_mut().find(|s| s.is_none()) {
            *slot = Some(v);
            return;
        }
        // All slots busy (very fast tempo with a long sound): replace the oldest.
        let oldest = self
            .voices
            .iter()
            .enumerate()
            .max_by_key(|(_, s)| s.map(|v| v.pos).unwrap_or(0))
            .map(|(i, _)| i)
            .unwrap_or(0);
        self.voices[oldest] = Some(v);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tick_frames(m: &mut Metronome, seconds: f64, block: usize) -> Vec<(u64, Tick)> {
        let sr = m.sample_rate;
        let total = (seconds * sr) as u64;
        let mut buf = vec![0.0f32; block * 2];
        let mut out = Vec::new();
        let mut rendered = 0u64;
        while rendered < total {
            let base = rendered;
            m.render(&mut buf, 2, |t| out.push((base + t.frame as u64, t)));
            rendered += block as u64;
        }
        out
    }

    #[test]
    fn no_drift_over_ten_minutes_at_an_awkward_tempo() {
        let s = MetronomeSettings { bpm: 133.0, ..Default::default() };
        let mut m = Metronome::new(48_000.0, s);
        let ticks = tick_frames(&mut m, 600.0, 192);
        let step = 48_000.0 * 60.0 / 133.0;
        assert!(ticks.len() > 1300);
        for (i, (frame, _)) in ticks.iter().enumerate() {
            let ideal = i as f64 * step;
            assert!((*frame as f64 - ideal).abs() <= 1.0, "tick {i} at {frame}, ideal {ideal}");
        }
    }

    #[test]
    fn block_size_does_not_change_timing() {
        let s = MetronomeSettings { bpm: 97.0, subdivision: 3, ..Default::default() };
        let a: Vec<u64> = tick_frames(&mut Metronome::new(44_100.0, s.clone()), 30.0, 64)
            .into_iter()
            .map(|(f, _)| f)
            .collect();
        let b: Vec<u64> = tick_frames(&mut Metronome::new(44_100.0, s), 30.0, 1024)
            .into_iter()
            .map(|(f, _)| f)
            .collect();
        let n = a.len().min(b.len());
        assert_eq!(a[..n], b[..n]);
    }

    #[test]
    fn bar_structure_accents_and_mutes() {
        let s = MetronomeSettings {
            bpm: 120.0,
            beats: vec![BeatLevel::Accent, BeatLevel::Normal, BeatLevel::Mute],
            subdivision: 2,
            ..Default::default()
        };
        let mut m = Metronome::new(48_000.0, s);
        let ticks: Vec<Tick> = tick_frames(&mut m, 3.0, 256).into_iter().map(|(_, t)| t).collect();
        let first_bar: Vec<(usize, u8, bool, bool)> =
            ticks[..6].iter().map(|t| (t.beat, t.sub, t.accent, t.muted)).collect();
        assert_eq!(
            first_bar,
            vec![(0, 0, true, false), (0, 1, false, false), (1, 0, false, false), (1, 1, false, false), (2, 0, false, true), (2, 1, false, true)]
        );
        assert_eq!(ticks[6].beat, 0);
    }

    #[test]
    fn tempo_change_takes_effect_before_the_next_tick() {
        let mut m = Metronome::new(48_000.0, MetronomeSettings { bpm: 60.0, ..Default::default() });
        let mut buf = vec![0.0f32; 24_000];
        m.render(&mut buf, 1, |_| {}); // half a second into a one-second beat
        m.set_settings(MetronomeSettings { bpm: 120.0, ..Default::default() });
        let mut next = None;
        let mut buf = vec![0.0f32; 48_000];
        m.render(&mut buf, 1, |t| {
            if next.is_none() {
                next = Some(t.frame)
            }
        });
        // half the remaining wait at double speed
        assert_eq!(next, Some(12_000));
    }

    #[test]
    fn output_never_clips_even_with_long_sounds_at_max_speed() {
        let s = MetronomeSettings { bpm: 300.0, subdivision: 4, sound: SoundKind::Cowbell, volume: 1.0, ..Default::default() };
        let mut m = Metronome::new(48_000.0, s);
        let mut buf = vec![0.0f32; 48_000];
        m.render(&mut buf, 1, |_| {});
        assert!(buf.iter().all(|s| s.abs() <= 1.0));
        assert!(buf.iter().any(|s| s.abs() > 0.1));
    }

    #[test]
    fn settings_are_clamped_and_parse_from_json() {
        let s: MetronomeSettings = serde_json::from_str(
            r#"{"bpm": 999, "beats": ["accent","normal"], "subdivision": 9, "sound": "beep", "volume": 3}"#,
        )
        .unwrap();
        let s = s.sanitized();
        assert_eq!(s.bpm, MAX_BPM);
        assert_eq!(s.subdivision, 4);
        assert_eq!(s.volume, 1.0);
        assert_eq!(s.sound, SoundKind::Beep);
    }
}
