import React from "react";
import { Sparkles, Wrench, Zap, Palette, ShieldCheck, Layers } from "lucide-react";

interface ChangelogViewProps {
  notes: string;
  language?: "en" | "hu" | string;
  compact?: boolean;
}

interface ParsedSection {
  title: string;
  kind: "feat" | "fix" | "perf" | "ui" | "sec" | "info";
  items: string[];
}

function classifyKind(text: string): ParsedSection["kind"] {
  const l = text.toLowerCase();
  if (l.includes("fix") || l.includes("javít") || l.includes("bug") || l.includes("hiba")) {
    return "fix";
  }
  if (l.includes("perf") || l.includes("teljesítm") || l.includes("fps") || l.includes("speed")) {
    return "perf";
  }
  if (l.includes("ui") || l.includes("design") || l.includes("dizájn") || l.includes("theme") || l.includes("wallpaper")) {
    return "ui";
  }
  if (l.includes("security") || l.includes("jogi") || l.includes("legal") || l.includes("driver")) {
    return "sec";
  }
  if (l.includes("feat") || l.includes("újdonság") || l.includes("new") || l.includes("highlight")) {
    return "feat";
  }
  return "info";
}

function cleanLine(raw: string): string {
  return raw
    .replace(/\[build-num:\d+\]/gi, "")
    .replace(/\[build:[0-9a-f]+\]/gi, "")
    .replace(/`([^`]+)`/g, "$1")
    .replace(/\*\*([^*]+)\*\*/g, "$1")
    .trim();
}

function parseChangelog(notes: string, isHu: boolean): { summaryLines: string[]; sections: ParsedSection[] } {
  const lines = notes.split(/\r?\n/);
  const summaryLines: string[] = [];
  const sections: ParsedSection[] = [];
  let current: ParsedSection | null = null;

  for (const raw of lines) {
    const trimmed = raw.trim();
    if (!trimmed) continue;
    // Strip internal updater metadata lines cleanly
    if (/^\[build-num:/i.test(trimmed) || /^Commit:\s*`?[0-9a-f]{7,40}`?$/i.test(trimmed)) {
      continue;
    }

    if (trimmed.startsWith("## ") || trimmed.startsWith("### ")) {
      const heading = cleanLine(trimmed.replace(/^#{2,3}\s+/, ""));
      if (!heading) continue;
      current = {
        title: heading,
        kind: classifyKind(heading),
        items: [],
      };
      sections.push(current);
      continue;
    }

    if (/^[-*•]\s+/.test(trimmed)) {
      const body = cleanLine(trimmed.replace(/^[-*•]\s+/, ""));
      if (!body) continue;
      if (!current) {
        current = {
          title: isHu ? "Változások és fejlesztések" : "Highlights & Changes",
          kind: classifyKind(body),
          items: [],
        };
        sections.push(current);
      }
      current.items.push(body);
      continue;
    }

    const cleaned = cleanLine(trimmed);
    if (!cleaned) continue;
    if (cleaned.toLowerCase().startsWith("changes:")) {
      const rest = cleaned.slice("changes:".length).trim();
      if (rest) {
        if (!current) {
          current = {
            title: isHu ? "Kiadási újdonságok" : "Release Highlights",
            kind: classifyKind(rest),
            items: [],
          };
          sections.push(current);
        }
        // Split comma / semicolon / bullet lists into clean bullet points
        const parts = rest
          .split(/\s*[•|]\s*|\s*;\s*/)
          .map((p) => p.trim())
          .filter(Boolean);
        current.items.push(...parts);
      }
      continue;
    }

    if (!current) {
      summaryLines.push(cleaned);
    } else {
      current.items.push(cleaned);
    }
  }

  return { summaryLines, sections };
}

function badgeMeta(kind: ParsedSection["kind"], isHu: boolean) {
  switch (kind) {
    case "feat":
      return {
        label: isHu ? "ÚJDONSÁG" : "NEW",
        cls: "bg-sky-500/20 border-sky-400/40 text-sky-200",
        Icon: Sparkles,
        dot: "bg-sky-400",
      };
    case "fix":
      return {
        label: isHu ? "JAVÍTÁS" : "FIX",
        cls: "bg-emerald-500/20 border-emerald-400/40 text-emerald-200",
        Icon: Wrench,
        dot: "bg-emerald-400",
      };
    case "perf":
      return {
        label: isHu ? "TELJESÍTMÉNY" : "PERF",
        cls: "bg-amber-500/20 border-amber-400/40 text-amber-200",
        Icon: Zap,
        dot: "bg-amber-400",
      };
    case "ui":
      return {
        label: isHu ? "UI / DIZÁJN" : "UI / UX",
        cls: "bg-fuchsia-500/20 border-fuchsia-400/40 text-fuchsia-200",
        Icon: Palette,
        dot: "bg-fuchsia-400",
      };
    case "sec":
      return {
        label: isHu ? "RENDSZER" : "SYSTEM",
        cls: "bg-indigo-500/20 border-indigo-400/40 text-indigo-200",
        Icon: ShieldCheck,
        dot: "bg-indigo-400",
      };
    default:
      return {
        label: isHu ? "FRISSÍTÉS" : "UPDATE",
        cls: "bg-white/12 border-white/20 text-white/85",
        Icon: Layers,
        dot: "bg-sky-300",
      };
  }
}

export const ChangelogView: React.FC<ChangelogViewProps> = ({
  notes,
  language = "en",
  compact = false,
}) => {
  const isHu = language === "hu";
  const { summaryLines, sections } = React.useMemo(
    () => parseChangelog(notes || "", isHu),
    [notes, isHu],
  );

  if (summaryLines.length === 0 && sections.length === 0) {
    return (
      <p className="text-xs text-white/55">
        {isHu ? "Nincs részletes változásnapló ehhez a kiadáshoz." : "No release notes available."}
      </p>
    );
  }

  return (
    <div className={compact ? "space-y-2.5" : "space-y-4"}>
      {summaryLines.length > 0 && (
        <div className="space-y-1">
          {summaryLines.map((line, idx) => (
            <p
              key={idx}
              className={
                idx === 0
                  ? `${compact ? "text-xs" : "text-sm"} font-semibold text-white/95`
                  : `${compact ? "text-[11px]" : "text-xs"} text-white/70 leading-relaxed`
              }
            >
              {line}
            </p>
          ))}
        </div>
      )}

      {sections.map((sec, sIdx) => {
        const meta = badgeMeta(sec.kind, isHu);
        const Icon = meta.Icon;
        return (
          <div
            key={`${sec.title}-${sIdx}`}
            className={`rounded-2xl bg-white/[0.045] border border-white/10 ${
              compact ? "p-3 space-y-2" : "p-4 space-y-2.5"
            }`}
          >
            <div className="flex items-center gap-2 flex-wrap">
              <span
                className={`inline-flex items-center gap-1 px-2 py-0.5 rounded-full border text-[10px] font-bold uppercase tracking-wider ${meta.cls}`}
              >
                <Icon className="w-3 h-3" />
                <span>{meta.label}</span>
              </span>
              <h4 className={`${compact ? "text-xs" : "text-sm"} font-semibold text-white`}>
                {sec.title}
              </h4>
            </div>

            {sec.items.length > 0 && (
              <ul className="space-y-1.5 pl-1">
                {sec.items.map((item, iIdx) => (
                  <li
                    key={iIdx}
                    className={`flex items-start gap-2.5 ${
                      compact ? "text-[11px]" : "text-xs"
                    } text-white/82 leading-relaxed`}
                  >
                    <span
                      className={`w-1.5 h-1.5 rounded-full mt-1.5 shrink-0 ${meta.dot}`}
                    />
                    <span>{item}</span>
                  </li>
                ))}
              </ul>
            )}
          </div>
        );
      })}
    </div>
  );
};
