//! Pitch detection with the YIN algorithm (de Cheveigné & Kawahara, 2002).

use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Pitch {
    pub frequency: f32,
    /// 0..1, how periodic the sound is. Above ~0.85 is a clean note.
    pub clarity: f32,
    /// Loudness of the analysed window (root mean square).
    pub rms: f32,
}

pub struct PitchDetector {
    sample_rate: f32,
    window: usize,
    threshold: f32,
    min_freq: f32,
    max_freq: f32,
    yin: Vec<f32>,
    /// Quieter than this counts as silence.
    pub silence_rms: f32,
}

impl PitchDetector {
    /// `window` samples are analysed per call; lowest detectable note is `sample_rate / (window / 2)`.
    pub fn new(sample_rate: f32, window: usize) -> Self {
        Self {
            sample_rate,
            window,
            threshold: 0.12,
            min_freq: 30.0,
            max_freq: 2_000.0,
            yin: vec![0.0; window / 2],
            silence_rms: 0.006,
        }
    }

    pub fn window(&self) -> usize {
        self.window
    }

    pub fn detect(&mut self, samples: &[f32]) -> Option<Pitch> {
        if samples.len() < self.window {
            return None;
        }
        let x = &samples[..self.window];
        let rms = (x.iter().map(|s| s * s).sum::<f32>() / x.len() as f32).sqrt();
        if rms < self.silence_rms {
            return None;
        }
        let half = self.window / 2;
        let tau_min = ((self.sample_rate / self.max_freq) as usize).max(2);
        let tau_max = ((self.sample_rate / self.min_freq) as usize).min(half - 1);

        // Difference function and its cumulative-mean normalisation, in one pass.
        self.yin[0] = 1.0;
        let mut running = 0.0f32;
        for tau in 1..=tau_max {
            let mut d = 0.0f32;
            for j in 0..half {
                let diff = x[j] - x[j + tau];
                d += diff * diff;
            }
            running += d;
            self.yin[tau] = if running > 0.0 { d * tau as f32 / running } else { 1.0 };
        }

        // First dip under the threshold, then follow it down to its local minimum.
        let mut best = None;
        let mut tau = tau_min;
        while tau < tau_max {
            if self.yin[tau] < self.threshold {
                while tau + 1 < tau_max && self.yin[tau + 1] < self.yin[tau] {
                    tau += 1;
                }
                best = Some(tau);
                break;
            }
            tau += 1;
        }
        let tau = match best {
            Some(t) => t,
            None => {
                // No clean dip: accept the global minimum only if it is reasonably periodic.
                let (t, v) = (tau_min..tau_max)
                    .map(|t| (t, self.yin[t]))
                    .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap())?;
                if v > 0.3 {
                    return None;
                }
                t
            }
        };

        // Parabolic interpolation around the minimum for sub-sample precision.
        let refined = if tau > 1 && tau + 1 < tau_max {
            let (s0, s1, s2) = (self.yin[tau - 1], self.yin[tau], self.yin[tau + 1]);
            let denom = 2.0 * (2.0 * s1 - s2 - s0);
            if denom.abs() > f32::EPSILON {
                tau as f32 + (s2 - s0) / denom
            } else {
                tau as f32
            }
        } else {
            tau as f32
        };
        let frequency = self.sample_rate / refined;
        if !(self.min_freq..=self.max_freq).contains(&frequency) {
            return None;
        }
        Some(Pitch { frequency, clarity: (1.0 - self.yin[tau]).clamp(0.0, 1.0), rms })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    fn tone(sr: f32, n: usize, f: f32, harmonics: &[f32]) -> Vec<f32> {
        let mut seed = 1u32;
        (0..n)
            .map(|i| {
                let t = i as f32 / sr;
                let mut s = 0.0;
                for (k, a) in harmonics.iter().enumerate() {
                    s += a * (TAU * f * (k + 1) as f32 * t).sin();
                }
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                s * 0.3 + (seed as f32 / u32::MAX as f32 - 0.5) * 0.01
            })
            .collect()
    }

    fn cents(a: f32, b: f32) -> f32 {
        1200.0 * (a / b).log2()
    }

    #[test]
    fn finds_pure_tones_within_one_cent() {
        let sr = 48_000.0;
        let mut d = PitchDetector::new(sr, 3072);
        for f in [41.2, 82.41, 110.0, 196.0, 440.0, 659.25, 1318.5] {
            let p = d.detect(&tone(sr, 3072, f, &[1.0])).expect("detected");
            assert!(cents(p.frequency, f).abs() < 1.0, "{f} Hz read as {}", p.frequency);
        }
    }

    #[test]
    fn finds_the_fundamental_of_a_bright_string() {
        // low E on a guitar: the 2nd and 3rd harmonics are louder than the fundamental
        let sr = 44_100.0;
        let mut d = PitchDetector::new(sr, 3072);
        let p = d.detect(&tone(sr, 3072, 82.41, &[0.5, 1.0, 0.8, 0.4, 0.2])).unwrap();
        assert!(cents(p.frequency, 82.41).abs() < 3.0, "read {}", p.frequency);
        assert!(p.clarity > 0.8);
    }

    #[test]
    fn silence_and_noise_give_nothing() {
        let sr = 48_000.0;
        let mut d = PitchDetector::new(sr, 3072);
        assert!(d.detect(&vec![0.0; 3072]).is_none());
        let mut seed = 7u32;
        let noise: Vec<f32> = (0..3072)
            .map(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                seed as f32 / u32::MAX as f32 - 0.5
            })
            .collect();
        assert!(d.detect(&noise).is_none());
    }
}
