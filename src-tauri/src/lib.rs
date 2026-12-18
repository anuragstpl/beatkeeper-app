mod audio;

use audio::Audio;
use beatkeeper_core::{MetronomeSettings, TapTempo};
use std::sync::Mutex;
use tauri::{Manager, State};

#[tauri::command]
fn metronome_start(audio: State<Audio>, settings: MetronomeSettings) -> Result<(), String> {
    audio.metronome_start(settings)
}

#[tauri::command]
fn metronome_update(audio: State<Audio>, settings: MetronomeSettings) {
    audio.metronome_update(settings);
}

#[tauri::command]
fn metronome_stop(audio: State<Audio>) {
    audio.metronome_stop();
}

/// `at` is the tap time in milliseconds from the page's clock (performance.now()).
#[tauri::command]
fn tap_tempo(taps: State<Mutex<TapTempo>>, at: f64) -> Option<f32> {
    taps.lock().ok()?.tap(at)
}

#[tauri::command]
fn tuner_start(audio: State<Audio>, a4: f32) -> Result<(), String> {
    audio.tuner_start(a4)
}

#[tauri::command]
fn tuner_reference(audio: State<Audio>, a4: f32) {
    audio.tuner_reference(a4);
}

#[tauri::command]
fn tuner_stop(audio: State<Audio>) {
    audio.tuner_stop();
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_mobilekit::init())
        .setup(|app| {
            app.manage(Audio::spawn(app.handle().clone()));
            app.manage(Mutex::new(TapTempo::default()));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            metronome_start,
            metronome_update,
            metronome_stop,
            tap_tempo,
            tuner_start,
            tuner_reference,
            tuner_stop
        ])
        .run(tauri::generate_context!())
        .expect("error while running Beatkeeper");
}
