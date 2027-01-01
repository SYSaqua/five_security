<template>
    <div v-if="!report" class="text-muted-foreground flex flex-1 items-center justify-center">{{ L("overview.empty") }}</div>

    <div v-else class="flex min-h-0 min-w-0 flex-1 flex-col">
        <div v-if="applied" role="status" class="bg-accent flex items-center justify-between gap-4 border-b px-3 py-1.5">
            <p class="break-all whitespace-pre-line">{{ L("fix.applied", { file: `${applied.resource}/${applied.file}`, backup: applied.backup, resource: applied.resource }) }}</p>
            <Button variant="outline" :disabled="busy" @click="Undo">{{ L("fix.undo") }}</Button>
        </div>
        <div v-if="running" role="status" class="bg-accent flex items-center justify-between gap-4 border-b px-3 py-1.5">
            <p class="flex items-center gap-2"><LoaderCircle class="size-4 animate-spin" />{{ L("ai.running", { done: running.done + 1, total: running.total }) }}</p>
            <Button variant="outline" @click="Stop">{{ L("ai.stop") }}</Button>
        </div>
        <p v-if="ran" role="status" class="bg-accent border-b px-3 py-1.5">{{ L("ai.ran", { count: ran.count, cost: Dollars(ran.cost) }) }}</p>
        <p v-if="problem" role="alert" class="text-destructive border-b px-3 py-1.5 break-all whitespace-pre-line">{{ problem }}</p>
        <p v-if="scanError" role="alert" class="text-destructive border-b px-3 py-1.5 break-all whitespace-pre-line">{{ scanError }}</p>
        <div class="flex h-10 shrink-0 items-center gap-1.5 border-b px-3">
            <FilterSelect v-model="rule" :label="L('findings.filter_rule')" :options="ruleOptions" />
            <FilterSelect v-model="resource" :label="L('findings.filter_resource')" :options="resourceOptions" />
            <FilterSelect v-model="severity" :label="L('findings.filter_severity')" :options="severityOptions" />
            <FilterSelect v-model="state" :label="L('findings.filter_status')" :options="stateOptions" />
            <FilterSelect v-model="level" :label="L('findings.filter_level')" :options="levelOptions" />
            <Button v-if="unasked.length" variant="outline" class="ml-auto" :disabled="busy || !!running" @click="Check(unasked, false)">{{ L("ai.check_all", { count: unasked.length }) }}</Button>
        </div>

        <div class="flex min-h-0 flex-1">
            <div class="w-2/5 max-w-120 shrink-0 overflow-y-auto border-r">
                <section v-for="group in groups" :key="group.label">
                    <h2 class="bg-background text-muted-foreground sticky top-0 flex h-6 items-center justify-between border-b px-3 text-xs">
                        <span class="inline-flex items-center gap-2">
                            <i class="size-2 rounded-full bg-current" :class="SEVERITY_COLOR[group.severity]"></i>
                            {{ group.label }}
                        </span>
                        <span class="tabular-nums">{{ group.findings.length }}</span>
                    </h2>
                    <div class="divide-y border-b">
                        <button
                            v-for="finding in group.findings"
                            :key="Key(finding)"
                            type="button"
                            class="hover:bg-muted focus-visible:ring-ring aria-pressed:bg-accent flex h-7 w-full items-center gap-3 px-3 text-left outline-none focus-visible:ring-2 focus-visible:ring-inset"
                            :class="{ 'text-muted-foreground': Marked(finding) }"
                            :aria-pressed="finding === selected"
                            :title="Location(finding)"
                            @click="picked = Key(finding)"
                        >
                            <span class="flex min-w-0 flex-1">
                                <span class="truncate">{{ Path(finding) }}</span>
                                <span v-if="finding.line">:{{ finding.line }}</span>
                            </span>
                            <VerdictIcon v-if="verdicts[Key(finding)]" :verdict="verdicts[Key(finding)].verdict" />
                            <span class="text-muted-foreground max-w-1/2 shrink-0 truncate text-xs">{{ L(`rule.${finding.rule}`) }}</span>
                        </button>
                    </div>
                </section>
                <p v-if="!shown.length" class="text-muted-foreground px-3 py-1.5">{{ L("findings.empty") }}</p>
            </div>

            <section v-if="selected" class="flex min-w-0 flex-1 flex-col">
                <header class="flex h-10 shrink-0 items-center justify-between gap-4 border-b px-3">
                    <h1 class="truncate font-semibold" :title="RuleName(selected.rule)">{{ RuleName(selected.rule) }}</h1>
                    <div class="flex gap-1.5">
                        <Button v-if="mark" variant="outline" @click="Reopen(selected)">{{ L("findings.reopen") }}</Button>
                        <template v-else>
                            <Button variant="outline" @click="Ask">{{ L("findings.no_problem") }}</Button>
                            <Button v-if="Askable(selected)" :disabled="busy || !!running" @click="Check([selected], true)">{{ L(verdict ? "ai.again" : "ai.check") }}</Button>
                        </template>
                    </div>
                </header>

                <div class="flex min-h-0 flex-1 flex-col gap-2.5 overflow-y-auto px-3 py-2">
                    <p class="max-w-[80ch] whitespace-pre-line">{{ Detail(selected).replace(/ (Recommendation|Empfehlung):/, "\n$1:") }}</p>

                    <dl class="[&_dt]:text-muted-foreground grid shrink-0 grid-cols-[6rem_minmax(0,1fr)] gap-y-0.5">
                        <dt>{{ L("findings.filter_severity") }}</dt>
                        <dd><SeverityLabel :severity="selected.severity" /></dd>
                        <dt>{{ L("findings.filter_level") }}</dt>
                        <dd>{{ L(selected.certain ? "findings.certain" : "findings.suspected_hint") }}</dd>
                        <dt>{{ L("findings.location") }}</dt>
                        <dd class="break-all">{{ Location(selected) }}</dd>
                        <template v-if="way.length">
                            <dt>{{ L("findings.way") }}</dt>
                            <dd class="break-all whitespace-pre-line">{{ way.join("\n→ ") }}</dd>
                        </template>
                        <template v-if="mark">
                            <dt>{{ L("findings.status_no_problem") }}</dt>
                            <dd class="whitespace-pre-line">{{ L("findings.marked", { at: new Date(mark.at).toLocaleString(language, { dateStyle: "medium", timeStyle: "short" }), reason: mark.reason }) }}</dd>
                        </template>
                        <template v-if="profile">
                            <dt>{{ L("findings.known") }}</dt>
                            <dd>{{ L(`known.${selected.rule}`) }}</dd>
                            <dt>{{ L("findings.source") }}</dt>
                            <dd>
                                <button
                                    v-for="url in profile.links"
                                    :key="url"
                                    type="button"
                                    class="text-primary focus-visible:ring-ring block max-w-full truncate rounded-sm text-left outline-none hover:underline focus-visible:ring-2"
                                    :title="url"
                                    @click="Open(url)"
                                >
                                    {{ url.replace("https://", "") }}
                                </button>
                            </dd>
                        </template>
                    </dl>

                    <AiVerdict v-if="verdict" :verdict="verdict" :key="verdict.id" :busy="busy || !!running" @apply="Apply" @answer="Check([selected], true, $event)" />

                    <CodeView
                        v-if="selected.snippet"
                        class="shrink-0"
                        :code="selected.snippet"
                        :start="selected.start"
                        :mark="[selected.line]"
                        :language="Language(selected.file)"
                        :class="SEVERITY_COLOR[selected.severity]"
                    />

                    <template v-if="profile?.file">
                        <template v-for="[label, code] in [['findings.bad', profile.bad], ['findings.good', profile.good]]" :key="label">
                            <h2 class="text-muted-foreground shrink-0">{{ L(label) }}</h2>
                            <CodeView class="shrink-0" :code="code.trimEnd()" :start="1" :language="Language(profile.file)" />
                        </template>
                    </template>
                </div>
            </section>
        </div>

        <Dialog v-model:open="asking">
            <DialogContent :show-close-button="false">
                <form class="grid gap-4" @submit.prevent="Confirm">
                    <DialogHeader>
                        <DialogTitle>{{ L("findings.reason_title") }}</DialogTitle>
                        <DialogDescription>{{ L("findings.reason_subtitle") }}</DialogDescription>
                    </DialogHeader>
                    <Input v-model="reason" :placeholder="L('findings.reason_placeholder')" :aria-label="L('findings.reason_subtitle')" />
                    <DialogFooter>
                        <Button type="button" variant="outline" @click="asking = false">{{ L("findings.cancel") }}</Button>
                        <Button type="submit" :disabled="!reason.trim()">{{ L("findings.confirm") }}</Button>
                    </DialogFooter>
                </form>
            </DialogContent>
        </Dialog>

        <AiDialog />
    </div>
