<template>
    <component :is="ICON[verdict]" class="size-4 shrink-0" role="img" :aria-label="L(`verdict.${verdict}`)" />
</template>

<script setup lang="ts">
import { CircleAlert, CircleCheck, CircleQuestionMark } from "@lucide/vue";
import { L } from "../lib/locale";
import type { Verdict } from "../lib/report";

defineProps<{ verdict: Verdict["verdict"] }>();

const ICON = { confirmed: CircleAlert, false_alarm: CircleCheck, unclear: CircleQuestionMark };
</script>
