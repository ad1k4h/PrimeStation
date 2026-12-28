import React, { useCallback, useEffect, useMemo, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { Check, Edit3, Gamepad2, Plus, Trash2, Users, Volume2, X } from "lucide-react";
import { ps5Audio } from "../audio/ps5Audio";
import { useConsoleInput } from "../input/controllerEngine";
import { usePrimeStore } from "../store/usePrimeStore";
import type { UserProfile } from "../types";
import { PSButtonGlyph } from "./PS5Icons";

const AVATAR_EMOJIS = ["🎮", "👾", "🦊", "⚡", "🌸", "🐉", "🚀", "👑", "🔥", "🐱", "🐺", "💎"];
const PROFILE_COLORS = [
  "#0070d1",
  "#38bdf8",
  "#a855f7",
  "#ec4899",
  "#ef4444",
  "#f59e0b",
  "#10b981",
  "#06b6d4",
];

/**
 * Console Multi-User Profile Switcher & Editor:
 * - Auto-displays after boot when 2+ profiles exist and `showProfilePickerOnBoot` is enabled.
 * - Opens anytime from TopBar Avatar or Settings.
 * - Per-profile Name, Avatar Emoji, Accent Color, Controller LED Color, P2 LED Color & Speaker Volume!
 */
export const ProfileSwitcherModal: React.FC = () => {
  const initialized = usePrimeStore((s) => s.initialized);
  const bootComplete = usePrimeStore((s) => s.bootComplete);
  const runningGame = usePrimeStore((s) => s.runningGame);
  const onboardingOpen = usePrimeStore((s) => s.onboardingOpen);
  const featureSetupOpen = usePrimeStore((s) => s.featureSetupOpen);
  const profileSwitcherOpen = usePrimeStore((s) => s.profileSwitcherOpen);
  const setProfileSwitcherOpen = usePrimeStore((s) => s.setProfileSwitcherOpen);
  const profilePickedThisSession = usePrimeStore((s) => s.profilePickedThisSession);
  const markProfilePickedThisSession = usePrimeStore((s) => s.markProfilePickedThisSession);
  const switchUserProfile = usePrimeStore((s) => s.switchUserProfile);
  const saveUserProfile = usePrimeStore((s) => s.saveUserProfile);
  const deleteUserProfile = usePrimeStore((s) => s.deleteUserProfile);
  const openVirtualKeyboard = usePrimeStore((s) => s.openVirtualKeyboard);
  const virtualKeyboard = usePrimeStore((s) => s.virtualKeyboard);
  const settings = usePrimeStore((s) => s.settings);
  const pushToast = usePrimeStore((s) => s.pushToast);

  const isHu = settings.language === "hu";
  const profiles = useMemo<UserProfile[]>(() => {
    if (settings.profiles && settings.profiles.length > 0) return settings.profiles;
    return [
      {
        id: "default",
        name: settings.userName || "Player 1",
        avatarEmoji: "🎮",
        avatarColor: settings.avatarColor || "#0070d1",
        customAvatarPath: null,
        pin: null,
        wallpaperPreset: settings.appearance.wallpaperPreset || "ps5_cobalt",
        accentColor: settings.appearance.accentColor || "#0070d1",
        controllerLightbarColor: settings.dualsense.lightbarColor || "#0070d1",
        controllerP2Color: settings.dualsense.p2LightbarColor || "#ef4444",
        controllerSpeakerVolume: settings.dualsense.speakerVolume ?? 50,
        favoriteGameIds: [],
        createdAt: "2026-01-01T00:00:00Z",
      },
    ];
  }, [settings]);

  const autoBootOpen =
    initialized &&
    bootComplete &&
    !runningGame &&
    !onboardingOpen &&
    !featureSetupOpen &&
    Boolean(settings.onboardingCompleted) &&
    (settings.featureSetupVersion ?? 0) >= 2 &&
    (settings.showProfilePickerOnBoot ?? true) &&
    profiles.length > 1 &&
    !profilePickedThisSession;

  const isOpen = profileSwitcherOpen || autoBootOpen;

  const [selectedIdx, setSelectedIdx] = useState(0);
  const [editing, setEditing] = useState<UserProfile | null>(null);

  useEffect(() => {
    if (!isOpen) {
      setEditing(null);
      return;
    }
    const idx = profiles.findIndex((p) => p.id === settings.activeProfileId);
    setSelectedIdx(idx >= 0 ? idx : 0);
  }, [isOpen, profiles.length]); // eslint-disable-line react-hooks/exhaustive-deps

  const startCreate = useCallback(() => {
    ps5Audio.playSelect();
    setEditing({
      id: `prof_${Date.now().toString(36)}`,
      name: isHu ? `Játékos ${profiles.length + 1}` : `Player ${profiles.length + 1}`,
      avatarEmoji: AVATAR_EMOJIS[profiles.length % AVATAR_EMOJIS.length],
      avatarColor: PROFILE_COLORS[profiles.length % PROFILE_COLORS.length],
      customAvatarPath: null,
      pin: null,
      wallpaperPreset: settings.appearance.wallpaperPreset || "ps5_cobalt",
      accentColor: PROFILE_COLORS[profiles.length % PROFILE_COLORS.length],
      controllerLightbarColor: PROFILE_COLORS[profiles.length % PROFILE_COLORS.length],
      controllerP2Color: "#ef4444",
      controllerSpeakerVolume: 50,
      favoriteGameIds: [],
      createdAt: new Date().toISOString(),
    });
  }, [isHu, profiles.length, settings.appearance.wallpaperPreset]);

  const handleSaveEdit = useCallback(async () => {
    if (!editing) return;
    ps5Audio.playSelect();
    await saveUserProfile({
      ...editing,
      name: editing.name.trim() || "Player",
    });
    pushToast({
      title: isHu ? "Profil elmentve" : "Profile Saved",
      subtitle: `${editing.avatarEmoji} ${editing.name}`,
      kind: "success",
    });
    setEditing(null);
  }, [editing, saveUserProfile, pushToast, isHu]);

  // Total cards = profiles.length + 1 ("Add New Profile")
  const totalCards = profiles.length + 1;

  useConsoleInput(
    102,
    isOpen && !virtualKeyboard,
    useCallback(
      (action) => {
        if (editing) {
          if (action === "circle") {
            ps5Audio.playBack();
            setEditing(null);
            return true;
          }
          if (action === "cross") {
            void handleSaveEdit();
            return true;
          }
          if (action === "triangle") {
            openVirtualKeyboard({
              title: isHu ? "Profil neve" : "Profile Name",
              initialValue: editing.name,
              onSubmit: (val) => setEditing((prev) => (prev ? { ...prev, name: val } : null)),
            });
            return true;
          }
          if (action === "l1" || action === "left") {
            ps5Audio.playMove();
            setEditing((prev) => {
              if (!prev) return null;
              const ci = AVATAR_EMOJIS.indexOf(prev.avatarEmoji);
              const next = AVATAR_EMOJIS[(ci - 1 + AVATAR_EMOJIS.length) % AVATAR_EMOJIS.length];
              return { ...prev, avatarEmoji: next };
            });
            return true;
          }
          if (action === "r1" || action === "right") {
            ps5Audio.playMove();
            setEditing((prev) => {
              if (!prev) return null;
              const ci = AVATAR_EMOJIS.indexOf(prev.avatarEmoji);
              const next = AVATAR_EMOJIS[(ci + 1) % AVATAR_EMOJIS.length];
              return { ...prev, avatarEmoji: next };
            });
            return true;
          }
          if (action === "up" || action === "down") {
            ps5Audio.playMove();
            setEditing((prev) => {
              if (!prev) return null;
              const ci = PROFILE_COLORS.indexOf(prev.avatarColor);
              const next =
                PROFILE_COLORS[
                  (ci + (action === "down" ? 1 : -1) + PROFILE_COLORS.length) %
                    PROFILE_COLORS.length
                ];
              return {
                ...prev,
                avatarColor: next,
                accentColor: next,
                controllerLightbarColor: next,
              };
            });
            return true;
          }
          return true;
        }

        if (action === "left") {
          ps5Audio.playMove();
          setSelectedIdx((i) => (i - 1 + totalCards) % totalCards);
          return true;
        }
        if (action === "right") {
          ps5Audio.playMove();
          setSelectedIdx((i) => (i + 1) % totalCards);
          return true;
        }
        if (action === "cross") {
          if (selectedIdx === profiles.length) {
            startCreate();
          } else {
            const prof = profiles[selectedIdx];
            if (prof) {
              ps5Audio.playSelect();
              void switchUserProfile(prof.id);
              pushToast({
                title: isHu ? `Üdv, ${prof.name}!` : `Welcome, ${prof.name}!`,
                subtitle: isHu
                  ? "Profil, téma és kontroller színek aktiválva"
                  : "Profile, theme & controller lightbar applied",
                kind: "success",
              });
            }
          }
          return true;
        }
        if (action === "square" && selectedIdx < profiles.length) {
          ps5Audio.playSelect();
          setEditing({ ...profiles[selectedIdx] });
          return true;
        }
        if (action === "circle") {
          ps5Audio.playBack();
          markProfilePickedThisSession();
          setProfileSwitcherOpen(false);
          return true;
        }
        return true;
      },
      [
        editing,
        handleSaveEdit,
        openVirtualKeyboard,
        isHu,
        totalCards,
        selectedIdx,
        profiles,
        startCreate,
        switchUserProfile,
        pushToast,
        markProfilePickedThisSession,
        setProfileSwitcherOpen,
      ],
    ),
  );

  return (
    <AnimatePresence>
      {isOpen && (
        <motion.div
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          onClick={() => {
            markProfilePickedThisSession();
            setProfileSwitcherOpen(false);
          }}
          className="fixed inset-0 z-[150] bg-[#040712]/92 backdrop-blur-2xl flex items-center justify-center p-6"
        >
          <motion.div
            initial={{ opacity: 0, scale: 0.94, y: 16 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={{ opacity: 0, scale: 0.95 }}
            transition={{ type: "spring", stiffness: 320, damping: 28 }}
            onClick={(e) => e.stopPropagation()}
            className="w-full max-w-4xl rounded-[2.2rem] border border-white/16 bg-[#081022]/96 shadow-[0_32px_100px_rgba(0,0,0,0.9)] p-7 sm:p-9 space-y-6"
          >
            <div className="flex items-center justify-between gap-4">
              <div className="flex items-center gap-3.5">
                <div className="w-11 h-11 rounded-2xl bg-sky-500/20 border border-sky-400/40 flex items-center justify-center text-sky-300">
                  <Users className="w-5 h-5" />
                </div>
                <div>
                  <p className="text-xs uppercase tracking-[0.22em] text-sky-300 font-bold">
                    PrimeStation • {isHu ? "Felhasználói Profilok" : "User Profiles"}
                  </p>
                  <h2 className="text-2xl font-bold text-white">
                    {editing
                      ? isHu
                        ? "Profil testreszabása"
                        : "Customize Profile"
                      : isHu
                        ? "Ki játszik ma?"
                        : "Who's playing today?"}
                  </h2>
                </div>
              </div>
              <button
                onClick={() => {
                  markProfilePickedThisSession();
                  setProfileSwitcherOpen(false);
                }}
                className="w-10 h-10 rounded-full bg-white/10 hover:bg-white/20 text-white flex items-center justify-center cursor-pointer"
              >
                <X className="w-4 h-4" />
              </button>
            </div>

            {editing ? (
              <div className="space-y-5">
                {/* Preview & Name */}
                <div className="flex items-center gap-5 p-5 rounded-2xl bg-white/[0.05] border border-white/12 flex-wrap">
                  <div
                    className="w-20 h-20 rounded-3xl flex items-center justify-center text-4xl shadow-xl border-2 border-white/40"
                    style={{ backgroundColor: editing.avatarColor }}
                  >
                    {editing.avatarEmoji}
                  </div>
                  <div className="flex-1 min-w-[12rem] space-y-2">
                    <label className="text-[11px] uppercase tracking-wider text-white/55 font-bold">
                      {isHu ? "Profil neve" : "Profile Name"}
                    </label>
                    <div className="flex items-center gap-2">
                      <input
                        value={editing.name}
                        onChange={(e) => setEditing({ ...editing, name: e.target.value })}
                        className="flex-1 h-11 px-4 rounded-xl bg-black/50 border border-white/15 text-white text-base font-semibold outline-none focus:border-sky-400"
                      />
                      <button
                        onClick={() =>
                          openVirtualKeyboard({
                            title: isHu ? "Profil neve" : "Profile Name",
                            initialValue: editing.name,
                            onSubmit: (v) => setEditing((p) => (p ? { ...p, name: v } : null)),
                          })
                        }
                        className="h-11 px-4 rounded-xl bg-white/12 hover:bg-white/22 text-xs font-semibold text-white cursor-pointer"
                      >
                        {isHu ? "Billentyűzet" : "Keyboard"}
                      </button>
                    </div>
                  </div>
                </div>

                {/* Avatar Emoji */}
                <div className="space-y-2">
                  <p className="text-xs font-bold uppercase tracking-wider text-white/60">
                    {isHu ? "Avatar ikon (← / →)" : "Avatar Icon (← / →)"}
                  </p>
                  <div className="flex flex-wrap gap-2">
                    {AVATAR_EMOJIS.map((em) => (
                      <button
                        key={em}
                        onClick={() => {
                          ps5Audio.playMove();
                          setEditing({ ...editing, avatarEmoji: em });
                        }}
                        className={`w-12 h-12 rounded-2xl text-2xl flex items-center justify-center transition cursor-pointer ${
                          editing.avatarEmoji === em
                            ? "bg-white text-slate-950 ring-2 ring-sky-400 scale-110"
                            : "bg-white/8 hover:bg-white/18"
                        }`}
                      >
                        {em}
                      </button>
                    ))}
                  </div>
                </div>

                {/* Accent & Controller LED Color */}
                <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
                  <div className="p-4 rounded-2xl bg-white/[0.04] border border-white/10 space-y-2.5">
                    <p className="text-xs font-bold text-white flex items-center gap-2">
                      <Gamepad2 className="w-4 h-4 text-sky-400" />
                      <span>
                        {isHu
                          ? "Profil & Kontroller LED szín (↑ / ↓)"
                          : "Profile & Controller LED Color (↑ / ↓)"}
                      </span>
                    </p>
                    <div className="flex flex-wrap gap-2.5">
                      {PROFILE_COLORS.map((hex) => (
                        <button
                          key={hex}
                          onClick={() => {
                            ps5Audio.playMove();
                            setEditing({
                              ...editing,
                              avatarColor: hex,
                              accentColor: hex,
                              controllerLightbarColor: hex,
                            });
                          }}
                          className={`w-9 h-9 rounded-full border-2 transition cursor-pointer ${
                            editing.avatarColor === hex
                              ? "border-white scale-115 shadow-lg"
                              : "border-white/20 opacity-75 hover:opacity-100"
                          }`}
                          style={{ backgroundColor: hex }}
                        />
                      ))}
                    </div>
                  </div>

                  <div className="p-4 rounded-2xl bg-white/[0.04] border border-white/10 space-y-2.5">
                    <div className="flex items-center justify-between text-xs font-bold text-white">
                      <span className="flex items-center gap-2">
                        <Volume2 className="w-4 h-4 text-sky-400" />
                        <span>{isHu ? "Kontroller hangszóró" : "Controller Speaker"}</span>
                      </span>
                      <span className="font-mono text-sky-300">
                        {editing.controllerSpeakerVolume}%
                      </span>
                    </div>
                    <input
                      type="range"
                      min={0}
                      max={100}
                      step={5}
                      value={editing.controllerSpeakerVolume}
                      onChange={(e) =>
                        setEditing({
                          ...editing,
                          controllerSpeakerVolume: Number(e.target.value),
                        })
                      }
                      className="w-full accent-sky-400"
                    />
                  </div>
                </div>

                {/* Actions */}
                <div className="flex items-center justify-between gap-3 pt-2">
                  <div>
                    {profiles.length > 1 && profiles.some((p) => p.id === editing.id) && (
                      <button
                        onClick={() => {
                          ps5Audio.playBack();
                          void deleteUserProfile(editing.id);
                          setEditing(null);
                        }}
                        className="h-11 px-4 rounded-full bg-rose-500/18 hover:bg-rose-500 text-rose-200 hover:text-white text-xs font-bold flex items-center gap-1.5 cursor-pointer transition"
                      >
                        <Trash2 className="w-4 h-4" />
                        <span>{isHu ? "Profil törlése" : "Delete Profile"}</span>
                      </button>
                    )}
                  </div>
                  <div className="flex items-center gap-2.5">
                    <button
                      onClick={() => setEditing(null)}
                      className="h-11 px-5 rounded-full bg-white/10 hover:bg-white/20 text-white text-xs font-semibold cursor-pointer"
                    >
                      {isHu ? "Mégse" : "Cancel"}
                    </button>
                    <button
                      onClick={() => void handleSaveEdit()}
                      className="h-11 px-6 rounded-full bg-white hover:bg-sky-100 text-slate-950 text-xs font-extrabold flex items-center gap-2 cursor-pointer"
                    >
                      <Check className="w-4 h-4" />
                      <span>{isHu ? "Profil mentése" : "Save Profile"}</span>
                    </button>
                  </div>
                </div>
              </div>
            ) : (
              <>
                <div className="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 gap-4">
                  {profiles.map((prof, idx) => {
                    const focused = idx === selectedIdx;
                    const isCurrent = prof.id === settings.activeProfileId;
                    return (
                      <div
                        key={prof.id}
                        onMouseEnter={() => setSelectedIdx(idx)}
                        onClick={() => {
                          ps5Audio.playSelect();
                          void switchUserProfile(prof.id);
                        }}
                        className={`relative rounded-3xl p-5 flex flex-col items-center text-center gap-3 border transition cursor-pointer ${
                          focused
                            ? "bg-white text-slate-950 border-white ps5-focus-ring scale-105"
                            : "bg-white/[0.05] text-white border-white/12 hover:bg-white/[0.1]"
                        }`}
                      >
                        <div
                          className="w-20 h-20 rounded-3xl flex items-center justify-center text-4xl shadow-lg border-2 border-white/35"
                          style={{ backgroundColor: prof.avatarColor }}
                        >
                          {prof.avatarEmoji}
                        </div>
                        <div className="min-w-0 w-full">
                          <p className="font-bold text-base truncate">{prof.name}</p>
                          <p
                            className={`text-[11px] mt-0.5 flex items-center justify-center gap-1.5 ${
                              focused ? "text-slate-600" : "text-white/55"
                            }`}
                          >
                            <span
                              className="inline-block w-2.5 h-2.5 rounded-full border border-white/40"
                              style={{ backgroundColor: prof.controllerLightbarColor }}
                            />
                            <span>LED • {prof.controllerSpeakerVolume}%</span>
                          </p>
                        </div>
                        {isCurrent && (
                          <span className="px-2.5 py-0.5 rounded-full bg-emerald-500 text-white text-[10px] font-extrabold uppercase">
                            {isHu ? "Aktív" : "Active"}
                          </span>
                        )}
                        <button
                          onClick={(e) => {
                            e.stopPropagation();
                            ps5Audio.playSelect();
                            setEditing({ ...prof });
                          }}
                          title={isHu ? "Szerkesztés" : "Edit"}
                          className={`absolute top-2.5 right-2.5 w-8 h-8 rounded-full flex items-center justify-center transition cursor-pointer ${
                            focused
                              ? "bg-slate-900/15 hover:bg-slate-900/25 text-slate-900"
                              : "bg-white/10 hover:bg-white/25 text-white"
                          }`}
                        >
                          <Edit3 className="w-3.5 h-3.5" />
                        </button>
                      </div>
                    );
                  })}

                  {/* Add New Profile Card */}
                  <button
                    onMouseEnter={() => setSelectedIdx(profiles.length)}
                    onClick={startCreate}
                    className={`rounded-3xl p-5 flex flex-col items-center justify-center text-center gap-3 border-2 border-dashed transition cursor-pointer min-h-[12rem] ${
                      selectedIdx === profiles.length
                        ? "bg-white text-slate-950 border-white ps5-focus-ring scale-105"
                        : "bg-white/[0.03] text-white/75 border-white/20 hover:bg-white/[0.08]"
                    }`}
                  >
                    <div className="w-16 h-16 rounded-2xl bg-sky-500/20 flex items-center justify-center text-sky-400">
                      <Plus className="w-8 h-8" />
                    </div>
                    <span className="font-bold text-sm">
                      {isHu ? "Új profil" : "Add Profile"}
                    </span>
                  </button>
                </div>

                <div className="pt-3 border-t border-white/10 flex items-center flex-wrap gap-5 text-[11px] text-white/60">
                  <span className="inline-flex items-center gap-1.5">
                    <PSButtonGlyph button="dpad" size="sm" />
                    <span>{isHu ? "Választás" : "Select"}</span>
                  </span>
                  <span className="inline-flex items-center gap-1.5">
                    <PSButtonGlyph button="cross" size="sm" />
                    <span>{isHu ? "Belépés" : "Sign In"}</span>
                  </span>
                  <span className="inline-flex items-center gap-1.5">
                    <PSButtonGlyph button="square" size="sm" />
                    <span>{isHu ? "Szerkesztés" : "Edit"}</span>
                  </span>
                  <span className="inline-flex items-center gap-1.5">
                    <PSButtonGlyph button="circle" size="sm" />
                    <span>{isHu ? "Bezárás" : "Close"}</span>
                  </span>
                </div>
              </>
            )}
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
};
