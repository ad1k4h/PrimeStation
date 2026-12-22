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
  private inGameInputLocked = false;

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

  public setInGameInputLocked(locked: boolean) {
    this.inGameInputLocked = locked;
  }

  public isInGameInputLocked(): boolean {
    return this.inGameInputLocked;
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

  // Single-direction Steam Big Picture-style hold-to-repeat (ZERO stuck repeats, clears on blur/disconnect!)
  type DirAction = "up" | "down" | "left" | "right";
  let activeRepeatDir: DirAction | null = null;
  let nextRepeatAt = 0;
  let repeatTimer: number | null = null;

  const clearAllRepeats = () => {
    activeRepeatDir = null;
    nextRepeatAt = 0;
    if (repeatTimer !== null) {
      clearInterval(repeatTimer);
      repeatTimer = null;
    }
  };

  const ensureRepeatTimer = () => {
    if (repeatTimer !== null) return;
    repeatTimer = window.setInterval(() => {
      if (!activeRepeatDir || controllerBus.isInGameLowPower() || controllerBus.isInGameInputLocked()) {
        clearAllRepeats();
        return;
      }
      const now = performance.now();
      if (now >= nextRepeatAt) {
        controllerBus.emit(activeRepeatDir, 22);
        nextRepeatAt = now + 82;
      }
    }, 16);
  };

  const startDirRepeat = (dir: DirAction) => {
    activeRepeatDir = dir;
    nextRepeatAt = performance.now() + 260;
    ensureRepeatTimer();
  };

  const stopDirRepeat = (dir: DirAction) => {
    if (activeRepeatDir === dir) {
      clearAllRepeats();
    }
  };

  // Steam Big Picture-style dominant-axis hysteresis Left Stick -> 4-way navigation
  // Engage >= 0.62, release <= 0.36: instant 0ms first step on flick, 380ms hold delay, 120ms smooth repeat!
  let stickNavDir: DirAction | null = null;
  let stickNavNextAt = 0;

  const processLeftStickNav = (lx: number, ly: number) => {
    const absX = Math.abs(lx);
    const absY = Math.abs(ly);
    const mag = Math.max(absX, absY);

    if (mag < 0.34) {
      stickNavDir = null;
      return;
    }

    let desired: DirAction | null = stickNavDir;
    if (mag >= 0.58) {
      if (absX >= absY) {
        desired = lx < 0 ? "left" : "right";
      } else {
        desired = ly < 0 ? "up" : "down";
      }
    }

    if (!desired) return;
    const now = performance.now();
    if (desired !== stickNavDir) {
      stickNavDir = desired;
      stickNavNextAt = now + 275;
      controllerBus.emit(desired, 22);
    } else if (now >= stickNavNextAt) {
      stickNavNextAt = now + 90;
      controllerBus.emit(desired, 22);
    }
  };

  const onWindowBlur = () => {
    clearAllRepeats();
    stickNavDir = null;
  };
  const onVisChange = () => {
    if (document.hidden) {
      clearAllRepeats();
      stickNavDir = null;
    }
  };
  window.addEventListener("blur", onWindowBlur);
  document.addEventListener("visibilitychange", onVisChange);

  // 1. Native DualSense / DualShock HID events from Rust (async, zero-lag Bluetooth & USB)
  void safeListen<{ button: string; pressed: boolean }>("dualsense-button", (ev) => {
    if (controllerBus.isInGameInputLocked()) return;
    const action = DUALSENSE_BUTTON_MAP[ev.button];
    if (!action) return;
    const isDir = action === "up" || action === "down" || action === "left" || action === "right";
    if (ev.pressed) {
      controllerBus.emit(action, 22);
      if (isDir) startDirRepeat(action);
    } else if (isDir) {
      stopDirRepeat(action);
    }
  }).then((unlisten) => cleanups.push(unlisten));

  void safeListen<AnalogStickPayload>("dualsense-sticks", (ev) => {
    if (controllerBus.isInGameInputLocked()) return;
    controllerBus.emitSticks(ev);
    processLeftStickNav(ev.lx, ev.ly);
  }).then((unlisten) => cleanups.push(unlisten));

  void safeListen<TouchDeltaPayload>("dualsense-touch", (ev) => {
    if (controllerBus.isInGameInputLocked()) return;
    controllerBus.emitTouch(ev);
  }).then((unlisten) => cleanups.push(unlisten));

  // 2. Smart Web Gamepad API loop (ONLY for non-Sony / non-HID gamepads; never double-fires with native DualSense HID!)
  const prevButtons = new Map<number, boolean>();
  let gpPsHeldSince: number | null = null;
  let gpPsLongFired = false;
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

  const isSonyGamepadId = (id: string) => {
    const lower = id.toLowerCase();
    return (
      lower.includes("054c") ||
      lower.includes("dualsense") ||
      lower.includes("dualshock") ||
      lower.includes("wireless controller")
    );
  };

  const pollGamepads = () => {
    if (stopped) return;

    // When native DualSense/DS4 HID is active, NEVER poll Web Gamepad at 60–240Hz or double-fire events!
    if (controllerBus.isNativeDualSenseActive()) {
      scheduleNextPoll(450);
      return;
    }

    const lowPower = controllerBus.isInGameLowPower() || controllerBus.isInGameInputLocked();
    const pads = navigator.getGamepads ? navigator.getGamepads() : [];
    const pad = Array.from(pads).find((p): p is Gamepad => Boolean(p && p.connected));

    if (!pad) {
      scheduleNextPoll(lowPower ? 600 : 350);
      return;
    }

    if (lowPower) {
      // In-game low-power Web Gamepad mode: check ONLY PS/Guide button at ~8Hz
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

    // If a Sony controller appears in Web Gamepad API while HID is initializing, still avoid duplicate stick drift
    const deadzone = isSonyGamepadId(pad.id) ? 0.22 : 0.2;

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

      const isDir = action === "up" || action === "down" || action === "left" || action === "right";
      if (pressed && !wasPressed) {
        controllerBus.emit(action, 22);
        if (isDir) startDirRepeat(action);
      } else if (!pressed && wasPressed) {
        if (isDir) stopDirRepeat(action);
      }
      prevButtons.set(idx, pressed);
    }

    const lx = Math.abs(pad.axes[0] ?? 0) > deadzone ? (pad.axes[0] ?? 0) : 0;
    const ly = Math.abs(pad.axes[1] ?? 0) > deadzone ? (pad.axes[1] ?? 0) : 0;
    const rx = Math.abs(pad.axes[2] ?? 0) > deadzone ? (pad.axes[2] ?? 0) : 0;
    const ry = Math.abs(pad.axes[3] ?? 0) > deadzone ? (pad.axes[3] ?? 0) : 0;
    const l2 = (pad.buttons[6]?.value ?? 0) > 0.18 ? (pad.buttons[6]?.value ?? 0) : 0;
    const r2 = (pad.buttons[7]?.value ?? 0) > 0.18 ? (pad.buttons[7]?.value ?? 0) : 0;

    if (lx || ly || rx || ry || l2 || r2) {
      controllerBus.emitSticks({ lx, ly, rx, ry, l2, r2 });
    }
    processLeftStickNav(lx, ly);

    scheduleNextPoll(0);
  };
  scheduleNextPoll(0);

  const onGpConnect = (e: GamepadEvent) => {
    onWebGamepadChanged?.(true, e.gamepad.id);
  };
  const onGpDisconnect = () => {
    clearAllRepeats();
    stickNavDir = null;
    const pads = navigator.getGamepads ? navigator.getGamepads() : [];
    const still = Array.from(pads).find((p) => Boolean(p && p.connected));
    onWebGamepadChanged?.(Boolean(still), still?.id ?? "");
  };
  window.addEventListener("gamepadconnected", onGpConnect);
  window.addEventListener("gamepaddisconnected", onGpDisconnect);

  // 3. Keyboard navigation (handy on Mac/PC dev and accessibility; strictly locked while a game runs!)
  const onKeyDown = (e: KeyboardEvent) => {
    const tag = (e.target as HTMLElement | null)?.tagName;
    if (tag === "INPUT" || tag === "TEXTAREA") return;
    if (controllerBus.isInGameInputLocked()) {
      if (e.key === "F1") {
        e.preventDefault();
        controllerBus.emit("ps", 55);
      }
      return;
    }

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
    clearAllRepeats();
    if (idleTimeoutId) clearTimeout(idleTimeoutId);
    cancelAnimationFrame(rafId);
    window.removeEventListener("blur", onWindowBlur);
    document.removeEventListener("visibilitychange", onVisChange);
    window.removeEventListener("gamepadconnected", onGpConnect);
    window.removeEventListener("gamepaddisconnected", onGpDisconnect);
    window.removeEventListener("keydown", onKeyDown);
    cleanups.forEach((fn) => fn());
  };
}
