import { computed, ref } from "vue";
import { L } from "./locale";
import { Key, Move } from "./marks";
import type { DiffLine, Finding, Report, Severity, Verdict } from "./report";

export const root = ref<string | null>(null);
export const report = ref<Report | null>(null);
export const duration = ref(0);

export const applied = ref<{ dir: string; resource: string; file: string; backup: string; start: number; diff: DiffLine[] } | null>(null);

export interface Status {
    reason: string;
    at: string;
}

export const statuses = ref<Record<string, Status>>({});
/** What the AI said, by `Key`. Lives until the next scan. */
export const verdicts = ref<Record<string, Verdict>>({});
export const history = ref<{ at: string; score: number }[]>([]);

const CONSENT_KEY = "consent";
const AI_CONSENT_KEY = "ai-consent";
const STATUS_KEY = "status:";
const HISTORY_KEY = "history:";
const HISTORY_MAX = 30;

const Load = <T,>(key: string, fallback: T): T => {
    try {
        return (JSON.parse(localStorage.getItem(key) ?? "null") as T | null) ?? fallback;
    } catch {
        return fallback;
    }
};

const Save = (key: string, value: unknown) => {
    try {
        localStorage.setItem(key, JSON.stringify(value));
    } catch {
    }
};

export const Confirmed = (): string[] => Load<string[]>(CONSENT_KEY, []);

export const Confirm = (folder: string) => Save(CONSENT_KEY, [...Confirmed(), folder]);

/** The user may give code of this folder to this provider. The free plan has other terms, so it counts on its own. */
export const Allowed = (provider: string) => Load<string[]>(AI_CONSENT_KEY, []).includes(`${provider}|${root.value}`);

export const Allow = (provider: string) => Save(AI_CONSENT_KEY, [...Load<string[]>(AI_CONSENT_KEY, []), `${provider}|${root.value}`]);

export const SEVERITIES: Severity[] = ["Critical", "High", "Medium", "Low", "Info"];

export const SEVERITY_COLOR: Record<Severity, string> = {
    Critical: "text-red-600",
    High: "text-orange-500",
    Medium: "text-amber-400",
    Low: "text-sky-500",
    Info: "text-muted-foreground",
};

const WEIGHT: Record<Severity, number> = { Critical: 0.25, High: 0.1, Medium: 0.03, Low: 0.01, Info: 0 };

export const IsOpen = (f: Finding) => f.rule !== "UNANALYZABLE" && !statuses.value[Key(f)];

export const active = computed(() => report.value?.findings.filter(IsOpen) ?? []);

export const proven = computed(() => active.value.filter((f) => f.certain));

export const Detail = (f: Finding): string => {
    const text = L(f.detail);
    if (text !== f.detail || f.rule !== "UNANALYZABLE") return text;

    return L(f.line ? "unanalyzable.syntax" : "unanalyzable.other", { line: f.line, message: f.detail });
};

const Score = (prefix: string) =>
    computed(() => Math.round(100 * proven.value.filter((f) => f.rule.startsWith(prefix)).reduce((rest, f) => rest * (1 - WEIGHT[f.severity]), 1)));

export const score = Score("SEC-");
export const performanceScore = Score("PERF-");

/** With `fixed`, only the resource in that folder has changed since the last scan. */
export const Scanned = (result: Report, ms: number, fixed?: string) => {
    verdicts.value = fixed === undefined ? {} : Object.fromEntries(Object.entries(verdicts.value).filter(([key]) => key.split("|")[1] !== fixed));
    report.value = result;
    duration.value = ms;
    statuses.value = Load(STATUS_KEY + root.value, {});
    history.value = [...Load<{ at: string; score: number }[]>(HISTORY_KEY + root.value, []), { at: new Date().toISOString(), score: score.value }].slice(-HISTORY_MAX);
    Save(HISTORY_KEY + root.value, history.value);
};

export const Mark = (f: Finding, reason: string) => {
    statuses.value = { ...statuses.value, [Key(f)]: { reason, at: new Date().toISOString() } };
    Save(STATUS_KEY + root.value, statuses.value);
};

export const MoveMarks = (dir: string, file: string, start: number, diff: DiffLine[]) => {
    statuses.value = Move(statuses.value, dir, file, start, diff);
    Save(STATUS_KEY + root.value, statuses.value);
};

export const Reopen = (f: Finding) => {
    const rest = { ...statuses.value };

    delete rest[Key(f)];
    statuses.value = rest;
    Save(STATUS_KEY + root.value, rest);
};

export const ClearData = () => {
    try {
        for (const key of Object.keys(localStorage)) {
            if (key === CONSENT_KEY || key === AI_CONSENT_KEY || key.startsWith(STATUS_KEY) || key.startsWith(HISTORY_KEY)) localStorage.removeItem(key);
        }
    } catch {
    }

    report.value = null;
    statuses.value = {};
    verdicts.value = {};
    history.value = [];
};

export const Counters = (app: string) => {
    const rules: Record<string, Record<Severity | "no_problem", number>> = {};

    for (const f of report.value?.findings ?? []) {
        const counts = (rules[f.rule] ??= { Critical: 0, High: 0, Medium: 0, Low: 0, Info: 0, no_problem: 0 });

        counts[f.severity]++;
        if (statuses.value[Key(f)]) counts.no_problem++;
    }

    return {
        app,
        exported: new Date().toISOString(),
        resources: report.value?.resources.length ?? 0,
        files: report.value?.resources.reduce((sum, r) => sum + r.files.length, 0) ?? 0,
        duration_ms: duration.value,
        rules,
    };
};
