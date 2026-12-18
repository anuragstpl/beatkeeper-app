//! Turning a frequency into a note name, octave and cents.

use serde::Serialize;

pub const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteReading {
    pub name: &'static str,
    pub octave: i32,
    pub midi: i32,
    /// How far off the nearest note, -50 ..= +50.
    pub cents: f32,
    pub frequency: f32,
    /// Exact frequency of the nearest note.
    pub target: f32,
}

pub fn midi_to_freq(midi: i32, a4: f32) -> f32 {
    a4 * 2f32.powf((midi - 69) as f32 / 12.0)
}

/// Cents between a frequency and the exact pitch of a MIDI note.
pub fn cents_from(freq: f32, midi: i32, a4: f32) -> f32 {
    1200.0 * (freq / midi_to_freq(midi, a4)).log2()
}

pub fn note_reading(freq: f32, a4: f32) -> NoteReading {
    let midi_f = 69.0 + 12.0 * (freq / a4).log2();
    let midi = midi_f.round() as i32;
    NoteReading {
        name: NAMES[midi.rem_euclid(12) as usize],
        octave: midi.div_euclid(12) - 1,
        midi,
        cents: (midi_f - midi as f32) * 100.0,
        frequency: freq,
        target: midi_to_freq(midi, a4),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_octaves_and_cents() {
        let a = note_reading(440.0, 440.0);
        assert_eq!((a.name, a.octave, a.midi), ("A", 4, 69));
        assert!(a.cents.abs() < 0.01);

        let low_e = note_reading(82.41, 440.0);
        assert_eq!((low_e.name, low_e.octave), ("E", 2));

        let sharp = note_reading(110.2, 440.0);
        assert_eq!((sharp.name, sharp.octave), ("A", 2));
        assert!((sharp.cents - 3.1).abs() < 0.2, "{}", sharp.cents);

        let c = note_reading(261.63, 440.0);
        assert_eq!((c.name, c.octave), ("C", 4));
    }

    #[test]
    fn respects_a_different_reference_pitch() {
        let r = note_reading(432.0, 432.0);
        assert_eq!(r.name, "A");
        assert!(r.cents.abs() < 0.01);
        assert!((cents_from(440.0, 69, 432.0) - 31.77).abs() < 0.1);
    }
}
