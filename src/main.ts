import "@fontsource/inter/400.css";
import "@fontsource/inter/500.css";
import "@fontsource/inter/600.css";
import "@fontsource/space-grotesk/500.css";
import "@fontsource/space-grotesk/600.css";
import "@fontsource/space-grotesk/700.css";

import { setupMetronome, volumeChanged } from "./metronome";
import { keepAwake, setupChrome } from "./native";
import { closeSheet, openSheet } from "./sheet";
import { defaults, load, save } from "./store";
import { setupTuner } from "./tuner";

const state = load();
const metronome = setupMetronome(state);
const tuner = setupTuner(state);

// ------------------------------------------------------------------- tabs
const tabs = {
  metronome: document.getElementById("tab-metronome")!,
  tuner: document.getElementById("tab-tuner")!,
};
const screens = {
  metronome: document.getElementById("screen-metronome")!,
  tuner: document.getElementById("screen-tuner")!,
};

function showTab(which: "metronome" | "tuner"): void {
  state.tab = which;
  save(state);
  for (const k of ["metronome", "tuner"] as const) {
    tabs[k].setAttribute("aria-selected", String(k === which));
    screens[k].hidden = k !== which;
  }
  if (which === "tuner") {
    tuner.start(true);
    keepAwake(true); // nobody wants the screen to sleep mid-tuning
  } else {
    tuner.stop();
  }
}
tabs.metronome.addEventListener("click", () => showTab("metronome"));
tabs.tuner.addEventListener("click", () => showTab("tuner"));

// The metronome keeps playing in the background; the tuner stops listening.
document.addEventListener("visibilitychange", () => {
  if (document.hidden) tuner.stop();
  else if (state.tab === "tuner") tuner.start(false);
});

// --------------------------------------------------------------- settings
document.getElementById("open-settings")!.addEventListener("click", () => {
  const box = document.createElement("div");
  box.innerHTML = `
    <label class="setting"><span>Click volume</span>
      <input type="range" min="0" max="100" step="1" id="set-volume" aria-label="Click volume"></label>
    <div class="setting"><span>Tuner reference (A4)</span>
      <div class="stepper">
        <button type="button" id="a4-down" aria-label="Lower reference">−</button>
        <output id="a4-value"></output>
        <button type="button" id="a4-up" aria-label="Raise reference">+</button>
      </div></div>
    <label class="setting"><span>Keep the screen on while playing</span>
      <input type="checkbox" role="switch" class="sw" id="set-awake"></label>
    <div class="setting"><span>Reset tempo, beats and sounds</span>
      <button type="button" class="link-btn" id="set-reset">Reset</button></div>
    <p class="sheet-note">The click keeps playing when the screen is off or you switch apps. The tuner only listens while its tab is open.</p>`;
  openSheet("Settings", box);

  const vol = box.querySelector<HTMLInputElement>("#set-volume")!;
  vol.value = String(Math.round(state.volume * 100));
  vol.addEventListener("input", () => {
    state.volume = Number(vol.value) / 100;
    volumeChanged(state);
  });

  const a4Out = box.querySelector("#a4-value")!;
  const showA4 = () => (a4Out.textContent = `${state.a4} Hz`);
  const stepA4 = (d: number) => {
    state.a4 = Math.min(460, Math.max(415, state.a4 + d));
    showA4();
    save(state);
    tuner.referenceChanged();
  };
  box.querySelector("#a4-down")!.addEventListener("click", () => stepA4(-1));
  box.querySelector("#a4-up")!.addEventListener("click", () => stepA4(1));
  showA4();

  const awake = box.querySelector<HTMLInputElement>("#set-awake")!;
  awake.checked = state.keepAwake;
  awake.addEventListener("change", () => {
    state.keepAwake = awake.checked;
    save(state);
  });

  box.querySelector("#set-reset")!.addEventListener("click", () => {
    const keep = { a4: state.a4, instrument: state.instrument, tab: state.tab };
    Object.assign(state, defaults, { beats: [...defaults.beats] }, keep);
    save(state);
    closeSheet();
    location.reload();
  });
});

// ------------------------------------------------------------- start up
showTab(state.tab);
setupChrome("#E6E8EB", false).catch((e) => console.warn("layout", e));
window.addEventListener("pagehide", () => metronome.stop());
