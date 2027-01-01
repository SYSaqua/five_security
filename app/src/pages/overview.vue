<template>
    <div class="flex min-h-0 min-w-0 flex-1 flex-col">
        <div :class="report ? 'flex h-10 shrink-0 items-center gap-4 border-b px-3' : 'm-auto flex w-96 flex-col gap-3'">
            <div class="min-w-0 flex-1">
                <h1 class="truncate font-semibold" :title="root ?? ''">{{ root ?? L("setup.no_folder") }}</h1>
                <p v-if="error" role="alert" class="text-destructive mt-1">{{ error }}</p>
                <p v-else-if="!root" class="text-muted-foreground mt-1">{{ L("setup.folder_hint") }}</p>
            </div>
            <div class="flex gap-2">
                <Button :variant="root ? 'outline' : 'default'" :disabled="busy" @click="Pick">{{ L("setup.pick") }}</Button>
                <Button v-if="root" class="min-w-28" :disabled="busy" @click="Start">
                    <LoaderCircle v-if="busy" class="animate-spin" />
                    {{ L(busy ? "setup.scanning" : "setup.scan") }}
                </Button>
            </div>
        </div>

        <div v-if="report" class="grid min-h-0 flex-1 grid-cols-3 grid-rows-[auto_minmax(16rem,1fr)] overflow-y-auto">
            <Pane :title="L('overview.score')" class="border-r border-b">
                <div class="flex flex-1 items-center justify-evenly">
                    <RingMeter v-for="ring in rings" :key="ring.label" :value="ring.value" :class="ScoreColor(ring.value)">
                        <div class="flex flex-col items-center">
                            <span class="text-foreground text-2xl font-semibold tabular-nums">{{ ring.value }}</span>
                            <span class="text-muted-foreground text-xs">{{ ring.label }}</span>
                        </div>
                    </RingMeter>
                </div>
                <p class="text-muted-foreground px-3 pb-2 text-xs">{{ L("overview.score_hint") }}</p>
            </Pane>

            <Pane v-for="(pane, i) in facts" :key="pane.title" :title="pane.title" :meta="pane.meta" class="border-b" :class="{ 'border-r': !i }">
                <div class="bg-muted mx-3 mb-1.5 flex h-1.5 shrink-0 gap-px overflow-hidden rounded-sm" aria-hidden="true">
                    <i v-for="part in pane.bar.filter((p) => p.value)" :key="part.color" class="bg-current" :class="part.color" :style="{ flexGrow: part.value }"></i>
                </div>
                <dl class="px-3 pb-1.5">
                    <div v-for="row in pane.rows" :key="row.label" class="flex h-6 items-center gap-2 not-first:border-t">
                        <i v-if="row.color" class="size-2 rounded-full bg-current" :class="row.color"></i>
                        <dt class="text-muted-foreground flex-1">{{ row.label }}</dt>
                        <dd class="font-medium tabular-nums">{{ row.value }}</dd>
                    </div>
                </dl>
            </Pane>

            <Pane :title="L('setup.resources')" class="col-span-2 border-r">
                <div class="min-h-0 flex-1 overflow-y-auto" role="region" tabindex="0" :aria-label="L('setup.resources')">
                    <table class="w-full table-fixed tabular-nums">
                        <thead class="text-muted-foreground bg-background sticky top-0 text-xs shadow-[0_1px_0_var(--border)]">
                            <tr class="h-6 *:px-1.5 *:text-right *:font-normal">
                                <th class="pl-3! text-left!">{{ L("overview.name") }}</th>
                                <th class="w-15">{{ L("setup.files") }}</th>
                                <th v-for="severity in SEVERITIES" :key="severity" class="w-14">{{ L(`severity.${severity}`) }}</th>
                                <th class="w-18 pr-3!">{{ L("findings.suspected") }}</th>
                            </tr>
                        </thead>
                        <tbody class="divide-y">
                            <tr v-for="row in resources" :key="row.name" class="h-6 *:px-1.5 *:text-right">
                                <td class="truncate pl-3! text-left!" :title="row.name">
                                    {{ row.name || L("findings.server_folder") }}
                                    <span v-if="row.note" class="text-muted-foreground ml-2 text-xs">{{ row.note }}</span>
                                </td>
                                <td class="text-muted-foreground">{{ row.files || "" }}</td>
                                <td v-for="(count, i) in row.counts" :key="i" class="font-medium last:pr-3!">{{ count || "" }}</td>
                            </tr>
                        </tbody>
                    </table>
                </div>
            </Pane>

            <div class="flex min-h-0 min-w-0 flex-col">
                <Pane :title="L('overview.history')" class="shrink-0 border-b">
                    <div v-if="chart.labels.length > 1" class="flex h-28 px-3 pb-2">
                        <LineChart :values="chart.values" :labels="chart.labels" :class="ScoreColor(score)" />
                    </div>
                    <p v-else class="text-muted-foreground px-3 pb-2">{{ L("overview.history_empty") }}</p>
                </Pane>
                <Pane :title="L('setup.unanalyzable')" class="flex-1">
                    <ul class="min-h-0 flex-1 divide-y overflow-y-auto px-3" tabindex="0" :aria-label="L('setup.unanalyzable')">
                        <li v-for="(finding, i) in unanalyzable" :key="i" class="pb-1.5 not-first:pt-1.5">
                            <div class="break-all">{{ [finding.resource, finding.file].filter(Boolean).join("/") }}</div>
                            <div class="text-muted-foreground text-xs whitespace-pre-line">{{ Detail(finding) }}</div>
                        </li>
                        <li v-if="!unanalyzable.length" class="text-muted-foreground">{{ L("setup.all_analyzable") }}</li>
                    </ul>
                </Pane>
            </div>
        </div>

        <Dialog v-model:open="asking">
            <DialogContent :show-close-button="false">
                <DialogHeader>
                    <DialogTitle>{{ L("consent.title") }}</DialogTitle>
                    <DialogDescription>{{ L("consent.subtitle") }}</DialogDescription>
                </DialogHeader>
                <Label class="items-start leading-normal">
                    <Checkbox v-model="agreed" class="mt-0.5" />
                    {{ L("consent.text") }}
                </Label>
                <DialogFooter>
                    <Button variant="outline" @click="asking = false">{{ L("consent.cancel") }}</Button>
                    <Button :disabled="!agreed" @click="Agree">{{ L("consent.confirm") }}</Button>
                </DialogFooter>
            </DialogContent>
        </Dialog>
    </div>
