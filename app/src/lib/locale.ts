import { useLocalStorage } from "@vueuse/core";
import { watchEffect } from "vue";
import de from "../locale/de.json";
import en from "../locale/en.json";

/** The keys also format dates and numbers. Same list as `Language` in `src-tauri/src/ai/judge.rs`. */
export const LANGUAGES: Record<"en-GB" | "de-DE", { name: string; texts: Record<string, string> }> = {
    "en-GB": { name: "English", texts: en },
    "de-DE": { name: "Deutsch", texts: de },
};

export const language = useLocalStorage<keyof typeof LANGUAGES>("language", "en-GB");

watchEffect(() => {
    document.documentElement.lang = language.value;
});

export const L = (key: string, vars?: Record<string, string | number>): string => {
    const value = LANGUAGES[language.value].texts[key] ?? key;

    if (!vars) return value;

    return value.replace(/\{(\w+)\}/g, (match, name: string) => String(vars[name] ?? match));
};
