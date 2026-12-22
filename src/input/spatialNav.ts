import { ps5Audio } from "../audio/ps5Audio";

const FOCUS_CLASS = "ps5-ctrl-focus";
const FOCUSABLE_SELECTOR =
  'button:not([disabled]):not([data-ctrl-skip="true"]), input[type="range"]:not([disabled]), [data-focusable="true"]';

// Remembers the last focused element index per container so React re-renders NEVER jump focus back to item #0!
const lastIndexByContainer = new WeakMap<HTMLElement, number>();

export function getFocusables(container: HTMLElement): HTMLElement[] {
  const nodes = Array.from(container.querySelectorAll<HTMLElement>(FOCUSABLE_SELECTOR));
  return nodes.filter((el) => {
    const style = window.getComputedStyle(el);
    if (style.display === "none" || style.visibility === "hidden" || style.opacity === "0") {
      return false;
    }
    const r = el.getBoundingClientRect();
    return r.width > 4 && r.height > 4;
  });
}

export function clearSpatialFocus(root?: HTMLElement | null) {
  const target = root ?? document.body;
  target.querySelectorAll(`.${FOCUS_CLASS}`).forEach((el) => el.classList.remove(FOCUS_CLASS));
}

export function resetSpatialMemory(container: HTMLElement | null) {
  if (!container) return;
  lastIndexByContainer.delete(container);
  clearSpatialFocus(container);
}

export function setSpatialFocus(container: HTMLElement, el: HTMLElement, list?: HTMLElement[]) {
  clearSpatialFocus(container);
  el.classList.add(FOCUS_CLASS);
  el.focus({ preventScroll: true });
  el.scrollIntoView({ behavior: "smooth", block: "nearest", inline: "nearest" });
  const items = list ?? getFocusables(container);
  const idx = items.indexOf(el);
  if (idx >= 0) {
    lastIndexByContainer.set(container, idx);
  }
}

export function focusFirstIn(container: HTMLElement | null, preferRemembered = false): HTMLElement | null {
  if (!container) return null;
  const list = getFocusables(container);
  if (list.length === 0) return null;

  const existing = container.querySelector<HTMLElement>(`.${FOCUS_CLASS}`);
  if (existing && list.includes(existing)) {
    existing.focus({ preventScroll: true });
    const idx = list.indexOf(existing);
    if (idx >= 0) lastIndexByContainer.set(container, idx);
    return existing;
  }

  if (preferRemembered) {
    const remembered = lastIndexByContainer.get(container);
    if (remembered !== undefined) {
      const clamped = Math.max(0, Math.min(remembered, list.length - 1));
      setSpatialFocus(container, list[clamped], list);
      return list[clamped];
    }
  }

  setSpatialFocus(container, list[0], list);
  return list[0];
}

export function getCurrentSpatialFocus(container: HTMLElement | null): HTMLElement | null {
  if (!container) return null;
  return container.querySelector<HTMLElement>(`.${FOCUS_CLASS}`);
}

/**
 * Triggers React-controlled value change on `<input type="range">` when adjusted via D-Pad/Stick.
 */
function stepRangeInput(input: HTMLInputElement, deltaSteps: number): boolean {
  const min = parseFloat(input.min || "0");
  const max = parseFloat(input.max || "100");
  const cur = parseFloat(input.value || "0");
  const step = Math.max(1, parseFloat(input.step || "1") * 5);
  const next = Math.max(min, Math.min(max, cur + deltaSteps * step));
  if (next === cur) return false;

  const nativeSetter = Object.getOwnPropertyDescriptor(
    window.HTMLInputElement.prototype,
    "value",
  )?.set;
  nativeSetter?.call(input, String(next));
  input.dispatchEvent(new Event("input", { bubbles: true }));
  input.dispatchEvent(new Event("change", { bubbles: true }));
  return true;
}

/**
 * Authentic PS5 geometric spatial focus movement inside any container.
 * Returns "moved" when focus advanced or scrolled, or "edge" when the user hit the boundary.
 */
