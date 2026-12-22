import { en, type TranslationDict } from "./en";
import { hu } from "./hu";

export function getTranslations(lang: "en" | "hu" | string): TranslationDict {
  return lang === "hu" ? hu : en;
}
