import { useEffect } from "react";
import { safeListen } from "../lib/tauri";

export type ConsoleAction =
  | "up"
  | "down"
  | "left"
  | "right"
  | "cross"
  | "circle"
  | "square"
  | "triangle"
  | "l1"
  | "r1"
  | "l2"
  | "r2"
  | "options"
  | "create"
  | "ps"
  | "touchpad";

export interface AnalogStickPayload {
  lx: number;
  ly: number;
  rx: number;
  ry: number;
  l2: number;
  r2: number;
}

export interface TouchDeltaPayload {
  dx: number;
  dy: number;
  active: boolean;
  clicked: boolean;
}

type ActionHandler = (action: ConsoleAction) => boolean | void;
type StickHandler = (payload: AnalogStickPayload) => void;
type TouchHandler = (payload: TouchDeltaPayload) => void;

interface LayeredHandler {
  id: number;
  priority: number;
  handler: ActionHandler;
}

class ControllerBus {
  private handlers: LayeredHandler[] = [];
  private stickListeners = new Set<StickHandler>();
  private touchListeners = new Set<TouchHandler>();
  private nextId = 1;
  private lastEmitTime: Record<string, number> = {};
  private nativeDualSenseActive = false;
  private inGameLowPower = false;

  public setNativeDualSenseActive(active: boolean) {
    this.nativeDualSenseActive = active;
  }

  public isNativeDualSenseActive(): boolean {
    return this.nativeDualSenseActive;
  }

  public setInGameLowPower(active: boolean) {
    this.inGameLowPower = active;
  }

  public isInGameLowPower(): boolean {
    return this.inGameLowPower;
  }

  public subscribe(priority: number, handler: ActionHandler): () => void {
    const entry: LayeredHandler = { id: this.nextId++, priority, handler };
    this.handlers.push(entry);
    this.handlers.sort((a, b) => b.priority - a.priority);
    return () => {
      this.handlers = this.handlers.filter((h) => h.id !== entry.id);
    };
  }

  public subscribeSticks(handler: StickHandler): () => void {
    this.stickListeners.add(handler);
    return () => {
      this.stickListeners.delete(handler);
    };
  }

  public subscribeTouch(handler: TouchHandler): () => void {
    this.touchListeners.add(handler);
    return () => {
      this.touchListeners.delete(handler);
    };
  }

  public emit(action: ConsoleAction, dedupeMs = 65) {
    const now = performance.now();
    const prev = this.lastEmitTime[action] ?? 0;
    if (now - prev < dedupeMs) return;
    this.lastEmitTime[action] = now;

    for (const item of this.handlers) {
      const consumed = item.handler(action);
      if (consumed !== false) {
        break;
      }
    }
  }

  public emitSticks(payload: AnalogStickPayload) {
    this.stickListeners.forEach((fn) => fn(payload));
  }

  public emitTouch(payload: TouchDeltaPayload) {
    this.touchListeners.forEach((fn) => fn(payload));
  }
}

export const controllerBus = new ControllerBus();

/**
 * React hook for any screen or overlay to handle DualSense / Gamepad / Keyboard actions.
 * Higher priority captures events before lower layers (e.g., VirtualKeyboard=100, Modal=80, ControlCenter=60, Screen=10).
 */
export function useConsoleInput(
  priority: number,
  active: boolean,
  handler: ActionHandler,
) {
  useEffect(() => {
    if (!active) return;
    return controllerBus.subscribe(priority, handler);
  }, [priority, active, handler]);
}

const DUALSENSE_BUTTON_MAP: Record<string, ConsoleAction> = {
  dpad_up: "up",
  dpad_down: "down",
  dpad_left: "left",
  dpad_right: "right",
  cross: "cross",
  circle: "circle",
  square: "square",
  triangle: "triangle",
  l1: "l1",
  r1: "r1",
  l2: "l2",
  r2: "r2",
  options: "options",
  create: "create",
  ps: "ps",
  touchpad: "touchpad",
};

const GAMEPAD_INDEX_MAP: Record<number, ConsoleAction> = {
  0: "cross",
  1: "circle",
  2: "square",
  3: "triangle",
  4: "l1",
  5: "r1",
  6: "l2",
  7: "r2",
  8: "create",
  9: "options",
  12: "up",
  13: "down",
  14: "left",
  15: "right",
  16: "ps",
  17: "touchpad",
};

/**
 * Starts unified listener for:
 *  1. Native Rust DualSense HID (USB + Bluetooth, PS button, touchpad, battery)
 *  2. Standard Web Gamepad API (fallback for any controller or when HID is exclusive)
 *  3. Keyboard dev/desktop convenience shortcuts
 */
