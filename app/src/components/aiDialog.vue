<template>
    <Dialog :open="!!asked" @update:open="asked = null">
        <DialogContent class="max-h-[calc(100vh-2rem)] overflow-y-auto sm:max-w-3xl">
            <DialogHeader>
                <DialogTitle>{{ L("ai.send_title", { name: provider?.name ?? "" }) }}</DialogTitle>
                <DialogDescription>{{ L("ai.send_text") }}</DialogDescription>
            </DialogHeader>

            <p v-if="drafted" class="text-muted-foreground">{{ L("ai.send_count", { count: jobs.length, model: drafted.model }) }}<br />{{ cost }}</p>
            <div v-if="drafted" class="overflow-auto rounded-lg border" :class="allowed ? 'max-h-[50vh]' : 'max-h-[25vh]'">
                <details v-for="row in rows" :key="Key(row.finding)" :open="rows.length === 1" class="border-b last:border-b-0">
                    <summary class="focus-visible:ring-ring cursor-pointer truncate px-3 py-1 outline-none focus-visible:ring-2 focus-visible:ring-inset">
                        {{ row.finding.rule }} {{ row.finding.resource }}/{{ row.finding.file }}:{{ row.finding.line }}
                        <span v-if="row.error" class="text-muted-foreground">{{ L("ai.not_sent") }}</span>
                    </summary>
                    <p v-if="row.error" class="text-muted-foreground px-3 pb-2">{{ row.error }}</p>
                    <pre v-else tabindex="0" class="bg-muted/40 overflow-x-auto p-3 font-mono text-xs leading-relaxed">{{ row.message }}</pre>
                </details>
            </div>
            <template v-if="asked && !allowed">
                <AiNote />
                <Label class="flex items-start gap-2"><Checkbox v-model="agreed" />{{ L("ai.consent", { name: provider?.name ?? "" }) }}</Label>
            </template>
            <p v-if="error" role="alert" class="text-destructive whitespace-pre-line">{{ error }}</p>

            <DialogFooter>
                <Button variant="outline" @click="asked = null">{{ L("findings.cancel") }}</Button>
                <Button :disabled="!jobs.length || !(allowed || agreed)" @click="Send">{{ L("ai.send") }}</Button>
            </DialogFooter>
        </DialogContent>
    </Dialog>
</template>

<script setup lang="ts">
import { invoke } from "@tauri-apps/api/core";
import { computed, ref, watch } from "vue";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Label } from "@/components/ui/label";
import { Dollars, Problem, Run, ai, asked, provider } from "../lib/ai";
import type { Drafted } from "../lib/ai";
import { L, language } from "../lib/locale";
import { Key } from "../lib/marks";
import type { Finding } from "../lib/report";
import { Allow, Allowed, root } from "../lib/scan";
import AiNote from "./aiNote.vue";

const drafted = ref<Drafted | null>(null);
const sent = ref<Finding[]>([]);
const error = ref("");
const agreed = ref(false);
const allowed = ref(false);

const plan = computed(() => `${provider.value?.id}${ai.value?.settings.free ? " free" : ""}`);

watch(asked, async (ask) => {
    drafted.value = null;
    error.value = "";
    agreed.value = false;
    allowed.value = Allowed(plan.value);
    if (!ask) return;

    sent.value = ask.findings;

    try {
        const targets = sent.value.map((f) => ({ dir: f.dir, file: f.file, rule: f.rule, detail: f.detail, line: f.line, answer: ask.answer }));
        const result = await invoke<Drafted>("ai_draft", { root: root.value, targets, deep: ask.deep, fresh: ask.fresh, language: language.value });

        if (asked.value === ask) drafted.value = result;
    } catch (failure) {
        if (asked.value === ask) error.value = Problem(failure);
    }
});

const rows = computed(() =>
    sent.value.map((finding, index) => {
        const item = drafted.value?.items[index];

        return { finding, id: item?.Ok?.id, message: item?.Ok?.message, error: item?.Err && Problem(item.Err) };
    })
);

const jobs = computed(() => rows.value.flatMap(({ finding, id }) => (id === undefined ? [] : [{ finding, id }])));

const cost = computed(() => {
    const items = drafted.value?.items.flatMap((item) => item.Ok ?? []) ?? [];
    const known = items.filter((item) => item.known).length;
    const Sum = (key: "likely" | "most") => Dollars(items.reduce((sum, item) => sum + item[key], 0));
    const { free, limit } = ai.value!.settings;
    const text = free ? L("ai.cost_free") : L("ai.cost", { likely: Sum("likely"), most: Sum("most"), spent: Dollars(ai.value!.spent), limit: Dollars(limit) });

    return known ? `${text} ${L("ai.known", { count: known })}` : text;
});

const Send = () => {
    if (!allowed.value) Allow(plan.value);

    void Run(jobs.value, drafted.value?.model ?? "");
    asked.value = null;
};
</script>
