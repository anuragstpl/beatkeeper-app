import { call, keepAwake, on } from "./native";
import { askIfDue, noteGoodMoment } from "./review";
import { choices, openSheet, type Choice } from "./sheet";
import { save, type Saved } from "./store";

const MIN = 20;
const MAX = 300;
const DIAL_SWEEP = 593.8; // stroke length of the 270° track (r = 126)
const DIAL_CIRC = 791.7;

interface Tick {
  beat: number;
  sub: number;
  accent: boolean;
  muted: boolean;
}

type Level = Saved["beats"][number];

const METERS: Array<{ id: string; beats: Level[]; note: string }> = [
  { id: "2/4", beats: ["accent", "normal"], note: "March" },
  { id: "3/4", beats: ["accent", "normal", "normal"], note: "Waltz" },
  { id: "4/4", beats: ["accent", "normal", "normal", "normal"], note: "Common" },
  { id: "5/4", beats: ["accent", "normal", "normal", "normal", "normal"], note: "" },
  { id: "6/8", beats: ["accent", "normal", "normal", "accent", "normal", "normal"], note: "2 groups of 3" },
  { id: "7/8", beats: ["accent", "normal", "accent", "normal", "accent", "normal", "normal"], note: "2+2+3" },
  { id: "9/8", beats: ["accent", "normal", "normal", "accent", "normal", "normal", "accent", "normal", "normal"], note: "3 groups of 3" },
  { id: "12/8", beats: ["accent", "normal", "normal", "accent", "normal", "normal", "accent", "normal", "normal", "accent", "normal", "normal"], note: "4 groups of 3" },
];

const SUBDIVISIONS: Choice<number>[] = [
  { value: 1, label: "Quarters", note: "1 per beat" },
  { value: 2, label: "Eighths", note: "2 per beat" },
  { value: 3, label: "Triplets", note: "3 per beat" },
  { value: 4, label: "Sixteenths", note: "4 per beat" },
];

const SOUNDS: Choice<Saved["sound"]>[] = [
  { value: "woodblock", label: "Woodblock" },
  { value: "beep", label: "Beep" },
  { value: "click", label: "Click" },
  { value: "cowbell", label: "Cowbell" },
];

export function marking(bpm: number): string {
  if (bpm < 40) return "Grave";
  if (bpm < 60) return "Largo";
  if (bpm < 66) return "Larghetto";
  if (bpm < 76) return "Adagio";
  if (bpm < 108) return "Andante";
  if (bpm < 120) return "Moderato";
  if (bpm < 156) return "Allegro";
  if (bpm < 176) return "Vivace";
  if (bpm < 200) return "Presto";
  return "Prestissimo";
}

const $ = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;

