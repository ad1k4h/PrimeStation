export type SeasonId = "winter" | "spring" | "summer" | "autumn";
export type HolidayId =
  | "st_nicholas"
  | "advent"
  | "christmas"
  | "new_year"
  | "valentines"
  | "halloween"
  | null;

export interface SmartGreeting {
  headline: string;
  quip: string;
  seasonId: SeasonId;
  holidayId: HolidayId;
  badgeEmoji: string;
  badgeLabel: string;
  badgeStyle: string;
  suggestedAnim: "winter_snow" | "sakura_petals" | "stardust" | "autumn_leaves";
}

export function getCurrentSeason(now: Date = new Date()): SeasonId {
  const m = now.getMonth() + 1; // 1..12
  if (m === 12 || m <= 2) return "winter";
  if (m >= 3 && m <= 5) return "spring";
  if (m >= 6 && m <= 8) return "summer";
  return "autumn";
}

export function getCurrentHoliday(now: Date = new Date()): HolidayId {
  const m = now.getMonth() + 1;
  const d = now.getDate();

  if (m === 12 && d >= 5 && d <= 7) return "st_nicholas";
  if (m === 12 && d >= 23 && d <= 26) return "christmas";
  if ((m === 12 && d >= 27) || (m === 1 && d <= 3)) return "new_year";
  if (m === 12 && d >= 1 && d <= 22) return "advent";
  if (m === 2 && d >= 13 && d <= 15) return "valentines";
  if ((m === 10 && d >= 28) || (m === 11 && d === 1)) return "halloween";
  return null;
}

/**
 * Generates an accurate, witty, bilingual time-of-day + seasonal + holiday greeting.
 * Handles late-night hours (00:00–04:59) naturally ("Szép estét" / "Megint hajnalig kockulunk?")
 * instead of awkwardly saying "Good morning" at 00:04!
 */
