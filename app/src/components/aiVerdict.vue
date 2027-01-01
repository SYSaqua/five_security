<template>
    <section class="bg-muted/40 grid shrink-0 gap-2 rounded-lg border p-3">
        <h2 class="flex items-center gap-2 font-semibold"><VerdictIcon :verdict="verdict.verdict" />{{ L("verdict.title", { verdict: L(`verdict.${verdict.verdict}`) }) }}</h2>
        <p class="max-w-[80ch] whitespace-pre-line">{{ verdict.reason }}</p>

        <dl class="[&_dt]:text-muted-foreground grid grid-cols-[6rem_minmax(0,1fr)] gap-y-0.5">
            <template v-if="verdict.attack">
                <dt>{{ L("verdict.attack") }}</dt>
                <dd>{{ verdict.attack }}</dd>
            </template>
            <template v-if="verdict.lines.length">
                <dt>{{ L("verdict.lines") }}</dt>
                <dd class="break-all">{{ verdict.lines.map((l) => `${l.file}:${l.line}`).join(", ") }}</dd>
            </template>
            <template v-if="verdict.missing.length">
                <dt>{{ L("verdict.missing") }}</dt>
                <dd class="whitespace-pre-line">{{ verdict.missing.join("\n") }}</dd>
            </template>
        </dl>

        <form v-if="verdict.missing.length" class="flex gap-1.5" @submit.prevent="emit('answer', answer.trim())">
            <Input v-model="answer" class="bg-background" :placeholder="L('verdict.answer')" :aria-label="L('verdict.answer')" />
            <Button type="submit" variant="outline" :disabled="busy || !answer.trim()">{{ L("ai.again") }}</Button>
        </form>

        <template v-if="verdict.fix">
            <p class="break-all">{{ L("fix.result_title", { file: verdict.fix.file }) }}</p>
            <DiffView class="bg-background max-h-[50vh]" :diff="verdict.fix.diff" :start="verdict.fix.start" />
            <p class="text-muted-foreground max-w-[80ch]">{{ L("fix.result_text") }}</p>
            <div><Button :disabled="busy" @click="emit('apply')">{{ L("fix.apply") }}</Button></div>
        </template>
        <p v-else-if="verdict.fix_error" class="text-muted-foreground">{{ L(verdict.fix_error) }}</p>

        <p class="text-muted-foreground">{{ L("verdict.hint", { model: verdict.model }) }}</p>
    </section>
</template>

<script setup lang="ts">
import { ref } from "vue";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { L } from "../lib/locale";
import type { Verdict } from "../lib/report";
import DiffView from "./diffView.vue";
import VerdictIcon from "./verdictIcon.vue";

defineProps<{ verdict: Verdict; busy: boolean }>();

const emit = defineEmits<{ apply: []; answer: [text: string] }>();

const answer = ref("");
</script>
