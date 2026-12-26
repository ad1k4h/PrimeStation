import { useEffect } from "react";
import { api, isTauriRuntime, safeListen } from "../lib/tauri";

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
  sentMs?: number;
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

export const DEFAULT_MOUSE_MODE_COMBO: string[] = ["dpad_down", "touchpad", "r2"];
export const DEFAULT_MOUSE_MODE_HOLD_SECONDS = 3;

export const MOUSE_MODE_BUTTON_OPTIONS: Array<{
  id: string;
  labelEn: string;
  labelHu: string;
  gamepadIdx: number;
}> = [
  { id: "dpad_down", labelEn: "D-Pad Down", labelHu: "D-Pad Le", gamepadIdx: 13 },
  { id: "dpad_up", labelEn: "D-Pad Up", labelHu: "D-Pad Fel", gamepadIdx: 12 },
  { id: "dpad_left", labelEn: "D-Pad Left", labelHu: "D-Pad Bal", gamepadIdx: 14 },
  { id: "dpad_right", labelEn: "D-Pad Right", labelHu: "D-Pad Jobb", gamepadIdx: 15 },
  { id: "touchpad", labelEn: "Touchpad", labelHu: "Touchpad", gamepadIdx: 17 },
  { id: "r2", labelEn: "R2 (Right Trigger)", labelHu: "R2 (Jobb ravasz)", gamepadIdx: 7 },
  { id: "l2", labelEn: "L2 (Left Trigger)", labelHu: "L2 (Bal ravasz)", gamepadIdx: 6 },
  { id: "l1", labelEn: "L1", labelHu: "L1", gamepadIdx: 4 },
  { id: "r1", labelEn: "R1", labelHu: "R1", gamepadIdx: 5 },
  { id: "l3", labelEn: "L3", labelHu: "L3", gamepadIdx: 10 },
  { id: "r3", labelEn: "R3", labelHu: "R3", gamepadIdx: 11 },
  { id: "options", labelEn: "Options", labelHu: "Options", gamepadIdx: 9 },
  { id: "create", labelEn: "Create / Share", labelHu: "Create / Share", gamepadIdx: 8 },
  { id: "cross", labelEn: "✕", labelHu: "✕", gamepadIdx: 0 },
  { id: "circle", labelEn: "○", labelHu: "○", gamepadIdx: 1 },
  { id: "square", labelEn: "□", labelHu: "□", gamepadIdx: 2 },
  { id: "triangle", labelEn: "△", labelHu: "△", gamepadIdx: 3 },
];

export const MOUSE_MODE_PRESETS: Array<{
  id: string;
  nameEn: string;
  nameHu: string;
  combo: string[];
  holdSeconds: number;
}> = [
  {
    id: "game_safe",
    nameEn: "Game-Safe (Default)",
    nameHu: "Játék-biztos (Alapértelmezett)",
    combo: ["dpad_down", "touchpad", "r2"],
    holdSeconds: 3,
  },
  {
    id: "shoulders_touchpad",
    nameEn: "L1 + R1 + Touchpad",
    nameHu: "L1 + R1 + Touchpad",
    combo: ["l1", "r1", "touchpad"],
    holdSeconds: 2.5,
  },
  {
    id: "dual_sticks",
    nameEn: "L3 + R3",
    nameHu: "L3 + R3",
    combo: ["l3", "r3"],
    holdSeconds: 2,
  },
  {
    id: "classic_touchpad",
    nameEn: "Touchpad Only",
    nameHu: "Csak Touchpad",
    combo: ["touchpad"],
    holdSeconds: 3,
  },
];

export function formatMouseModeCombo(
  combo: string[] | undefined,
  lang: "en" | "hu" | string,
  glyphFamily: "playstation" | "xbox" = "playstation",
): string {
  const list = combo ?? DEFAULT_MOUSE_MODE_COMBO;
  const isHu = lang === "hu";
  const isXbox = glyphFamily === "xbox";
  if (list.length === 0) return isHu ? "Kikapcsolva" : "Disabled";
  return list
    .map((tok) => {
      if (isXbox) {
        if (tok === "touchpad" || tok === "create") return "View";
        if (tok === "options") return "Menu";
        if (tok === "r2") return "RT";
        if (tok === "l2") return "LT";
        if (tok === "l1") return "LB";
        if (tok === "r1") return "RB";
        if (tok === "l3") return "LS";
        if (tok === "r3") return "RS";
        if (tok === "cross") return "A";
        if (tok === "circle") return "B";
        if (tok === "square") return "X";
        if (tok === "triangle") return "Y";
      }
      const opt = MOUSE_MODE_BUTTON_OPTIONS.find((o) => o.id === tok);
      if (!opt) return tok;
      if (tok === "r2") return "R2";
      if (tok === "l2") return "L2";
      if (tok === "create") return "Create";
      return isHu ? opt.labelHu : opt.labelEn;
    })
    .join(" + ");
}