</template>

<script setup lang="ts">
import { LoaderCircle } from "@lucide/vue";
import { invoke } from "@tauri-apps/api/core";
import { computed, onMounted, ref } from "vue";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import profiles from "../../../knowledge/rules.json";
import AiDialog from "../components/aiDialog.vue";
import AiVerdict from "../components/aiVerdict.vue";
import CodeView from "../components/codeView.vue";
import FilterSelect from "../components/filterSelect.vue";
import SeverityLabel from "../components/severityLabel.vue";
import VerdictIcon from "../components/verdictIcon.vue";
import { Askable, Dollars, LoadAi, Problem, Stop, asked, problem, ran, running } from "../lib/ai";
import { L, language } from "../lib/locale";
import { Key } from "../lib/marks";
import type { DiffLine, Finding, Report, RuleProfile, Severity } from "../lib/report";
import { Detail, IsOpen, Mark, MoveMarks, Reopen, SEVERITIES, SEVERITY_COLOR, Scanned, active, applied, report, root, statuses, verdicts } from "../lib/scan";

const ALL = "*";
/** A Select option must not be empty, and no folder is named ".". */
const SERVER = ".";

const rule = ref(ALL);
const resource = ref(ALL);
const severity = ref(ALL);
const state = ref("open");
const level = ref(ALL);
const picked = ref<string | null>(null);
const asking = ref(false);
const reason = ref("");