export function moveSpatialFocus(
  container: HTMLElement | null,
  dir: "up" | "down" | "left" | "right",
): "moved" | "edge" {
  if (!container) return "edge";
  const list = getFocusables(container);
  if (list.length === 0) return "edge";

  let current = container.querySelector<HTMLElement>(`.${FOCUS_CLASS}`);
  if (!current || !list.includes(current)) {
    // Restore remembered index instead of jumping blindly back to index 0!
    const remembered = lastIndexByContainer.get(container);
    if (remembered !== undefined) {
      const clamped = Math.max(0, Math.min(remembered, list.length - 1));
      current = list[clamped];
      current.classList.add(FOCUS_CLASS);
    } else {
      setSpatialFocus(container, list[0], list);
      ps5Audio.playMove();
      return "moved";
    }
  }

  // If focused on a range slider, Left/Right smoothly slides the value!
  if (current.tagName === "INPUT" && (current as HTMLInputElement).type === "range") {
    if (dir === "left" || dir === "right") {
      const changed = stepRangeInput(current as HTMLInputElement, dir === "right" ? 1 : -1);
      if (changed) {
        ps5Audio.playMove();
        return "moved";
      }
      return dir === "left" ? "edge" : "moved";
    }
  }

  const curRect = current.getBoundingClientRect();
  const curCx = curRect.left + curRect.width / 2;
  const curCy = curRect.top + curRect.height / 2;

  let best: HTMLElement | null = null;
  let bestScore = Infinity;

  for (const cand of list) {
    if (cand === current) continue;
    const r = cand.getBoundingClientRect();
    const cx = r.left + r.width / 2;
    const cy = r.top + r.height / 2;
    const dx = cx - curCx;
    const dy = cy - curCy;

    let primary = 0;
    let secondary = 0;

    if (dir === "down") {
      if (cy <= curCy + 6) continue;
      if (r.top < curRect.bottom - Math.min(curRect.height, r.height) * 0.55) continue;
      primary = dy;
      secondary = Math.abs(dx);
    } else if (dir === "up") {
      if (cy >= curCy - 6) continue;
      if (r.bottom > curRect.top + Math.min(curRect.height, r.height) * 0.55) continue;
      primary = -dy;
      secondary = Math.abs(dx);
    } else if (dir === "right") {
      if (cx <= curCx + 6) continue;
      if (r.left < curRect.right - Math.min(curRect.width, r.width) * 0.55) continue;
      primary = dx;
      secondary = Math.abs(dy);
    } else {
      if (cx >= curCx - 6) continue;
      if (r.right > curRect.left + Math.min(curRect.width, r.width) * 0.55) continue;
      primary = -dx;
      secondary = Math.abs(dy);
    }

    const score = primary + secondary * 2.35;
    if (score < bestScore) {
      bestScore = score;
      best = cand;
    }
  }

  if (best) {
    setSpatialFocus(container, best, list);
    ps5Audio.playMove();
    return "moved";
  }

  if (dir === "down" && container.scrollTop + container.clientHeight < container.scrollHeight - 8) {
    container.scrollBy({ top: 220, behavior: "smooth" });
    return "moved";
  }
  if (dir === "up" && container.scrollTop > 8) {
    container.scrollBy({ top: -220, behavior: "smooth" });
    return "moved";
  }

  return "edge";
}

export function activateSpatialFocus(container: HTMLElement | null): boolean {
  if (!container) return false;
  const list = getFocusables(container);
  let current = container.querySelector<HTMLElement>(`.${FOCUS_CLASS}`);
  if (!current || !list.includes(current)) {
    const remembered = lastIndexByContainer.get(container);
    if (remembered !== undefined && list.length > 0) {
      current = list[Math.max(0, Math.min(remembered, list.length - 1))];
    } else {
      current = list[0] ?? null;
    }
  }
  if (!current) return false;

  const idx = list.indexOf(current);
  if (idx >= 0) {
    lastIndexByContainer.set(container, idx);
  }

  if (current.tagName === "INPUT" && (current as HTMLInputElement).type === "range") {
    return true;
  }

  current.click();

  // After React updates from the click, re-apply focus ring at the exact same element/index so focus stays put!
  window.requestAnimationFrame(() => {
    if (!container.isConnected) return;
    if (current && container.contains(current)) {
      current.classList.add(FOCUS_CLASS);
      current.focus({ preventScroll: true });
    } else {
      const nextList = getFocusables(container);
      const savedIdx = lastIndexByContainer.get(container);
      if (savedIdx !== undefined && nextList.length > 0) {
        const clamped = Math.max(0, Math.min(savedIdx, nextList.length - 1));
        setSpatialFocus(container, nextList[clamped], nextList);
      }
    }
  });
  return true;
}