export function getSmartGreeting(lang: "en" | "hu", now: Date = new Date()): SmartGreeting {
  const hr = now.getHours();
  const daySeed = now.getDate() + now.getHours();
  const seasonId = getCurrentSeason(now);
  const holidayId = getCurrentHoliday(now);
  const pick = <T,>(arr: T[]): T => arr[Math.abs(daySeed) % arr.length];

  const isHu = lang === "hu";

  let headline: string;
  let timeQuip: string;

  if (hr >= 0 && hr < 5) {
    // 00:00 – 04:59: Late night / Dawn gamers (NEVER says "Jó reggelt" at 00:04!)
    headline = isHu ? "Szép estét" : "Good evening";
    timeQuip = isHu
      ? pick([
          "Megint hajnalig kockulunk? 🎮",
          "Csak még egy kör, aztán tényleg alvás... ugye?",
          "Az éjszaka a gamereké — jó játékot!",
          "Éjjeli bagoly mód bekapcsolva. Merülj el!",
        ])
      : pick([
          "Gaming till sunrise again? 🎮",
          "Just one more match, then sleep... right?",
          "Quiet night, peak immersion — enjoy the run!",
          "Night owl mode engaged. Have an epic session!",
        ]);
  } else if (hr >= 5 && hr < 12) {
    headline = isHu ? "Jó reggelt" : "Good morning";
    timeQuip = isHu
      ? pick([
          "Kávé bekészítve, kontroller feltöltve?",
          "Friss reggel, új küldetések várnak.",
          "Indítsuk be a napot egy gyors menettel!",
        ])
      : pick([
          "Coffee poured, controller charged?",
          "Fresh morning, new worlds await.",
          "Kick off the day with a quick session!",
        ]);
  } else if (hr >= 12 && hr < 18) {
    headline = isHu ? "Szép délutánt" : "Good afternoon";
    timeQuip = isHu
      ? pick([
          "Ideális idő egy kis kikapcsolódásra.",
          "Mivel pörgetjük meg a délutánt?",
          "Dőlj hátra — jöhet a kanapés konzolélmény.",
        ])
      : pick([
          "Prime time to drop into a game.",
          "What are we playing this afternoon?",
          "Kick back — pure living-room console vibes.",
        ]);
  } else {
    // 18:00 – 23:59
    headline = isHu ? "Szép estét" : "Good evening";
    timeQuip = isHu
      ? pick([
          "Indulhat az esti menet? 🎮",
          "Kanapé, kontroller, teljes kikapcsolódás.",
          "Melyik világba merülünk el ma este?",
        ])
      : pick([
          "Ready for tonight's session? 🎮",
          "Couch, controller, pure console gaming.",
          "Which world are we diving into tonight?",
        ]);
  }

  let badgeEmoji = "❄️";
  let badgeLabel = "";
  let badgeStyle = "bg-sky-500/20 border-sky-400/35 text-sky-200";
  let holidayQuip: string | null = null;

  if (holidayId === "christmas") {
    badgeEmoji = "🎄";
    badgeLabel = isHu ? "Boldog Karácsonyt!" : "Merry Christmas!";
    badgeStyle = "bg-rose-500/22 border-rose-400/40 text-rose-100";
    holidayQuip = isHu
      ? "Ünnepi kockulás, téli hangulat és nulla stressz."
      : "Festive gaming, cozy winter vibes & zero stress.";
  } else if (holidayId === "st_nicholas") {
    badgeEmoji = "🎅";
    badgeLabel = isHu ? "Boldog Mikulást!" : "Happy St. Nicholas!";
    badgeStyle = "bg-red-500/22 border-red-400/40 text-red-100";
    holidayQuip = isHu
      ? "Reméljük a csizmába került pár új játék is!"
      : "Hope your boots are packed with fresh games!";
  } else if (holidayId === "advent") {
    badgeEmoji = "🕯️";
    badgeLabel = isHu ? "Adventi időszak" : "Advent Season";
    badgeStyle = "bg-amber-500/22 border-amber-400/40 text-amber-100";
    holidayQuip = isHu
      ? "Ünnepi fények, meleg tea és esti gaming."
      : "Warm lights, hot cocoa & cozy evening gaming.";
  } else if (holidayId === "new_year") {
    badgeEmoji = "🎆";
    badgeLabel = isHu ? "Boldog Új Évet!" : "Happy New Year!";
    badgeStyle = "bg-violet-500/25 border-violet-400/45 text-violet-100";
    holidayQuip = isHu
      ? "Új év, friss backlog, új kedvencek!"
      : "New year, fresh backlog, epic new worlds!";
  } else if (holidayId === "valentines") {
    badgeEmoji = "💖";
    badgeLabel = isHu ? "Boldog Valentin-napot!" : "Happy Valentine's!";
    badgeStyle = "bg-pink-500/25 border-pink-400/45 text-pink-100";
  } else if (holidayId === "halloween") {
    badgeEmoji = "🎃";
    badgeLabel = isHu ? "Boldog Halloweent!" : "Spooky Halloween!";
    badgeStyle = "bg-orange-500/25 border-orange-400/45 text-orange-100";
    holidayQuip = isHu
      ? "Készen állsz pár hátborzongató játékra?"
      : "Ready for some spooky late-night horror games?";
  } else if (seasonId === "winter") {
    badgeEmoji = "❄️";
    badgeLabel = isHu ? "Téli szezon" : "Winter Season";
    badgeStyle = "bg-cyan-500/20 border-cyan-300/35 text-cyan-100";
  } else if (seasonId === "spring") {
    badgeEmoji = "🌸";
    badgeLabel = isHu ? "Tavaszi szezon" : "Spring Season";
    badgeStyle = "bg-pink-500/20 border-pink-300/35 text-pink-100";
  } else if (seasonId === "summer") {
    badgeEmoji = "☀️";
    badgeLabel = isHu ? "Nyári szezon" : "Summer Season";
    badgeStyle = "bg-amber-500/20 border-amber-300/35 text-amber-100";
  } else {
    badgeEmoji = "🍂";
    badgeLabel = isHu ? "Őszi szezon" : "Autumn Season";
    badgeStyle = "bg-orange-500/20 border-orange-300/35 text-orange-100";
  }

  const suggestedAnim =
    seasonId === "winter"
      ? "winter_snow"
      : seasonId === "spring"
        ? "sakura_petals"
        : seasonId === "autumn"
          ? "autumn_leaves"
          : "stardust";

  // Combine witty time quip with seasonal/holiday flair cleanly
  const quip =
    hr >= 0 && hr < 5
      ? timeQuip
      : holidayQuip && daySeed % 2 === 0
        ? holidayQuip
        : timeQuip;

  return {
    headline,
    quip,
    seasonId,
    holidayId,
    badgeEmoji,
    badgeLabel,
    badgeStyle,
    suggestedAnim,
  };
}
