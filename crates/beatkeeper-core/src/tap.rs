//! Tap tempo: average the last few taps, forget them after a pause.

use crate::metronome::{MAX_BPM, MIN_BPM};

#[derive(Default)]
pub struct TapTempo {
    taps: Vec<f64>,
}

impl TapTempo {
    const RESET_AFTER_MS: f64 = 2_000.0;
    const KEEP: usize = 6;

    /// Register a tap at `t_ms` (any monotonic clock). Returns a tempo once two taps are in.
    pub fn tap(&mut self, t_ms: f64) -> Option<f32> {
        if let Some(&last) = self.taps.last() {
            if t_ms - last > Self::RESET_AFTER_MS || t_ms <= last {
                self.taps.clear();
            }
        }
        self.taps.push(t_ms);
        if self.taps.len() > Self::KEEP {
            self.taps.remove(0);
        }
        if self.taps.len() < 2 {
            return None;
        }
        let span = self.taps.last().unwrap() - self.taps.first().unwrap();
        let avg = span / (self.taps.len() - 1) as f64;
        Some(((60_000.0 / avg) as f32).clamp(MIN_BPM, MAX_BPM).round())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn averages_and_resets() {
        let mut t = TapTempo::default();
        assert_eq!(t.tap(0.0), None);
        assert_eq!(t.tap(500.0), Some(120.0));
        assert_eq!(t.tap(1010.0), Some(119.0));
        assert_eq!(t.tap(5000.0), None); // long pause starts over
        assert_eq!(t.tap(5250.0), Some(240.0));
    }
}
