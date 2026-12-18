//! Beatkeeper's audio engine. No platform code lives here: everything is plain
//! sample math, so it runs (and is tested) the same on Android, iOS and desktop.

pub mod metronome;
pub mod notes;
pub mod pitch;
pub mod sounds;
pub mod tap;

pub use metronome::{BeatLevel, Metronome, MetronomeSettings, Tick};
pub use notes::{note_reading, NoteReading};
pub use pitch::{Pitch, PitchDetector};
pub use sounds::SoundKind;
pub use tap::TapTempo;