export function formatHoldSeconds(secs: number | undefined, lang: "en" | "hu" | string): string {
  const v = typeof secs === "number" && Number.isFinite(secs) ? secs : DEFAULT_MOUSE_MODE_HOLD_SECONDS;
  const clean = Math.abs(v - Math.round(v)) < 0.05 ? String(Math.round(v)) : v.toFixed(1);
  return lang === "hu" ? `${clean} mp` : `${clean}s`;
}

class ControllerBus {
  private handlers: LayeredHandler[] = [];
  private stickListeners = new Set<StickHandler>();
  private touchListeners = new Set<TouchHandler>();
  private nextId = 1;
  private lastEmitTime: Record<string, number> = {};
  private lastNavTime = 0;
  private nativeDualSenseActive = false;
  private inGameLowPower = false;
  private inGameInputLocked = false;
  private mouseModeCombo: string[] = [...DEFAULT_MOUSE_MODE_COMBO];
  private mouseModeHoldMs = DEFAULT_MOUSE_MODE_HOLD_SECONDS * 1000;

  public setMouseModeShortcut(combo: string[] | undefined, holdSeconds: number | undefined) {
    this.mouseModeCombo = combo ? [...combo] : [...DEFAULT_MOUSE_MODE_COMBO];
    const s =
      typeof holdSeconds === "number" && Number.isFinite(holdSeconds)
        ? Math.min(10, Math.max(0.5, holdSeconds))
        : DEFAULT_MOUSE_MODE_HOLD_SECONDS;
    this.mouseModeHoldMs = Math.round(s * 1000);
  }

  public getMouseModeShortcut(): { combo: string[]; holdMs: number } {
    return { combo: this.mouseModeCombo, holdMs: this.mouseModeHoldMs };
  }

  public getLastNavTime(): number {
    return this.lastNavTime;
  }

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
    if (action === "up" || action === "down" || action === "left" || action === "right") {
      this.lastNavTime = now;
    }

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
  type DirAction = "up" | "down" | "left" | "right";

  // 1. Native DualSense / DualShock HID realtime actions from Rust:
  // - ZERO JS setInterval repeat timers!
  // - 85ms staleness guard drops any delayed WebView2 IPC event!
  // - 1-per-frame directional coalescing + instant "dualsense-nav-stop" cancel guarantees
  //   stopping on the EXACT frame you lift your thumb (<16ms) — ZERO runaway scrolling possible!
  let pendingDir: DirAction | null = null;
  let pendingDirRaf = 0;
  let lastDirDispatchAt = 0;

  const cancelPendingDir = () => {
    pendingDir = null;
    if (pendingDirRaf) {
      cancelAnimationFrame(pendingDirRaf);
      pendingDirRaf = 0;
    }
  };

  void safeListen<boolean>("dualsense-nav-stop", () => {
    cancelPendingDir();
  }).then((unlisten) => cleanups.push(unlisten));

  void safeListen<{ action: string; sentMs?: number }>("dualsense-action", (ev) => {
    if (controllerBus.isInGameInputLocked()) {
      cancelPendingDir();
      return;
    }
    if (ev.sentMs && Date.now() - ev.sentMs > 85) return;
    const mapped = (DUALSENSE_BUTTON_MAP[ev.action] ?? ev.action) as ConsoleAction;
    if (!mapped) return;

    if (mapped === "up" || mapped === "down" || mapped === "left" || mapped === "right") {
      const now = performance.now();
      if (now - lastDirDispatchAt >= 14 && !pendingDirRaf) {
        lastDirDispatchAt = now;
        controllerBus.emit(mapped, 16);
      } else {
        // Coalesce back-to-back directional bursts into at most 1 step on the very next animation frame
        pendingDir = mapped;
        if (!pendingDirRaf) {
          pendingDirRaf = requestAnimationFrame(() => {
            pendingDirRaf = 0;
            const d = pendingDir;
            pendingDir = null;
            if (d && !controllerBus.isInGameInputLocked()) {
              lastDirDispatchAt = performance.now();
              controllerBus.emit(d, 16);
            }
          });
        }
      }
      return;
    }

    controllerBus.emit(mapped, 18);
  }).then((unlisten) => cleanups.push(unlisten));