</template>

<script setup lang="ts">
import { LoaderCircle } from "@lucide/vue";
import { invoke } from "@tauri-apps/api/core";
import { computed, ref } from "vue";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Label } from "@/components/ui/label";
import LineChart from "../components/lineChart.vue";
import Pane from "../components/pane.vue";
import RingMeter from "../components/ringMeter.vue";
import { L, language } from "../lib/locale";
import type { Report } from "../lib/report";
import {
    Confirm,
    Confirmed,
    Detail,
    SEVERITIES,
    SEVERITY_COLOR,
    Scanned,
    active,
    applied,
    duration,
    history,
    performanceScore,
    proven,
    report,
    root,
    score,
} from "../lib/scan";

const CHART_POINTS = 7;

const busy = ref(false);
const error = ref("");
const asking = ref(false);
const agreed = ref(false);

const ScoreColor = (value: number) => (value >= 80 ? "text-emerald-500" : value >= 50 ? "text-amber-400" : "text-red-600");

const rings = computed(() => [
    { label: L("overview.security"), value: score.value },
    { label: L("overview.performance"), value: performanceScore.value },
]);

const unanalyzable = computed(() => report.value?.findings.filter((f) => f.rule === "UNANALYZABLE") ?? []);

const coverage = computed(() => {
    const failed = new Set(unanalyzable.value.map((f) => `${f.resource}/${f.file}`));
    const files = report.value?.resources.flatMap((r) => r.files.map((f) => ({ encrypted: f.encrypted, failed: failed.has(`${r.name}/${f.path}`) }))) ?? [];
    const readable = files.filter((f) => !f.encrypted && !f.failed).length;

    return {
        files: files.length,
        readable,
        encrypted: files.filter((f) => f.encrypted).length,
        share: files.length ? Math.floor((readable / files.length) * 100) : 100,
    };
});