const findings = computed(() => report.value?.findings ?? []);

const Path = (f: Finding) => (f.resource ? `${f.resource}/${f.file}` : f.file);

const Location = (f: Finding) => (f.line ? `${Path(f)}:${f.line}` : Path(f));

const Language = (file: string) => (file.endsWith(".lua") ? "lua" : file.endsWith(".js") ? "javascript" : "plaintext");

const RuleName = (rule: string) => (rule === "UNANALYZABLE" ? L(`rule.${rule}`) : `${rule} ${L(`rule.${rule}`)}`);

const Options = (all: string, values: string[], label: (value: string) => string) => {
    const counts = new Map<string, number>();

    for (const value of values) counts.set(value, (counts.get(value) ?? 0) + 1);

    return [
        { value: ALL, label: all, count: values.length },
        ...[...counts].map(([value, count]) => ({ value, label: label(value), count })),
    ];
};

const ruleOptions = computed(() => Options(L("findings.all_rules"), findings.value.map((f) => f.rule).sort(), RuleName));

const resourceOptions = computed(() =>
    Options(L("findings.all_resources"), findings.value.map((f) => f.resource || SERVER).sort(), (value) => (value === SERVER ? L("findings.server_folder") : value))
);

const severityOptions = computed(() =>
    Options(
        L("findings.all_severities"),
        findings.value.map((f) => f.severity).sort((a, b) => SEVERITIES.indexOf(a) - SEVERITIES.indexOf(b)),
        (value) => L(`severity.${value}`)
    )
);

const Marked = (f: Finding) => !!statuses.value[Key(f)];

const stateOptions = computed(() => [
    { value: ALL, label: L("findings.all_status"), count: findings.value.length },
    { value: "open", label: L("findings.status_open"), count: active.value.length },
    { value: "no_problem", label: L("findings.status_no_problem"), count: findings.value.filter(Marked).length },
]);

const levelOptions = computed(() => [
    { value: ALL, label: L("findings.all_levels"), count: findings.value.length },
    { value: "certain", label: L("findings.certain"), count: findings.value.filter((f) => f.certain).length },
    { value: "suspected", label: L("findings.suspected"), count: findings.value.filter((f) => !f.certain).length },
]);