  void safeListen<AnalogStickPayload>("dualsense-sticks", (ev) => {
    if (controllerBus.isInGameInputLocked()) return;
    if (ev.sentMs && Date.now() - ev.sentMs > 75) return;
    controllerBus.emitSticks(ev);
  }).then((unlisten) => cleanups.push(unlisten));

  void safeListen<TouchDeltaPayload>("dualsense-touch", (ev) => {
    if (controllerBus.isInGameInputLocked()) return;
    controllerBus.emitTouch(ev);
  }).then((unlisten) => cleanups.push(unlisten));

  // 2. Web Gamepad API fallback (ONLY when native Sony HID is NOT active; ZERO setInterval timers —
  // repeat is evaluated directly against the live pad.buttons/axes snapshot on every frame!)
  const prevButtons = new Map<number, boolean>();
  let gpActiveDir: DirAction | null = null;
  let gpPrevStickDir: DirAction | null = null;
  let gpNextRepeatAt = 0;
  let gpPsHeldSince: number | null = null;
  let gpPsLongFired = false;
  let gpTpHeldSince: number | null = null;
  let gpTpLongFired = false;
  let gpForcedMouse = false;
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

    // When native DualSense/DS4/Xbox HID is active, NEVER poll Web Gamepad or double-fire events!
    if (controllerBus.isNativeDualSenseActive()) {
      gpActiveDir = null;
      gpPrevStickDir = null;
      scheduleNextPoll(controllerBus.isInGameInputLocked() ? 2000 : 500);
      return;
    }

    const lowPower = controllerBus.isInGameLowPower() || controllerBus.isInGameInputLocked();
    const pads = navigator.getGamepads ? navigator.getGamepads() : [];
    const pad = Array.from(pads).find((p): p is Gamepad => Boolean(p && p.connected));

    if (!pad) {
      gpActiveDir = null;
      gpPrevStickDir = null;
      scheduleNextPoll(lowPower ? 600 : 350);
      return;
    }

