// One bottom sheet, reused for every picker.
const scrim = document.getElementById("scrim")!;
const sheet = document.getElementById("sheet")!;
const title = document.getElementById("sheet-title")!;
const body = document.getElementById("sheet-body")!;
let lastFocus: HTMLElement | null = null;

export function openSheet(heading: string, content: HTMLElement): void {
  lastFocus = document.activeElement as HTMLElement | null;
  title.textContent = heading;
  body.replaceChildren(content);
  scrim.hidden = false;
  sheet.hidden = false;
  (body.querySelector("button, input") as HTMLElement | null)?.focus({ preventScroll: true });
}

export function closeSheet(): void {
  scrim.hidden = true;
  sheet.hidden = true;
  lastFocus?.focus({ preventScroll: true });
}

export function sheetOpen(): boolean {
  return !sheet.hidden;
}

scrim.addEventListener("click", closeSheet);
document.addEventListener("keydown", (e) => {
  if (e.key === "Escape" && sheetOpen()) closeSheet();
});

export interface Choice<T> {
  value: T;
  label: string;
  note?: string;
}

/** A grid of buttons; picking one closes the sheet. */
export function choices<T>(items: Choice<T>[], current: T, cols: 2 | 4, pick: (v: T) => void): HTMLElement {
  const grid = document.createElement("div");
  grid.className = `options cols-${cols}`;
  for (const it of items) {
    const b = document.createElement("button");
    b.className = "option";
    b.setAttribute("aria-pressed", String(it.value === current));
    b.textContent = it.label;
    if (it.note) {
      const s = document.createElement("small");
      s.textContent = it.note;
      b.append(s);
    }
    b.addEventListener("click", () => {
      pick(it.value);
      closeSheet();
    });
    grid.append(b);
  }
  return grid;
}
