// Settings survive restarts in localStorage (kept inside the app's own data).
export interface Saved {
  bpm: number;
  beats: Array<"accent" | "normal" | "mute">;
  meter: string;
  subdivision: number;
  sound: "woodblock" | "beep" | "click" | "cowbell";
  volume: number;
  a4: number;
  instrument: string;
  autoDetect: boolean;
  keepAwake: boolean;
  tab: "metronome" | "tuner";
}

const KEY = "beatkeeper.v1";

export const defaults: Saved = {
  bpm: 120,
  beats: ["accent", "normal", "normal", "normal"],
  meter: "4/4",
  subdivision: 1,
  sound: "woodblock",
  volume: 0.9,
  a4: 440,
  instrument: "guitar",
  autoDetect: true,
  keepAwake: true,
  tab: "metronome",
};

export function load(): Saved {
  try {
    const raw = localStorage.getItem(KEY);
    if (raw) return { ...defaults, ...JSON.parse(raw) };
  } catch {
    /* corrupted: start fresh */
  }
  return { ...defaults, beats: [...defaults.beats] };
}

let timer = 0;
export function save(s: Saved): void {
  clearTimeout(timer);
  timer = window.setTimeout(() => {
    try {
      localStorage.setItem(KEY, JSON.stringify(s));
    } catch {
      /* storage full or blocked: settings just won't persist */
    }
  }, 250);
}