export function startGlobalControllerListeners(
  onWebGamepadChanged?: (connected: boolean, name: string) => void,
): () => void {
  const cleanups: Array<() => void> = [];

  // On-demand hold-to-repeat tracker for directional nav (ZERO idle CPU timers!)
  const heldDirs = new Map<ConsoleAction, number>();
  let repeatTimer: number | null = null;

  const ensureRepeatTimer = () => {
    if (repeatTimer !== null) return;
    repeatTimer = window.setInterval(() => {
      if (heldDirs.size === 0 || controllerBus.isInGameLowPower()) {
        if (repeatTimer !== null) {
          clearInterval(repeatTimer);
          repeatTimer = null;
        }
        return;
      }
      const now = performance.now();
      for (const [dir, nextAt] of heldDirs.entries()) {
        if (now >= nextAt) {
          controllerBus.emit(dir, 40);
          heldDirs.set(dir, now + 105);
        }
      }
    }, 30);
  };

  const startDirRepeat = (dir: ConsoleAction) => {
    heldDirs.set(dir, performance.now() + 340);
    ensureRepeatTimer();
  };
  const stopDirRepeat = (dir: ConsoleAction) => {
    heldDirs.delete(dir);
    if (heldDirs.size === 0 && repeatTimer !== null) {
      clearInterval(repeatTimer);
      repeatTimer = null;
    }
  };

  // 1. Native DualSense HID events from Rust
  void safeListen<{ button: string; pressed: boolean }>("dualsense-button", (ev) => {
    const action = DUALSENSE_BUTTON_MAP[ev.button];
    if (!action) return;
    if (ev.pressed) {
      controllerBus.emit(action, 55);
      if (action === "up" || action === "down" || action === "left" || action === "right") {
        startDirRepeat(action);
      }
    } else if (action === "up" || action === "down" || action === "left" || action === "right") {
      stopDirRepeat(action);
    }
  }).then((unlisten) => cleanups.push(unlisten));

  let lastStickDirTime = 0;
  void safeListen<AnalogStickPayload>("dualsense-sticks", (ev) => {
    controllerBus.emitSticks(ev);
    const now = performance.now();
    if (now - lastStickDirTime > 175) {
      if (ev.lx < -0.62) {
        controllerBus.emit("left", 140);
        lastStickDirTime = now;
      } else if (ev.lx > 0.62) {
        controllerBus.emit("right", 140);
        lastStickDirTime = now;
      } else if (ev.ly < -0.62) {
        controllerBus.emit("up", 140);
        lastStickDirTime = now;
      } else if (ev.ly > 0.62) {
        controllerBus.emit("down", 140);
        lastStickDirTime = now;
      }
    }
  }).then((unlisten) => cleanups.push(unlisten));

  void safeListen<TouchDeltaPayload>("dualsense-touch", (ev) => {
    controllerBus.emitTouch(ev);
  }).then((unlisten) => cleanups.push(unlisten));

  // 2. Smart Web Gamepad API loop (throttles automatically in-game or when native DualSense HID is active so GPU/CPU stay at 0%!)
  const prevButtons = new Map<number, boolean>();
  let gpPsHeldSince: number | null = null;
  let gpPsLongFired = false;
  let lastGpStickTime = 0;
  let rafId = 0;
  let idleTimeoutId: number | null = null;
  let stopped = false;

  const scheduleNextPoll = (delayMs: number) => {
    if (stopped) return;
    if (delayMs > 0) {
      idleTimeoutId = window.setTimeout(() => {
        idleTimeoutId = null;
        pollGamepads();
      }, delayMs);
    } else {
      rafId = requestAnimationFrame(pollGamepads);
    }
  };

  const pollGamepads = () => {
    if (stopped) return;

    // When native DualSense HID handles input, never burn 60-240Hz rAF frames polling Web Gamepad!
    if (controllerBus.isNativeDualSenseActive()) {
      scheduleNextPoll(450);
      return;
    }

    const lowPower = controllerBus.isInGameLowPower();
    const pads = navigator.getGamepads ? navigator.getGamepads() : [];
    const pad = Array.from(pads).find((p): p is Gamepad => Boolean(p && p.connected));

    if (!pad) {
      scheduleNextPoll(lowPower ? 600 : 350);
      return;
    }

    if (lowPower) {
      // In-game low-power Web Gamepad mode: check ONLY the PS/Guide button at ~8Hz so gameplay stays stutter-free
      const btn = pad.buttons[16];
      const pressed = Boolean(btn && (btn.pressed || btn.value > 0.5));
      const wasPressed = prevButtons.get(16) ?? false;
      if (pressed) {
        if (gpPsHeldSince === null) gpPsHeldSince = performance.now();
        if (!gpPsLongFired && performance.now() - gpPsHeldSince >= 500) {
          gpPsLongFired = true;
          controllerBus.emit("ps", 55);
        }
      } else if (wasPressed) {
        gpPsHeldSince = null;
        gpPsLongFired = false;
      }
      prevButtons.set(16, pressed);
      scheduleNextPoll(125);
      return;
    }

    if (pad) {
      for (const [idxStr, action] of Object.entries(GAMEPAD_INDEX_MAP)) {
        const idx = Number(idxStr);
        const btn = pad.buttons[idx];
        const pressed = Boolean(btn && (btn.pressed || btn.value > 0.5));
        const wasPressed = prevButtons.get(idx) ?? false;

        if (action === "ps") {
          if (pressed) {
            if (gpPsHeldSince === null) gpPsHeldSince = performance.now();
            if (!gpPsLongFired && performance.now() - gpPsHeldSince >= 500) {
              gpPsLongFired = true;
              controllerBus.emit("ps", 55);
            }
          } else if (wasPressed) {
            if (!gpPsLongFired) {
              controllerBus.emit("ps", 55);
            }
            gpPsHeldSince = null;
            gpPsLongFired = false;
          }
          prevButtons.set(idx, pressed);
          continue;
        }

        if (pressed && !wasPressed) {
          controllerBus.emit(action, 55);
          if (action === "up" || action === "down" || action === "left" || action === "right") {
            startDirRepeat(action);
          }
        } else if (!pressed && wasPressed) {
          if (action === "up" || action === "down" || action === "left" || action === "right") {
            stopDirRepeat(action);
          }
        }
        prevButtons.set(idx, pressed);
      }

      const lx = Math.abs(pad.axes[0] ?? 0) > 0.16 ? (pad.axes[0] ?? 0) : 0;
      const ly = Math.abs(pad.axes[1] ?? 0) > 0.16 ? (pad.axes[1] ?? 0) : 0;
      const rx = Math.abs(pad.axes[2] ?? 0) > 0.16 ? (pad.axes[2] ?? 0) : 0;
      const ry = Math.abs(pad.axes[3] ?? 0) > 0.16 ? (pad.axes[3] ?? 0) : 0;
      const l2 = pad.buttons[6]?.value ?? 0;
      const r2 = pad.buttons[7]?.value ?? 0;

      if (lx || ly || rx || ry || l2 > 0.15 || r2 > 0.15) {
        controllerBus.emitSticks({ lx, ly, rx, ry, l2, r2 });
      }

      const now = performance.now();
      if (now - lastGpStickTime > 180) {
        if (lx < -0.62) {
          controllerBus.emit("left", 140);
          lastGpStickTime = now;
        } else if (lx > 0.62) {
          controllerBus.emit("right", 140);
          lastGpStickTime = now;
        } else if (ly < -0.62) {
          controllerBus.emit("up", 140);
          lastGpStickTime = now;
        } else if (ly > 0.62) {
          controllerBus.emit("down", 140);
          lastGpStickTime = now;
        }
      }
    }

    scheduleNextPoll(0);
  };
  scheduleNextPoll(0);

  const onGpConnect = (e: GamepadEvent) => {
    onWebGamepadChanged?.(true, e.gamepad.id);
  };
  const onGpDisconnect = () => {
    const pads = navigator.getGamepads ? navigator.getGamepads() : [];
    const still = Array.from(pads).find((p) => Boolean(p && p.connected));
    onWebGamepadChanged?.(Boolean(still), still?.id ?? "");
  };
  window.addEventListener("gamepadconnected", onGpConnect);
  window.addEventListener("gamepaddisconnected", onGpDisconnect);

  // 3. Keyboard navigation (handy on Mac/PC dev and accessibility)
  const onKeyDown = (e: KeyboardEvent) => {
    const tag = (e.target as HTMLElement | null)?.tagName;
    if (tag === "INPUT" || tag === "TEXTAREA") return;

    let action: ConsoleAction | null = null;
    switch (e.key) {
      case "ArrowUp":
      case "w":
      case "W":
        action = "up";
        break;
      case "ArrowDown":
      case "s":
      case "S":
        action = "down";
        break;
      case "ArrowLeft":
      case "a":
      case "A":
        action = "left";
        break;
      case "ArrowRight":
      case "d":
      case "D":
        action = "right";
        break;
      case "Enter":
      case " ":
        action = "cross";
        break;
      case "Escape":
      case "Backspace":
        action = "circle";
        break;
      case "x":
      case "X":
        action = "square";
        break;
      case "y":
      case "Y":
        action = "triangle";
        break;
      case "q":
      case "Q":
        action = "l1";
        break;
      case "e":
      case "E":
        action = "r1";
        break;
      case "[":
        action = "l2";
        break;
      case "]":
        action = "r2";
        break;
      case "o":
      case "O":
      case "m":
      case "M":
        action = "options";
        break;
      case "Tab":
      case "F1":
        action = "ps";
        break;
    }

    if (action) {
      e.preventDefault();
      controllerBus.emit(action, 35);
    }
  };
  window.addEventListener("keydown", onKeyDown);

  return () => {
    stopped = true;
    if (repeatTimer) clearInterval(repeatTimer);
    if (idleTimeoutId) clearTimeout(idleTimeoutId);
    cancelAnimationFrame(rafId);
    window.removeEventListener("gamepadconnected", onGpConnect);
    window.removeEventListener("gamepaddisconnected", onGpDisconnect);
    window.removeEventListener("keydown", onKeyDown);
    cleanups.forEach((fn) => fn());
  };
}
