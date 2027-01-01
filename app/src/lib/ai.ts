import { invoke } from "@tauri-apps/api/core";
import { computed, ref, shallowRef, watch } from "vue";
import { L, language } from "./locale";
import { Key } from "./marks";
import type { Finding, Verdict } from "./report";
import { report, verdicts } from "./scan";

export interface Model {
    id: string;
    input: number;
    output: number;
}

export interface Provider {
    id: string;
    name: string;
    models: Model[];
    links: string[];
}

export interface Settings {
    provider: string;
    fast: string;
    deep: string;
    free: boolean;
    limit: number;
}

interface Ai {
    settings: Settings;
    providers: Provider[];
    keys: string[];
    spent: number;
}

/** Prices in US dollars, 0 if the answer is known. */
export interface Sendable {
    id: number;
    message: string;
    likely: number;
    most: number;
    known: boolean;
}

export interface Drafted {
    model: string;
    items: { Ok?: Sendable; Err?: string }[];
}

/** Same list as `askable` in `engine/src/fix.rs`. */
const NEVER = ["SEC-04", "SEC-06", "SEC-10", "PERF-06", "UNANALYZABLE"];

export const ai = ref<Ai | null>(null);

export const provider = computed(() => ai.value?.providers.find((p) => p.id === ai.value?.settings.provider) ?? null);

export const LoadAi = async () => {
    ai.value = await invoke<Ai>("ai_state");
};

export const SaveAi = async (settings: Settings) => {
    await invoke("ai_save", { settings });
    await LoadAi();
};

export const SaveKey = async (id: string, key: string) => {
    await invoke("key_save", { provider: id, key });
    await LoadAi();
};

/** Most answers cost less than a cent. */
export const Dollars = (usd: number) => usd.toLocaleString(language.value, { minimumFractionDigits: 2, maximumFractionDigits: usd < 0.1 ? 4 : 2 });

/** Rust sends a locale key, with a message after `|`. */
export const Problem = (failure: unknown): string => {
    const [key, ...rest] = String(failure).split("|");

    return L(key, { message: rest.join("|"), name: provider.value?.name ?? "" });
};

export const Askable = (f: Finding) => !!provider.value && !!f.dir && f.line > 0 && !NEVER.includes(f.rule);

/** What the dialog is about to send. */
export const asked = shallowRef<{ findings: Finding[]; deep: boolean; fresh: boolean; answer: string } | null>(null);

export const running = ref<{ done: number; total: number } | null>(null);
export const problem = ref("");
/** How many findings the last run judged, and what it cost. */
export const ran = ref<{ count: number; cost: number } | null>(null);
let stopped = false;

watch(report, () => {
    ran.value = null;
    problem.value = "";
});

export const Stop = () => {
    stopped = true;
    void invoke("ai_stop");
};

export const Run = async (jobs: { finding: Finding; id: number }[], model: string) => {
    const [scanned, spent] = [report.value, ai.value?.spent ?? 0];
    let count = 0;

    stopped = false;
    problem.value = "";
    ran.value = null;

    for (const [done, { finding, id }] of jobs.entries()) {
        running.value = { done, total: jobs.length };

        try {
            const verdict = await invoke<Verdict>("ai_ask", { id });

            if (report.value !== scanned) break;
            verdicts.value = { ...verdicts.value, [Key(finding)]: { ...verdict, id, model } };
            count++;
        } catch (failure) {
            if (failure !== "ai.stopped") problem.value = Problem(failure);
            // Anything else would fail for the next finding as well.
            if (failure !== "ai.unreadable") break;
        }

        if (stopped) break;
    }

    await LoadAi();
    ran.value = { count, cost: Math.max(0, (ai.value?.spent ?? 0) - spent) };
    running.value = null;
};
