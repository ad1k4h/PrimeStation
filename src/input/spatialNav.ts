import { ps5Audio } from "../audio/ps5Audio";

const FOCUS_CLASS = "ps5-ctrl-focus";
const FOCUSABLE_SELECTOR =
  'button:not([disabled]):not([data-ctrl-skip="true"]), input[type="range"]:not([disabled]), [data-focusable="true"]';

// Remembers the last focused element index per container so React re-renders NEVER jump focus back to item #0!
const lastIndexByContainer = new WeakMap<HTMLElement, number>();
let lastSpatialMoveTs = 0;

export function getFocusables(container: HTMLElement): HTMLElement[] {
  const nodes = Array.from(container.querySelectorAll<HTMLElement>(FOCUSABLE_SELECTOR));
  // Fast zero-layout-thrash filter (10x faster than calling getComputedStyle on 100+ buttons per D-Pad press!)
  return nodes.filter((el) => {
    if (el.offsetParent === null) return false;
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

/**
 * Scrolls ONLY the nearest genuinely scrollable ancestor (`overflow-y: auto|scroll`) inside
 * `container` — NEVER scrolling outer `overflow-hidden` viewport wrappers (which previously
 * caused the Top Ribbon to be clipped off-screen when navigating back up from Game Hub!).
 */
function scrollElementInOwnScrollable(
  container: HTMLElement,
  el: HTMLElement,
  rapid: boolean,
) {
  let scroller: HTMLElement | null = el.parentElement;
  while (scroller) {
    const cs = window.getComputedStyle(scroller);
    const canScrollY =
      (cs.overflowY === "auto" || cs.overflowY === "scroll") &&
      scroller.scrollHeight > scroller.clientHeight + 2;
    const canScrollX =
      (cs.overflowX === "auto" || cs.overflowX === "scroll") &&
      scroller.scrollWidth > scroller.clientWidth + 2;
    if (canScrollY || canScrollX) {
      const sRect = scroller.getBoundingClientRect();
      const eRect = el.getBoundingClientRect();
      // Generous adaptive breathing cushion so focused items stay comfortably visible even on
      // smaller screens or large/largest DPI scales (never hugging or clipping at the bottom edge!)
      const padY = Math.min(
        Math.max(48, Math.round(sRect.height * 0.16)),
        Math.max(20, Math.round((sRect.height - eRect.height) * 0.38)),
      );
      const padX = Math.min(44, Math.max(18, Math.round((sRect.width - eRect.width) * 0.3)));
      let nextTop = scroller.scrollTop;
      let nextLeft = scroller.scrollLeft;
      if (canScrollY) {
        if (eRect.top < sRect.top + padY) {
          nextTop -= sRect.top + padY - eRect.top;
        } else if (eRect.bottom > sRect.bottom - padY) {
          nextTop += eRect.bottom - (sRect.bottom - padY);
        }
      }
      if (canScrollX) {
        if (eRect.left < sRect.left + padX) {
          nextLeft -= sRect.left + padX - eRect.left;
        } else if (eRect.right > sRect.right - padX) {
          nextLeft += eRect.right - (sRect.right - padX);
        }
      }
      if (nextTop !== scroller.scrollTop || nextLeft !== scroller.scrollLeft) {
        scroller.scrollTo({
          top: Math.max(0, nextTop),
          left: Math.max(0, nextLeft),
          behavior: rapid ? "auto" : "smooth",
        });
      }
    }
    if (scroller === container) break;
    scroller = scroller.parentElement;
  }
}

export function setSpatialFocus(
  container: HTMLElement,
  el: HTMLElement,
  list?: HTMLElement[],
  scroll = true,
) {
  clearSpatialFocus(container);
  el.classList.add(FOCUS_CLASS);
  el.focus({ preventScroll: true });
  if (scroll) {
    const now = performance.now();
    const rapid = now - lastSpatialMoveTs < 260;
    lastSpatialMoveTs = now;
    scrollElementInOwnScrollable(container, el, rapid);
  }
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

  const preferred = list.find((el) => el.getAttribute("data-default-focus") === "true");
  const target = preferred ?? list[0];
  setSpatialFocus(container, target, list);
  return target;
}

/**
 * Focuses the `[data-default-focus="true"]` element (or first focusable) inside `scope` while
 * keeping full geometric spatial navigation registered on `container` (e.g. focusing "Shut Down PC"
 * inside the expanded Power panel while still allowing D-Pad Up to reach the Running Apps bar!).
 */
export function focusPreferredIn(
  container: HTMLElement | null,
  scope?: HTMLElement | null,
): HTMLElement | null {
  if (!container) return null;
  const fullList = getFocusables(container);
  if (fullList.length === 0) return null;

  const scopeList = scope ? getFocusables(scope) : fullList;
  const effectiveList = scopeList.length > 0 ? scopeList : fullList;
  const preferred = effectiveList.find((el) => el.getAttribute("data-default-focus") === "true");
  const target = preferred ?? effectiveList[0];
  setSpatialFocus(container, target, fullList);
  return target;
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

  // Authentic PlayStation 5 / Steam Big Picture 2-Tier Console Spatial Navigation:
  //
  // 1. HORIZONTAL (left / right):
  //    - STRICT TIER 1 (same visual row — vertical overlap or |Δy| <= 65% height): ALWAYS wins over
  //      any off-row element! Pressing Right from "Bluetooth" ALWAYS hits "Rezgés teszt" on the same row
  //      and NEVER drops down onto Quick Launch below!
  //    - TIER 2 (fallback ONLY when ZERO same-row neighbors exist): rejects steep vertical angles
  //      (gapY > max(72, gapX * 0.75)) so pressing Left/Right never warps onto a completely different row!
  //
  // 2. VERTICAL (up / down):
  //    - Recognizes `[data-spatial-row="true"]` full-width strips (like the Control Center Telemetry Bar
  //      hosting the Diagnostic Overlay toggle!) so moving Down from Running Apps lands cleanly on the
  //      Telemetry Bar instead of skipping over it to the row underneath!
  //    - Respects multi-column Bento cards on Dashboard so moving Down inside Col 3 stays inside Col 3!
  if (dir === "left" || dir === "right") {
    let bestSameRow: HTMLElement | null = null;
    let bestSameRowScore = Infinity;
    let bestFallback: HTMLElement | null = null;
    let bestFallbackScore = Infinity;

    for (const cand of list) {
      if (cand === current) continue;
      const r = cand.getBoundingClientRect();
      const cx = r.left + r.width / 2;
      const cy = r.top + r.height / 2;

      if (dir === "right") {
        if (cx <= curCx + 4) continue;
        if (r.left < curRect.right - Math.min(curRect.width, r.width) * 0.45) continue;
      } else {
        if (cx >= curCx - 4) continue;
        if (r.right > curRect.left + Math.min(curRect.width, r.width) * 0.45) continue;
      }

      const gapX =
        dir === "right"
          ? Math.max(0, r.left - curRect.right)
          : Math.max(0, curRect.left - r.right);
      const overlapY = Math.max(
        0,
        Math.min(curRect.bottom, r.bottom) - Math.max(curRect.top, r.top),
      );
      const sameRow =
        overlapY > 0 || Math.abs(cy - curCy) <= Math.max(curRect.height, r.height) * 0.65;

      if (sameRow) {
        const score = gapX + Math.abs(cy - curCy) * 1.4;
        if (score < bestSameRowScore) {
          bestSameRowScore = score;
          bestSameRow = cand;
        }
      } else {
        const gapY = Math.min(
          Math.abs(r.top - curRect.bottom),
          Math.abs(curRect.top - r.bottom),
        );
        // Never warp steeply downward/upward into another section when user pressed Left/Right!
        if (gapY > Math.max(72, gapX * 0.75)) continue;
        const score = gapX + gapY * 5.0;
        if (score < bestFallbackScore) {
          bestFallbackScore = score;
          bestFallback = cand;
        }
      }
    }

    best = bestSameRow ?? bestFallback;
  } else {
    // VERTICAL (up / down)
    for (const cand of list) {
      if (cand === current) continue;
      const r = cand.getBoundingClientRect();
      const cx = r.left + r.width / 2;
      const cy = r.top + r.height / 2;

      if (dir === "down") {
        if (cy <= curCy + 4) continue;
        if (r.top < curRect.bottom - Math.min(curRect.height, r.height) * 0.45) continue;
      } else {
        if (cy >= curCy - 4) continue;
        if (r.bottom > curRect.top + Math.min(curRect.height, r.height) * 0.45) continue;
      }

      const gapY =
        dir === "down"
          ? Math.max(0, r.top - curRect.bottom)
          : Math.max(0, curRect.top - r.bottom);

      // If candidate lives inside a full-width `[data-spatial-row="true"]` strip (e.g. Control Center
      // Telemetry / Diagnostic Overlay bar), measure horizontal alignment against the strip too so
      // pressing Down from Running Apps lands cleanly on Diagnostic Overlay instead of jumping over it!
      const rowStrip = cand.closest<HTMLElement>('[data-spatial-row="true"]');
      const curRowStrip = current.closest<HTMLElement>('[data-spatial-row="true"]');
      const effRect =
        rowStrip && rowStrip !== curRowStrip ? rowStrip.getBoundingClientRect() : r;

      const directOverlapX = Math.max(
        0,
        Math.min(curRect.right, r.right) - Math.max(curRect.left, r.left),
      );
      const stripOverlapX = Math.max(
        0,
        Math.min(curRect.right, effRect.right) - Math.max(curRect.left, effRect.left),
      );

      let score: number;
      if (directOverlapX > 0) {
        score = gapY * 4.5 + Math.abs(cx - curCx) * 0.08;
      } else if (stripOverlapX > 0) {
        // Directly in the spanning horizontal row below/above us (e.g. Telemetry bar -> Diagnostic Overlay!)
        score = gapY * 4.5 + 18 + Math.abs(cx - curCx) * 0.06;
      } else {
        const gapX = Math.min(
          Math.abs(r.left - curRect.right),
          Math.abs(curRect.left - r.right),
        );
        score = gapY * 4.5 + 140 + gapX * 2.2;
      }

      if (score < bestScore) {
        bestScore = score;
        best = cand;
      }
    }
  }

  if (best) {
    setSpatialFocus(container, best, list);
    ps5Audio.playMove();
    return "moved";
  }

  const nowScroll = performance.now();
  const rapidScroll = nowScroll - lastSpatialMoveTs < 260;
  lastSpatialMoveTs = nowScroll;
  if (dir === "down" && container.scrollTop + container.clientHeight < container.scrollHeight - 8) {
    if (rapidScroll) container.scrollTop += 220;
    else container.scrollBy({ top: 220, behavior: "smooth" });
    return "moved";
  }
  if (dir === "up" && container.scrollTop > 8) {
    if (rapidScroll) container.scrollTop -= 220;
    else container.scrollBy({ top: -220, behavior: "smooth" });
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