export function setupMetronome(state: Saved): { stop(): void } {
  const beatsEl = $("beats");
  const bpmEl = $("bpm");
  const markingEl = $("marking");
  const fill = $("dial-fill") as unknown as SVGCircleElement;
  const knob = $("dial-knob") as unknown as SVGCircleElement;
  const range = $<HTMLInputElement>("bpm-range");
  const startBtn = $("start");
  const startLabel = $("start-label");
  let playing = false;
  let startedAt = 0;
  let flashTimer = 0;

  const settings = () => ({
    bpm: state.bpm,
    beats: state.beats,
    subdivision: state.subdivision,
    sound: state.sound,
    volume: state.volume,
  });

  function push(): void {
    save(state);
    if (playing) call("metronome_update", { settings: settings() }).catch(() => {});
  }

  // ---- tempo
  function renderTempo(): void {
    bpmEl.textContent = String(state.bpm);
    markingEl.textContent = marking(state.bpm);
    range.value = String(state.bpm);
    const frac = (state.bpm - MIN) / (MAX - MIN);
    fill.setAttribute("stroke-dasharray", `${(DIAL_SWEEP * frac).toFixed(1)} ${DIAL_CIRC}`);
    const angle = ((135 + 270 * frac) * Math.PI) / 180;
    knob.setAttribute("cx", (150 + 126 * Math.cos(angle)).toFixed(1));
    knob.setAttribute("cy", (150 + 126 * Math.sin(angle)).toFixed(1));
  }

  function setBpm(v: number): void {
    const next = Math.round(Math.min(MAX, Math.max(MIN, v)));
    if (next === state.bpm) return;
    state.bpm = next;
    renderTempo();
    push();
  }

  // Turning the dial: follow the finger around the centre, 270° covers the whole range.
  const dial = $("dial");
  let lastAngle: number | null = null;
  let carry = 0;
  const angleAt = (e: PointerEvent) => {
    const r = dial.getBoundingClientRect();
    return Math.atan2(e.clientY - (r.top + r.height / 2), e.clientX - (r.left + r.width / 2));
  };
  dial.addEventListener("pointerdown", (e) => {
    dial.setPointerCapture(e.pointerId);
    lastAngle = angleAt(e);
    carry = 0;
  });
  dial.addEventListener("pointermove", (e) => {
    if (lastAngle === null) return;
    const a = angleAt(e);
    let d = a - lastAngle;
    if (d > Math.PI) d -= 2 * Math.PI;
    if (d < -Math.PI) d += 2 * Math.PI;
    lastAngle = a;
    carry += ((d * 180) / Math.PI) * ((MAX - MIN) / 270);
    const whole = Math.trunc(carry);
    if (whole !== 0) {
      carry -= whole;
      setBpm(state.bpm + whole);
    }
  });
  const endDrag = () => (lastAngle = null);
  dial.addEventListener("pointerup", endDrag);
  dial.addEventListener("pointercancel", endDrag);
  range.addEventListener("input", () => setBpm(Number(range.value)));

  // − / + : tap for one, hold to run faster and faster
  function holdRepeat(btn: HTMLElement, step: number): void {
    let t = 0;
    let n = 0;
    const tick = () => {
      setBpm(state.bpm + step * (n > 12 ? 5 : 1));
      n++;
      t = window.setTimeout(tick, n < 4 ? 260 : 90);
    };
    const stopHold = () => {
      clearTimeout(t);
      n = 0;
    };
    btn.addEventListener("pointerdown", (e) => {
      e.preventDefault();
      tick();
    });
    btn.addEventListener("pointerup", stopHold);
    btn.addEventListener("pointerleave", stopHold);
    btn.addEventListener("pointercancel", stopHold);
    btn.addEventListener("keydown", (e) => {
      if (e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        setBpm(state.bpm + step);
      }
    });
  }
  holdRepeat($("slower"), -1);
  holdRepeat($("faster"), 1);

  const tapBtn = $("tap");
  tapBtn.addEventListener("pointerdown", async () => {
    tapBtn.classList.add("flash");
    setTimeout(() => tapBtn.classList.remove("flash"), 90);
    const bpm = await call<number | null>("tap_tempo", { at: performance.now() }).catch(() => null);
    if (bpm) setBpm(bpm);
  });

  // ---- beats
  function renderBeats(): void {
    beatsEl.classList.toggle("many", state.beats.length > 6);
    beatsEl.replaceChildren(
      ...state.beats.map((level, i) => {
        const b = document.createElement("button");
        b.className = "beat";
        b.dataset.level = level;
        b.textContent = String(i + 1);
        const label = level === "accent" ? "accented" : level === "mute" ? "muted" : "normal";
        b.setAttribute("aria-label", `Beat ${i + 1}, ${label}`);
        b.addEventListener("click", () => {
          const order: Level[] = ["accent", "normal", "mute"];
          state.beats[i] = order[(order.indexOf(state.beats[i]) + 1) % 3];
          state.meter = state.meter.endsWith("*") ? state.meter : `${state.meter}*`;
          renderBeats();
          push();
        });
        return b;
      }),
    );
  }

  on<Tick>("metronome-tick", (t) => {
    if (!playing || t.sub !== 0) return;
    const dots = beatsEl.children;
    for (let i = 0; i < dots.length; i++) dots[i].classList.toggle("now", i === t.beat);
    clearTimeout(flashTimer);
    const beatMs = 60000 / state.bpm;
    flashTimer = window.setTimeout(() => dots[t.beat]?.classList.remove("now"), Math.min(180, beatMs * 0.6));
  });

  // ---- chips
  const meterValue = $("meter-value");
  const subValue = $("sub-value");
  const soundValue = $("sound-value");
  function renderChips(): void {
    const m = state.meter.replace("*", "");
    meterValue.textContent = m.replace("/", " / ");
    subValue.textContent = SUBDIVISIONS.find((s) => s.value === state.subdivision)?.label ?? "";
    soundValue.textContent = SOUNDS.find((s) => s.value === state.sound)?.label ?? "";
  }

  $("chip-meter").addEventListener("click", () => {
    const items: Choice<string>[] = METERS.map((m) => ({ value: m.id, label: m.id, note: m.note || undefined }));
    openSheet(
      "Meter",
      choices(items, state.meter.replace("*", ""), 4, (id) => {
        const m = METERS.find((x) => x.id === id)!;
        state.meter = id;
        state.beats = [...m.beats];
        renderBeats();
        renderChips();
        push();
      }),
    );
  });
  $("chip-sub").addEventListener("click", () =>
    openSheet(
      "Subdivide",
      choices(SUBDIVISIONS, state.subdivision, 2, (v) => {
        state.subdivision = v;
        renderChips();
        push();
      }),
    ),
  );
  $("chip-sound").addEventListener("click", () =>
    openSheet(
      "Sound",
      choices(SOUNDS, state.sound, 2, (v) => {
        state.sound = v;
        renderChips();
        push();
      }),
    ),
  );

  // ---- start / stop
  async function setPlaying(on: boolean): Promise<void> {
    if (on) {
      try {
        await call("metronome_start", { settings: settings() });
      } catch (e) {
        if (String(e).includes("not running inside")) {
          // browser preview: no sound, just show the state
        } else {
          alert(`Couldn't start the sound: ${e}`);
          return;
        }
      }
    } else {
      call("metronome_stop").catch(() => {});
      for (const d of beatsEl.children) d.classList.remove("now");
    }
    if (on) startedAt = Date.now();
    playing = on;
    startBtn.classList.toggle("playing", on);
    startLabel.textContent = on ? "Stop" : "Start";
    keepAwake(on && state.keepAwake);
  }
  startBtn.addEventListener("click", async () => {
    const wasPlaying = playing;
    await setPlaying(!playing);
    // A practice session: a minute or more of clicks, stopped by the player.
    if (wasPlaying && Date.now() - startedAt >= 60_000) {
      noteGoodMoment();
      askIfDue(5);
    }
  });

  renderTempo();
  renderBeats();
  renderChips();

  return {
    stop: () => {
      if (playing) setPlaying(false);
    },
  };
}

/** Called by the settings sheet when volume changes. */
export function volumeChanged(state: Saved): void {
  save(state);
  call("metronome_update", {
    settings: { bpm: state.bpm, beats: state.beats, subdivision: state.subdivision, sound: state.sound, volume: state.volume },
  }).catch(() => {});
}