const facts = computed(() => {
    const severities = SEVERITIES.map((severity) => ({
        label: L(`severity.${severity}`),
        value: proven.value.filter((f) => f.severity === severity).length,
        color: SEVERITY_COLOR[severity],
    }));
    const { files, readable, encrypted, share } = coverage.value;

    return [
        {
            title: L("overview.severity"),
            meta: L("overview.open", { count: proven.value.length }),
            bar: severities,
            rows: [...severities, { label: L("findings.suspected"), value: active.value.length - proven.value.length, color: "" }],
        },
        {
            title: L("overview.coverage"),
            meta: (share / 100).toLocaleString(language.value, { style: "percent" }),
            bar: [
                { value: readable, color: "text-emerald-500" },
                { value: files - readable, color: "text-input" },
            ],
            rows: [
                { label: L("setup.resources"), value: report.value?.resources.length ?? 0, color: "" },
                { label: L("setup.files"), value: files, color: "" },
                { label: L("overview.readable"), value: readable, color: "" },
                { label: L("overview.encrypted"), value: encrypted, color: "" },
                { label: L("setup.unanalyzable"), value: unanalyzable.value.length, color: "" },
                { label: L("overview.duration"), value: `${(Math.max(duration.value, 100) / 1000).toLocaleString(language.value, { maximumFractionDigits: 1 })} s`, color: "" },
            ],
        },
    ];
});

const resources = computed(() => {
    const rows = new Map<string, { name: string; files: number; encrypted: number; escrow: boolean; counts: number[] }>();

    const Row = (name: string) => {
        const row = rows.get(name) ?? { name, files: 0, encrypted: 0, escrow: false, counts: Array(SEVERITIES.length + 1).fill(0) };

        rows.set(name, row);

        return row;
    };

    for (const r of report.value?.resources ?? []) {
        const row = Row(r.name);

        row.files += r.files.length;
        row.encrypted += r.files.filter((f) => f.encrypted).length;
        row.escrow ||= r.escrow;
    }

    for (const f of active.value) Row(f.resource).counts[f.certain ? SEVERITIES.indexOf(f.severity) : SEVERITIES.length]++;

    return [...rows.values()]
        .map((row) => ({ ...row, note: row.encrypted ? L("overview.encrypted_count", { count: row.encrypted }) : row.escrow ? L("setup.escrow") : "" }))
        .sort((a, b) => {
            const at = a.counts.findIndex((count, i) => count !== b.counts[i]);

            return at < 0 ? a.name.localeCompare(b.name) : b.counts[at] - a.counts[at];
        });
});

const Day = (at: string) => new Date(at).toLocaleDateString(language.value, { day: "2-digit", month: "2-digit" });

const chart = computed(() => {
    const points = history.value.slice(-CHART_POINTS);
    const labels = points.map((p, i) =>
        i && Day(p.at) === Day(points[i - 1].at) ? new Date(p.at).toLocaleTimeString(language.value, { hour: "2-digit", minute: "2-digit" }) : Day(p.at)
    );

    return { values: points.map((p) => p.score), labels };
});

let picking = false;

const Pick = async () => {
    if (picking) return;

    picking = true;
    const picked = await invoke<string | null>("pick_folder").finally(() => (picking = false));
    if (!picked) return;

    root.value = picked;
    report.value = null;
    applied.value = null;
    error.value = "";
};

const Scan = async () => {
    busy.value = true;
    error.value = "";

    try {
        const began = performance.now();
        const result = await invoke<Report>("scan", { root: root.value });

        Scanned(result, Math.round(performance.now() - began));
    } catch (failure) {
        const message = String(failure);

        report.value = null;
        error.value = message.startsWith("setup.") ? L(message) : L("setup.scan_failed", { message });
    } finally {
        busy.value = false;
    }
};

const Start = () => {
    if (root.value && Confirmed().includes(root.value)) return Scan();

    agreed.value = false;
    asking.value = true;
};

const Agree = () => {
    asking.value = false;
    if (root.value) Confirm(root.value);

    Scan();
};
</script>
