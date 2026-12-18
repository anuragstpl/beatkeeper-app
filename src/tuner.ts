import { audioMode, call, microphoneAllowed, on, onMobile } from "./native";
import { choices, openSheet, type Choice } from "./sheet";
import { save, type Saved } from "./store";

interface PitchEvent {
  active: boolean;
  name: string;
  octave: number;
  midi: number;
  cents: number;
  frequency: number;
  target: number;
  clarity: number;
  level: number;
}

interface Instrument {
  id: string;
  name: string;
  /** MIDI numbers, low string first. Empty = chromatic. */
  strings: number[];
}

export const INSTRUMENTS: Instrument[] = [
  { id: "guitar", name: "Guitar · Standard", strings: [40, 45, 50, 55, 59, 64] },
  { id: "guitar-dropd", name: "Guitar · Drop D", strings: [38, 45, 50, 55, 59, 64] },
  { id: "bass", name: "Bass · 4 string", strings: [28, 33, 38, 43] },
  { id: "ukulele", name: "Ukulele · GCEA", strings: [67, 60, 64, 69] },
  { id: "violin", name: "Violin", strings: [55, 62, 69, 76] },
  { id: "chromatic", name: "Chromatic", strings: [] },
];

const NAMES = ["C", "C♯", "D", "D♯", "E", "F", "F♯", "G", "G♯", "A", "A♯", "B"];
const noteName = (midi: number) => NAMES[((midi % 12) + 12) % 12];
const octaveOf = (midi: number) => Math.floor(midi / 12) - 1;
const freqOf = (midi: number, a4: number) => a4 * Math.pow(2, (midi - 69) / 12);

const IN_TUNE = 5; // cents

const $ = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;

