<template>
    <div class="bg-muted/40 overflow-auto rounded-lg border py-2 font-mono text-xs leading-relaxed">
        <div v-for="(row, index) in rows" :key="index" class="flex min-w-max pr-3" :class="TONE[row.tag]">
            <span class="text-muted-foreground w-12 shrink-0 pr-3 text-right select-none">{{ row.line ?? "" }}</span>
            <span class="w-4 shrink-0">{{ row.tag }}</span>
            <code class="whitespace-pre">{{ row.text }}</code>
        </div>
    </div>
</template>

<script setup lang="ts">
import { computed } from "vue";
import type { DiffLine } from "../lib/report";

const props = defineProps<{ diff: DiffLine[]; start: number }>();

const CONTEXT = 3;

const TONE: Record<string, string> = { "-": "bg-red-500/10 text-red-800", "+": "bg-emerald-500/10 text-emerald-800", " ": "", "…": "text-muted-foreground" };

const rows = computed(() => {
    const out: { tag: string; text: string; line?: number }[] = [];
    let line = props.start;

    props.diff.forEach(([tag, text], index) => {
        const near = props.diff.slice(Math.max(0, index - CONTEXT), index + CONTEXT + 1).some(([other]) => other !== " ");
        const number = tag === "+" ? undefined : line++;

        if (near) out.push({ tag, text, line: number });
        else if (out.length && out.at(-1)!.tag !== "…") out.push({ tag: "…", text: "" });
    });

    return out.at(-1)?.tag === "…" ? out.slice(0, -1) : out;
});
</script>
