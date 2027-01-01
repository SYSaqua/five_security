<template>
    <span class="inline-flex items-center gap-2">
        <i class="size-2 shrink-0 rounded-full bg-current" :class="SEVERITY_COLOR[props.severity]"></i>
        {{ L(`severity.${props.severity}`) }}
    </span>
</template>

<script setup lang="ts">
import { L } from "../lib/locale";
import type { Severity } from "../lib/report";
import { SEVERITY_COLOR } from "../lib/scan";

const props = defineProps<{ severity: Severity }>();
</script>