export function setupTuner(state: Saved) {
  const nameEl = $("note-name");
  const octEl = $("note-octave");
  const freqEl = $("note-freq");
  const status = $("tune-status");
  const statusText = $("tune-status-text");
  const needle = $("needle") as unknown as SVGGElement;
  const stringsEl = $("strings");
  const auto = $<HTMLInputElement>("auto-detect");
  const micLine = $("mic-line");
  const micText = $("mic-text");
  const micFix = $<HTMLButtonElement>("mic-fix");

  let listening = false;
  let selected = 0; // string index used when auto-detect is off
  const tuned = new Set<number>();
  let inTuneSince = 0;

  // Gauge ticks, drawn once (every 5 cents, longer at 0 and ±25/50).
  const ticks = $("gauge-ticks") as unknown as SVGGElement;
  const NS = "http://www.w3.org/2000/svg";
  for (let c = -50; c <= 50; c += 5) {
    const t = ((180 + ((c + 50) / 100) * 180) * Math.PI) / 180;
    const major = c % 25 === 0;
    const r1 = major ? 122 : 130;
    const l = document.createElementNS(NS, "line");
    l.setAttribute("x1", (160 + r1 * Math.cos(t)).toFixed(1));
    l.setAttribute("y1", (166 + r1 * Math.sin(t)).toFixed(1));
    l.setAttribute("x2", (160 + 142 * Math.cos(t)).toFixed(1));
    l.setAttribute("y2", (166 + 142 * Math.sin(t)).toFixed(1));
    l.setAttribute("stroke", major ? "#121317" : "#9EA3AC");
    l.setAttribute("stroke-width", major ? "3" : "2");
    l.setAttribute("stroke-linecap", "round");
    ticks.append(l);
  }

  const instrument = () => INSTRUMENTS.find((i) => i.id === state.instrument) ?? INSTRUMENTS[0];

  function renderInstrument(): void {
    const inst = instrument();
    $("instrument-name").textContent = inst.name;
    $("instrument-notes").textContent = inst.strings.length ? inst.strings.map(noteName).join(" ") : "All notes";
    selected = Math.min(selected, Math.max(0, inst.strings.length - 1));
    tuned.clear();
    renderStrings(-1);
    auto.closest("label")!.hidden = inst.strings.length === 0;
  }

  function renderStrings(active: number): void {
    const inst = instrument();
    stringsEl.replaceChildren(
      ...inst.strings.map((midi, i) => {
        const b = document.createElement("button");
        b.className = "string";
        b.textContent = noteName(midi).replace("♯", "#");
        const isActive = state.autoDetect ? i === active : i === selected;
        if (isActive) b.classList.add("active");
        else if (tuned.has(i)) b.classList.add("done");
        b.setAttribute("aria-label", `String ${i + 1}, ${noteName(midi)}${octaveOf(midi)}${tuned.has(i) ? ", tuned" : ""}`);
        b.addEventListener("click", () => {
          selected = i;
          state.autoDetect = false;
          auto.checked = false;
          save(state);
          renderStrings(i);
        });
        return b;
      }),
    );
  }

  function setNeedle(cents: number | null): void {
    needle.classList.toggle("idle", cents === null);
    const c = cents === null ? 0 : Math.max(-50, Math.min(50, cents));
    needle.style.transform = `rotate(${c * 1.8}deg)`;
  }

  function show(p: PitchEvent): void {
    if (!p.active) {
      setNeedle(null);
      nameEl.parentElement!.classList.add("idle");
      status.className = "status idle";
      statusText.textContent = p.level > 0.004 ? "Listening" : "Play a note";
      inTuneSince = 0;
      return;
    }
    const inst = instrument();
    let midi = p.midi;
    let stringIndex = -1;
    if (inst.strings.length) {
      if (state.autoDetect) {
        // nearest string to what is being played
        stringIndex = inst.strings.reduce(
          (best, m, i) => (Math.abs(m - p.midi) < Math.abs(inst.strings[best] - p.midi) ? i : best),
          0,
        );
      } else {
        stringIndex = selected;
      }
      midi = inst.strings[stringIndex];
    }
    const target = freqOf(midi, state.a4);
    const cents = 1200 * Math.log2(p.frequency / target);

    nameEl.parentElement!.classList.remove("idle");
    nameEl.textContent = noteName(midi);
    octEl.textContent = String(octaveOf(midi));
    freqEl.textContent = `${p.frequency.toFixed(1)} Hz · ${cents >= 0 ? "+" : "−"}${Math.abs(Math.round(cents))} cents`;
    setNeedle(cents);

    if (Math.abs(cents) <= IN_TUNE) {
      status.className = "status ok";
      statusText.textContent = "In tune";
      if (!inTuneSince) inTuneSince = performance.now();
      if (stringIndex >= 0 && performance.now() - inTuneSince > 600) tuned.add(stringIndex);
    } else {
      inTuneSince = 0;
      const far = Math.abs(cents) > 50;
      status.className = cents < 0 ? "status low" : "status high";
      statusText.textContent = cents < 0 ? (far ? "Much too low" : "Tune up") : far ? "Much too high" : "Tune down";
    }
    renderStrings(stringIndex);
  }

  on<PitchEvent>("tuner-pitch", (p) => listening && show(p));

  function micMessage(text: string, problem: boolean, fix: string | null): void {
    micText.textContent = text;
    micLine.classList.toggle("problem", problem);
    micFix.hidden = fix === null;
    if (fix) micFix.textContent = fix;
  }

  async function start(ask = true): Promise<void> {
    if (listening) return;
    if (!(await microphoneAllowed(ask))) {
      micMessage("The tuner needs the microphone to hear your instrument.", true, "Allow");
      return;
    }
    await audioMode("record");
    try {
      await call("tuner_start", { a4: state.a4 });
      listening = true;
      micMessage("Listening · microphone is on", false, null);
    } catch (e) {
      const msg = String(e);
      if (msg.includes("not running inside")) {
        micMessage("Preview: the tuner listens in the app", false, null);
      } else {
        micMessage("Another app may be using the microphone. Close it and try again.", true, "Try again");
      }
    }
  }

  function stop(): void {
    if (!listening) return;
    listening = false;
    call("tuner_stop").catch(() => {});
    audioMode("playback");
    setNeedle(null);
  }

  micFix.addEventListener("click", () => start(true));
  auto.addEventListener("change", () => {
    state.autoDetect = auto.checked;
    save(state);
    renderStrings(-1);
  });
  $("instrument").addEventListener("click", () => {
    const items: Choice<string>[] = INSTRUMENTS.map((i) => ({
      value: i.id,
      label: i.name,
      note: i.strings.length ? i.strings.map(noteName).join(" ") : "Any note",
    }));
    openSheet(
      "Instrument",
      choices(items, state.instrument, 2, (id) => {
        state.instrument = id;
        save(state);
        renderInstrument();
      }),
    );
  });

  auto.checked = state.autoDetect;
  renderInstrument();
  setNeedle(null);
  if (!onMobile) micMessage("Preview: the tuner listens in the app", false, null);

  return {
    start,
    stop,
    referenceChanged: () => call("tuner_reference", { a4: state.a4 }).catch(() => {}),
  };
}