    if (lowPower) {
      gpActiveDir = null;
      gpPrevStickDir = null;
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

    // CRITICAL WINDOWS BLUETOOTH GUARD:
    // On Windows Chromium/WebView2, non-standard DirectInput DualSense/DS4 pads (`mapping !== "standard"`)
    // put L2 Trigger on `axes[3]` resting at -1.0/+1.0 — reading it as Right Stick Y causes endless downward scrolling!
    // Never poll non-standard Sony DirectInput pads via Web Gamepad API; Rust native HID handles DualSense/DS4!
    const isStandard = pad.mapping === "standard";
    if (!isStandard && isSonyGamepadId(pad.id)) {
      gpActiveDir = null;
      gpPrevStickDir = null;
      scheduleNextPoll(350);
      return;
    }

    const deadzone = isSonyGamepadId(pad.id) ? 0.24 : 0.22;
    const rightStickDeadzone = 0.36;
    const isPressed = (idx: number) => {
      const b = pad.buttons[idx];
      return Boolean(b && (b.pressed || b.value > 0.5));
    };

    // Evaluate user's customizable Forced Mouse Mode button combo & hold duration (Web Gamepad fallback!)
    const { combo: mmCombo, holdMs: mmHoldMs } = controllerBus.getMouseModeShortcut();
    const mmComboHeld =
      mmCombo.length > 0 &&
      mmCombo.every((tok) => {
        const opt = MOUSE_MODE_BUTTON_OPTIONS.find((o) => o.id === tok);
        return opt ? isPressed(opt.gamepadIdx) : false;
      });
    if (mmComboHeld) {
      if (gpTpHeldSince === null) gpTpHeldSince = performance.now();
      if (!gpTpLongFired && performance.now() - gpTpHeldSince >= mmHoldMs) {
        gpTpLongFired = true;
        gpForcedMouse = !gpForcedMouse;
        if (isTauriRuntime()) {
          void api.setForcedMouseMode(gpForcedMouse);
        }
      }
    } else {
      gpTpHeldSince = null;
      gpTpLongFired = false;
    }

    // Non-directional buttons (rising edge only) + PS hold/tap
    for (const [idxStr, action] of Object.entries(GAMEPAD_INDEX_MAP)) {
      const idx = Number(idxStr);
      if (action === "up" || action === "down" || action === "left" || action === "right") {
        continue;
      }
      const pressed = isPressed(idx);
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

      if (!mmComboHeld && pressed && !wasPressed) {
        controllerBus.emit(action, 20);
      }
      prevButtons.set(idx, pressed);
    }

    // Live frame-verified D-Pad + Left Stick navigation (ZERO stuck repeat possible!)
    const lx = Math.abs(pad.axes[0] ?? 0) > deadzone ? (pad.axes[0] ?? 0) : 0;
    const ly = Math.abs(pad.axes[1] ?? 0) > deadzone ? (pad.axes[1] ?? 0) : 0;
    // ONLY map axes[2]/axes[3] as Right Stick on verified `standard` mapping (prevents trigger-axis runaway scroll!)
    const rawRx = isStandard ? (pad.axes[2] ?? 0) : 0;
    const rawRy = isStandard ? (pad.axes[3] ?? 0) : 0;
    const rx = Math.abs(rawRx) > rightStickDeadzone ? rawRx : 0;
    const ry = Math.abs(rawRy) > rightStickDeadzone ? rawRy : 0;
    const l2 = (pad.buttons[6]?.value ?? 0) > 0.18 ? (pad.buttons[6]?.value ?? 0) : 0;
    const r2 = (pad.buttons[7]?.value ?? 0) > 0.18 ? (pad.buttons[7]?.value ?? 0) : 0;

    let dpadDir: DirAction | null = null;
    if (isPressed(12) && !isPressed(13)) dpadDir = "up";
    else if (isPressed(13) && !isPressed(12)) dpadDir = "down";
    else if (isPressed(14) && !isPressed(15)) dpadDir = "left";
    else if (isPressed(15) && !isPressed(14)) dpadDir = "right";

    const absX = Math.abs(lx);
    const absY = Math.abs(ly);
    const mag = Math.max(absX, absY);
    let stickDir: DirAction | null = gpPrevStickDir;
    if (mag < 0.34) stickDir = null;
    else if (mag >= 0.58) {
      stickDir = absX >= absY ? (lx < 0 ? "left" : "right") : ly < 0 ? "up" : "down";
    }
    gpPrevStickDir = stickDir;

    const desiredDir = mmComboHeld ? null : (dpadDir ?? stickDir);
    const now = performance.now();
    if (desiredDir) {
      if (gpActiveDir !== desiredDir) {
        gpActiveDir = desiredDir;
        gpNextRepeatAt = now + 300;
        controllerBus.emit(desiredDir, 18);
      } else if (now >= gpNextRepeatAt) {
        gpNextRepeatAt = now + 110;
        controllerBus.emit(desiredDir, 18);
      }
    } else {
      gpActiveDir = null;
    }

    if (rx || ry || l2 || r2) {
      controllerBus.emitSticks({ lx: 0, ly: 0, rx, ry, l2, r2 });
    }

    scheduleNextPoll(0);
  };
  scheduleNextPoll(0);

  const onGpConnect = (e: GamepadEvent) => {
    onWebGamepadChanged?.(true, e.gamepad.id);
  };
  const onGpDisconnect = () => {
    gpActiveDir = null;
    gpPrevStickDir = null;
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
      e.stopPropagation();
      controllerBus.emit(action, 35);
    }
  };
  window.addEventListener("keydown", onKeyDown, true);

  return () => {
    stopped = true;
    cancelPendingDir();
    if (idleTimeoutId) clearTimeout(idleTimeoutId);
    cancelAnimationFrame(rafId);
    window.removeEventListener("gamepadconnected", onGpConnect);
    window.removeEventListener("gamepaddisconnected", onGpDisconnect);
    window.removeEventListener("keydown", onKeyDown, true);
    cleanups.forEach((fn) => fn());
  };
}
