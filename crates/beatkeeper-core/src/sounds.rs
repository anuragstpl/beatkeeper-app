//! Click sounds, synthesised once at start-up so the audio callback only copies samples.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SoundKind {
    #[default]
    Woodblock,
    Beep,
    Click,
    Cowbell,
}

/// How loud and how bright a click is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClickLevel {
    /// First beat of the bar, or any beat the player marked.
    Accent,
    /// An ordinary beat.
    Beat,
    /// A subdivision between beats.
    Sub,
}

impl ClickLevel {
    fn index(self) -> usize {
        match self {
            ClickLevel::Accent => 0,
            ClickLevel::Beat => 1,
            ClickLevel::Sub => 2,
        }
    }
}

/// Pre-rendered clicks for every sound and level at one sample rate.
pub struct SoundBank {
    clips: Vec<[Vec<f32>; 3]>,
}

impl SoundBank {
    pub fn new(sample_rate: f32) -> Self {
        let kinds = [SoundKind::Woodblock, SoundKind::Beep, SoundKind::Click, SoundKind::Cowbell];
        let clips = kinds
            .iter()
            .map(|&k| {
                [
                    render(k, ClickLevel::Accent, sample_rate),
                    render(k, ClickLevel::Beat, sample_rate),
                    render(k, ClickLevel::Sub, sample_rate),
                ]
            })
            .collect();
        Self { clips }
    }

    pub fn clip(&self, kind: SoundKind, level: ClickLevel) -> &[f32] {
        let k = match kind {
            SoundKind::Woodblock => 0,
            SoundKind::Beep => 1,
            SoundKind::Click => 2,
            SoundKind::Cowbell => 3,
        };
        &self.clips[k][level.index()]
    }
}

/// Small deterministic noise source (xorshift32), so clicks sound identical every run.
struct Noise(u32);
impl Noise {
    fn next(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
}

fn render(kind: SoundKind, level: ClickLevel, sr: f32) -> Vec<f32> {
    use std::f32::consts::TAU;
    let gain = match level {
        ClickLevel::Accent => 1.0,
        ClickLevel::Beat => 0.72,
        ClickLevel::Sub => 0.42,
    };
    let mut noise = Noise(0x9E37_79B9);
    let (len_s, out): (f32, Box<dyn Fn(f32, &mut Noise) -> f32>) = match kind {
        SoundKind::Woodblock => {
            let f = match level {
                ClickLevel::Accent => 1250.0,
                ClickLevel::Beat => 900.0,
                ClickLevel::Sub => 760.0,
            };
            (
                0.09,
                Box::new(move |t, n| {
                    let body = (TAU * f * t).sin() * (-t / 0.022).exp()
                        + 0.45 * (TAU * f * 2.71 * t).sin() * (-t / 0.009).exp();
                    let strike = n.next() * (-t / 0.0015).exp() * 0.5;
                    body + strike
                }),
            )
        }
        SoundKind::Beep => {
            let f = match level {
                ClickLevel::Accent => 1760.0,
                ClickLevel::Beat => 1100.0,
                ClickLevel::Sub => 880.0,
            };
            (
                0.06,
                Box::new(move |t, _| {
                    let attack = (t / 0.002).min(1.0);
                    let release = ((0.06 - t) / 0.012).clamp(0.0, 1.0);
                    (TAU * f * t).sin() * attack * release * 0.8
                }),
            )
        }
        SoundKind::Click => {
            let bright = match level {
                ClickLevel::Accent => 0.9,
                ClickLevel::Beat => 0.75,
                ClickLevel::Sub => 0.6,
            };
            let prev_in = std::cell::Cell::new(0.0f32);
            let prev_out = std::cell::Cell::new(0.0f32);
            (
                0.012,
                Box::new(move |t, n| {
                    // one-pole high-pass on white noise: a dry, woody tick
                    let x = n.next();
                    let y = bright * (prev_out.get() + x - prev_in.get());
                    prev_in.set(x);
                    prev_out.set(y);
                    y * (-t / 0.003).exp()
                }),
            )
        }
        SoundKind::Cowbell => {
            let base = match level {
                ClickLevel::Accent => 800.0,
                ClickLevel::Beat => 560.0,
                ClickLevel::Sub => 540.0,
            };
            (
                0.16,
                Box::new(move |t, _| {
                    let env = (-t / 0.05).exp();
                    let a = (TAU * base * t).sin() + 0.8 * (TAU * base * 1.48 * t).sin();
                    (a * 0.55) * env
                }),
            )
        }
    };
    let n = (len_s * sr) as usize;
    let mut buf: Vec<f32> = (0..n).map(|i| out(i as f32 / sr, &mut noise)).collect();
    // normalise each clip to the same peak, then apply the level gain
    let peak = buf.iter().fold(0.0f32, |m, &s| m.max(s.abs())).max(1e-6);
    for s in &mut buf {
        *s = *s / peak * 0.9 * gain;
    }
    // 2 ms fade-out so no clip ends on a non-zero sample (no clicks after the click)
    let fade = ((0.002 * sr) as usize).min(buf.len());
    let len = buf.len();
    for i in 0..fade {
        buf[len - 1 - i] *= i as f32 / fade as f32;
    }
    buf
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_clip_is_non_empty_bounded_and_ends_silent() {
        let bank = SoundBank::new(48_000.0);
        for kind in [SoundKind::Woodblock, SoundKind::Beep, SoundKind::Click, SoundKind::Cowbell] {
            for level in [ClickLevel::Accent, ClickLevel::Beat, ClickLevel::Sub] {
                let c = bank.clip(kind, level);
                assert!(!c.is_empty());
                assert!(c.iter().all(|s| s.abs() <= 0.91), "{kind:?} {level:?} clips");
                assert!(c.last().unwrap().abs() < 1e-3);
            }
        }
    }

    #[test]
    fn accents_are_louder_than_subdivisions() {
        let bank = SoundBank::new(44_100.0);
        let peak = |c: &[f32]| c.iter().fold(0.0f32, |m, &s| m.max(s.abs()));
        let a = peak(bank.clip(SoundKind::Woodblock, ClickLevel::Accent));
        let s = peak(bank.clip(SoundKind::Woodblock, ClickLevel::Sub));
        assert!(a > s * 1.5);
    }
}