const shown = computed(() =>
    findings.value
        .filter(
            (f) =>
                (rule.value === ALL || f.rule === rule.value) &&
                (resource.value === ALL || (f.resource || SERVER) === resource.value) &&
                (severity.value === ALL || f.severity === severity.value) &&
                (level.value === ALL || f.certain === (level.value === "certain")) &&
                (state.value === ALL || (state.value === "open" ? IsOpen(f) || (rule.value === f.rule && !Marked(f)) : Marked(f)))
        )
        .sort(
            (a, b) =>
                Number(b.certain) - Number(a.certain) ||
                SEVERITIES.indexOf(a.severity) - SEVERITIES.indexOf(b.severity) ||
                a.resource.localeCompare(b.resource) ||
                a.file.localeCompare(b.file) ||
                a.line - b.line
        )
);

const groups = computed(() => {
    const out: { label: string; severity: Severity; findings: Finding[] }[] = [];

    for (const f of shown.value) {
        const label = L(f.certain ? `severity.${f.severity}` : "findings.group_suspected", { severity: L(`severity.${f.severity}`) });

        if (out.at(-1)?.label !== label) out.push({ label, severity: f.severity, findings: [] });
        out.at(-1)!.findings.push(f);
    }

    return out;
});

const selected = computed(() => findings.value.find((f) => Key(f) === picked.value) ?? shown.value[0] ?? null);

const way = computed(() => {
    const f = selected.value;
    const places = f?.entry ? [f.entry, ...(f.path.length ? f.path : [f])].map((place) => Location({ ...f, ...place })) : [];
    const steps = places.filter((place, index) => place !== places[index - 1]);

    return steps.length > 1 ? steps : [];
});

const profile = computed(() => (profiles as unknown as Record<string, RuleProfile | undefined>)[selected.value?.rule ?? ""]);

const Open = (url: string) => invoke("open_link", { url });

const mark = computed(() => (selected.value ? statuses.value[Key(selected.value)] : undefined));

const Ask = () => {
    reason.value = "";
    asking.value = true;
};

const Confirm = () => {
    if (!selected.value || !reason.value.trim()) return;

    Mark(selected.value, reason.value.trim());
    asking.value = false;
};

const busy = ref(false);
const scanError = ref("");

onMounted(LoadAi);

const Check = (findings: Finding[], deep: boolean, answer = "") => {
    asked.value = { findings, deep, answer, fresh: deep && !!verdict.value };
};

const unasked = computed(() => shown.value.filter((f) => Askable(f) && !verdicts.value[Key(f)]));

const verdict = computed(() => (selected.value ? verdicts.value[Key(selected.value)] : undefined));

const Rescan = async (fixed?: string) => {
    const [folder, began] = [root.value, performance.now()];

    scanError.value = "";

    try {
        const result = await invoke<Report>("scan", { root: folder });

        if (folder === root.value) Scanned(result, Math.round(performance.now() - began), fixed);
    } catch (failure) {
        scanError.value = L("fix.rescan", { message: String(failure) });
    }
};

const Apply = async () => {
    const [finding, id, fix] = [selected.value, verdict.value?.id, verdict.value?.fix];
    if (!finding || !fix) return;

    busy.value = true;
    scanError.value = "";

    try {
        const backup = await invoke<string>("fix_apply", { id });

        applied.value = { dir: finding.dir, resource: finding.resource, file: fix.file, backup, start: fix.start, diff: fix.diff };
        MoveMarks(finding.dir, fix.file, fix.start, fix.diff);
        await Rescan(finding.dir);
    } catch (failure) {
        scanError.value = Problem(failure);
    } finally {
        busy.value = false;
    }
};

const Undo = async () => {
    busy.value = true;

    try {
        await invoke("fix_undo");

        if (applied.value) {
            const { dir, file, start, diff } = applied.value;
            const swapped = diff.map(([tag, text]): DiffLine => [tag === "-" ? "+" : tag === "+" ? "-" : tag, text]);

            MoveMarks(dir, file, start, swapped);
        }

        const fixed = applied.value?.dir;

        applied.value = null;
        await Rescan(fixed);
    } catch (failure) {
        scanError.value = Problem(failure);
    } finally {
        busy.value = false;
    }
};
</script>
