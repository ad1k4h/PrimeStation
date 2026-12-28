import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { Check, Edit3, Gamepad2, ImagePlus, Plus, Trash2, Users, Volume2, X } from "lucide-react";
import { ps5Audio } from "../audio/ps5Audio";
import { useConsoleInput } from "../input/controllerEngine";
import {
  activateSpatialFocus,
  clearSpatialFocus,
  focusFirstIn,
  moveSpatialFocus,
} from "../input/spatialNav";
import { usePrimeStore } from "../store/usePrimeStore";
import type { UserProfile } from "../types";
import { AVATAR_PRESETS, ProfileAvatar } from "./ProfileAvatar";
import { PSButtonGlyph } from "./PS5Icons";

const PROFILE_COLORS = [
  "#0070d1",
  "#38bdf8",
  "#6366f1",
  "#a855f7",
  "#ec4899",
  "#ef4444",
  "#f59e0b",
  "#10b981",
  "#06b6d4",
  "#e2e8f0",
];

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
  const openFileBrowser = usePrimeStore((s) => s.openFileBrowser);
  const virtualKeyboard = usePrimeStore((s) => s.virtualKeyboard);
  const fileBrowser = usePrimeStore((s) => s.fileBrowser);
  const settings = usePrimeStore((s) => s.settings);
  const pushToast = usePrimeStore((s) => s.pushToast);

  const isHu = settings.language === "hu";
  const profiles = useMemo<UserProfile[]>(() => {
    if (settings.profiles && settings.profiles.length > 0) return settings.profiles;
    return [
      {
        id: "default",
        name: settings.userName || "Player 1",
        avatarEmoji: "av_cyber_visor",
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

  // Mandatory profile creation on fresh install (when only the untouched default "Player 1" exists!)
  const mustCreateFirstProfile =
    initialized &&
    bootComplete &&
    !runningGame &&
    !onboardingOpen &&
    !featureSetupOpen &&
    Boolean(settings.onboardingCompleted) &&
    profiles.length === 1 &&
    profiles[0].id === "default" &&
    profiles[0].name.trim().toLowerCase() === "player 1";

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

  const isOpen = profileSwitcherOpen || autoBootOpen || mustCreateFirstProfile;

  const [selectedIdx, setSelectedIdx] = useState(0);
  const [editing, setEditing] = useState<UserProfile | null>(null);
  const editorRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!isOpen) {
      setEditing(null);
      return;
    }
    if (mustCreateFirstProfile && !editing) {
      setEditing({
        ...profiles[0],
        name: "",
        avatarEmoji: AVATAR_PRESETS[0].id,
      });
      return;
    }
    const idx = profiles.findIndex((p) => p.id === settings.activeProfileId);
    setSelectedIdx(idx >= 0 ? idx : 0);
  }, [isOpen, mustCreateFirstProfile, profiles.length]); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    if (editing && !virtualKeyboard && !fileBrowser) {
      const id = window.setTimeout(() => focusFirstIn(editorRef.current, false), 60);
      return () => window.clearTimeout(id);
    }
    clearSpatialFocus(editorRef.current);
  }, [Boolean(editing), virtualKeyboard, fileBrowser]);

  const startCreate = useCallback(() => {
    ps5Audio.playSelect();
    const av = AVATAR_PRESETS[profiles.length % AVATAR_PRESETS.length];
    const col = PROFILE_COLORS[profiles.length % PROFILE_COLORS.length];
    setEditing({
      id: `prof_${Date.now().toString(36)}`,
      name: "",
      avatarEmoji: av.id,
      avatarColor: col,
      customAvatarPath: null,
      pin: null,
      wallpaperPreset: settings.appearance.wallpaperPreset || "ps5_cobalt",
      accentColor: col,
      controllerLightbarColor: col,
      controllerP2Color: "#ef4444",
      controllerSpeakerVolume: 50,
      favoriteGameIds: [],
      createdAt: new Date().toISOString(),
    });
  }, [profiles.length, settings.appearance.wallpaperPreset]);

  const handleSaveEdit = useCallback(async () => {
    if (!editing) return;
    const cleanName = editing.name.trim();
    if (!cleanName || (mustCreateFirstProfile && cleanName.toLowerCase() === "player 1")) {
      ps5Audio.playError();
      pushToast({
        title: isHu ? "Add meg a profil nevét!" : "Enter a Profile Name!",
        subtitle: isHu
          ? "Az első induláshoz kötelező saját profilnevet választani."
          : "Please choose your own profile name to continue.",
        kind: "warning",
      });
      openVirtualKeyboard({
        title: isHu ? "Profil neve" : "Profile Name",
        initialValue: editing.name,
        placeholder: isHu ? "Pl. Ádám, Gamer..." : "e.g. Alex, Gamer...",
        onSubmit: (v) => setEditing((p) => (p ? { ...p, name: v } : null)),
      });
      return;
    }
    ps5Audio.playSelect();
    await saveUserProfile({ ...editing, name: cleanName });
    if (mustCreateFirstProfile) {
      markProfilePickedThisSession();
    }
    pushToast({
      title: isHu ? "Profil elmentve" : "Profile Saved",
      subtitle: cleanName,
      kind: "success",
    });
    setEditing(null);
    if (mustCreateFirstProfile) {
      setProfileSwitcherOpen(false);
    }
  }, [
    editing,
    mustCreateFirstProfile,
    saveUserProfile,
    markProfilePickedThisSession,
    pushToast,
    isHu,
    openVirtualKeyboard,
    setProfileSwitcherOpen,
  ]);

  const totalCards = profiles.length + 1;

  useConsoleInput(
    99,
    isOpen && !virtualKeyboard && !fileBrowser,
    useCallback(
      (action) => {
        if (editing) {
          if (action === "up" || action === "down" || action === "left" || action === "right") {
            moveSpatialFocus(editorRef.current, action);
            return true;
          }
          if (action === "cross") {
            activateSpatialFocus(editorRef.current);
            return true;
          }
          if (action === "circle") {
            if (!mustCreateFirstProfile) {
              ps5Audio.playBack();
              setEditing(null);
            }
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
        if (action === "circle" && !mustCreateFirstProfile) {
          ps5Audio.playBack();
          markProfilePickedThisSession();
          setProfileSwitcherOpen(false);
          return true;
        }
        return true;
      },
      [
        editing,
        mustCreateFirstProfile,
        totalCards,
        selectedIdx,
        profiles,
        startCreate,
        switchUserProfile,
        pushToast,
        isHu,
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
            if (!mustCreateFirstProfile) {
              markProfilePickedThisSession();
              setProfileSwitcherOpen(false);
            }
          }}
          className="fixed inset-0 z-[150] bg-[#040712]/92 backdrop-blur-2xl flex items-center justify-center p-4 sm:p-6"
        >
          <motion.div
            initial={{ opacity: 0, scale: 0.94, y: 16 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={{ opacity: 0, scale: 0.95 }}
            transition={{ type: "spring", stiffness: 320, damping: 28 }}
            onClick={(e) => e.stopPropagation()}
            className="w-full max-w-4xl max-h-[92vh] overflow-y-auto no-scrollbar rounded-[2.2rem] border border-white/16 bg-[#081022]/96 shadow-[0_32px_100px_rgba(0,0,0,0.9)] p-6 sm:p-8 space-y-5"
          >
            <div className="flex items-center justify-between gap-4">
              <div className="flex items-center gap-3.5">
                <div className="w-11 h-11 rounded-2xl bg-sky-500/20 border border-sky-400/40 flex items-center justify-center text-sky-300 shrink-0">
                  <Users className="w-5 h-5" />
                </div>
                <div>
                  <p className="text-xs uppercase tracking-[0.22em] text-sky-300 font-bold">
                    PrimeStation • {isHu ? "Felhasználói Profilok" : "User Profiles"}
                  </p>
                  <h2 className="text-xl sm:text-2xl font-bold text-white">
                    {mustCreateFirstProfile
                      ? isHu
                        ? "Hozd létre a saját konzol profilod!"
                        : "Create Your Console Profile"
                      : editing
                        ? isHu
                          ? "Profil testreszabása"
                          : "Customize Profile"
                        : isHu
                          ? "Ki játszik ma?"
                          : "Who's playing today?"}
                  </h2>
                </div>
              </div>
              {!mustCreateFirstProfile && (
                <button
                  onClick={() => {
                    markProfilePickedThisSession();
                    setProfileSwitcherOpen(false);
                  }}
                  className="w-10 h-10 rounded-full bg-white/10 hover:bg-white/20 text-white flex items-center justify-center cursor-pointer"
                >
                  <X className="w-4 h-4" />
                </button>
              )}
            </div>

            {editing ? (
              <div ref={editorRef} className="space-y-5 px-1 py-1">
                <div className="flex items-center gap-4 p-4 rounded-2xl bg-white/[0.05] border border-white/12 flex-wrap">
                  <ProfileAvatar
                    avatarId={editing.avatarEmoji}
                    color={editing.avatarColor}
                    customImagePath={editing.customAvatarPath}
                    name={editing.name || "P"}
                    sizeClass="w-20 h-20"
                    roundedClass="rounded-3xl"
                  />
                  <div className="flex-1 min-w-[13rem] space-y-2">
                    <p className="text-[11px] uppercase tracking-wider text-white/55 font-bold">
                      {isHu ? "Profil neve" : "Profile Name"}
                    </p>
                    <div className="flex items-center gap-2 flex-wrap">
                      <button
                        data-default-focus="true"
                        onClick={() => {
                          ps5Audio.playSelect();
                          openVirtualKeyboard({
                            title: isHu ? "Profil neve" : "Profile Name",
                            initialValue: editing.name,
                            placeholder: isHu ? "Írd be a neved..." : "Enter your name...",
                            onSubmit: (v) => setEditing((p) => (p ? { ...p, name: v } : null)),
                          });
                        }}
                        className="flex-1 min-w-[12rem] h-11 px-4 rounded-xl bg-black/50 hover:bg-black/70 border border-white/20 text-left text-white text-base font-semibold cursor-pointer transition"
                      >
                        {editing.name || (
                          <span className="text-white/40">
                            {isHu ? "Nyomj X-et a név megadásához..." : "Press to enter profile name..."}
                          </span>
                        )}
                      </button>
                      <button
                        onClick={() => {
                          ps5Audio.playSelect();
                          openFileBrowser({
                            title: isHu ? "Egyéni avatar kép" : "Custom Avatar Image",
                            mode: "file",
                            extensionFilter: "jpg,jpeg,png,webp",
                            onSelect: (path) =>
                              setEditing((p) => (p ? { ...p, customAvatarPath: path } : null)),
                          });
                        }}
                        className="h-11 px-4 rounded-xl bg-white/12 hover:bg-white/22 text-xs font-semibold text-white flex items-center gap-1.5 cursor-pointer transition"
                      >
                        <ImagePlus className="w-4 h-4 text-sky-300" />
                        <span>{isHu ? "Saját kép" : "Custom Photo"}</span>
                      </button>
                    </div>
                  </div>
                </div>

                <div className="space-y-2">
                  <p className="text-xs font-bold uppercase tracking-wider text-white/60">
                    {isHu ? "Konzol Avatarok (16 stílus)" : "Console Avatars (16 Designs)"}
                  </p>
                  <div className="grid grid-cols-4 sm:grid-cols-8 gap-2.5">
                    {AVATAR_PRESETS.map((av) => {
                      const active = !editing.customAvatarPath && editing.avatarEmoji === av.id;
                      return (
                        <button
                          key={av.id}
                          title={isHu ? av.labelHu : av.labelEn}
                          onClick={() => {
                            ps5Audio.playSelect();
                            setEditing({
                              ...editing,
                              avatarEmoji: av.id,
                              customAvatarPath: null,
                            });
                          }}
                          className={`p-1.5 rounded-2xl flex flex-col items-center gap-1 transition cursor-pointer ${
                            active
                              ? "bg-white/20 ring-2 ring-white scale-105"
                              : "bg-white/[0.04] hover:bg-white/12 border border-white/10"
                          }`}
                        >
                          <ProfileAvatar
                            avatarId={av.id}
                            sizeClass="w-12 h-12"
                            roundedClass="rounded-xl"
                          />
                          <span className="text-[9px] text-white/75 truncate w-full text-center font-medium">
                            {isHu ? av.labelHu : av.labelEn}
                          </span>
                        </button>
                      );
                    })}
                  </div>
                </div>

                <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
                  <div className="p-4 rounded-2xl bg-white/[0.04] border border-white/10 space-y-2.5">
                    <p className="text-xs font-bold text-white flex items-center gap-2">
                      <Gamepad2 className="w-4 h-4 text-sky-400" />
                      <span>
                        {isHu ? "Profil & Kontroller LED szín" : "Profile & Controller LED Color"}
                      </span>
                    </p>
                    <div className="flex flex-wrap gap-2.5">
                      {PROFILE_COLORS.map((hex) => (
                        <button
                          key={hex}
                          onClick={() => {
                            ps5Audio.playSelect();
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
                        <span>{isHu ? "Kontroller hangszóró hangerő" : "Controller Speaker Volume"}</span>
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

                <div className="flex items-center justify-between gap-3 pt-2 border-t border-white/10 flex-wrap">
                  <div>
                    {!mustCreateFirstProfile &&
                      profiles.length > 1 &&
                      profiles.some((p) => p.id === editing.id) && (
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
                    {!mustCreateFirstProfile && (
                      <button
                        onClick={() => setEditing(null)}
                        className="h-11 px-5 rounded-full bg-white/10 hover:bg-white/20 text-white text-xs font-semibold cursor-pointer"
                      >
                        {isHu ? "Mégse" : "Cancel"}
                      </button>
                    )}
                    <button
                      onClick={() => void handleSaveEdit()}
                      className="h-11 px-7 rounded-full bg-white hover:bg-sky-100 text-slate-950 text-xs font-extrabold flex items-center gap-2 cursor-pointer"
                    >
                      <Check className="w-4 h-4" />
                      <span>
                        {mustCreateFirstProfile
                          ? isHu
                            ? "Profil létrehozása és belépés"
                            : "Create Profile & Continue"
                          : isHu
                            ? "Profil mentése"
                            : "Save Profile"}
                      </span>
                    </button>
                  </div>
                </div>

                <div className="flex items-center flex-wrap gap-5 text-[11px] text-white/55">
                  <span className="inline-flex items-center gap-1.5">
                    <PSButtonGlyph button="dpad" size="sm" />
                    <span>{isHu ? "Navigálás minden elemre" : "Navigate all fields"}</span>
                  </span>
                  <span className="inline-flex items-center gap-1.5">
                    <PSButtonGlyph button="cross" size="sm" />
                    <span>{isHu ? "Kiválasztás" : "Select"}</span>
                  </span>
                  {!mustCreateFirstProfile && (
                    <span className="inline-flex items-center gap-1.5">
                      <PSButtonGlyph button="circle" size="sm" />
                      <span>{isHu ? "Mégse" : "Cancel"}</span>
                    </span>
                  )}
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
                        <ProfileAvatar
                          avatarId={prof.avatarEmoji}
                          color={prof.avatarColor}
                          customImagePath={prof.customAvatarPath}
                          name={prof.name}
                          sizeClass="w-20 h-20"
                          roundedClass="rounded-3xl"
                        />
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
