<template>
    <div class="flex min-h-0 flex-1 gap-3 text-xs">
        <div class="text-muted-foreground flex flex-col justify-between pb-6 text-right tabular-nums" aria-hidden="true">
            <span v-for="tick in TICKS" :key="tick">{{ tick }}</span>
        </div>
        <div class="flex min-w-0 flex-1 flex-col gap-2 py-2">
            <div class="relative min-h-0 flex-1" role="img" :aria-label="summary">
                <i v-for="tick in TICKS" :key="tick" class="bg-border absolute inset-x-0 h-px" :style="{ top: `${100 - tick}%` }"></i>
                <svg class="absolute inset-0 size-full overflow-visible" viewBox="0 0 100 100" preserveAspectRatio="none" fill="none">
                    <polyline :points="line" stroke="currentColor" stroke-width="2" stroke-linejoin="round" vector-effect="non-scaling-stroke" />
                </svg>
                <i
                    v-for="(dot, index) in dots"
                    :key="index"
                    class="absolute size-1.5 -translate-1/2 rounded-full bg-current"
                    :style="{ left: `${dot.x}%`, top: `${dot.y}%` }"
                    :title="`${props.labels[index]}: ${props.values[index]}`"
                ></i>
            </div>
            <div class="text-muted-foreground flex justify-between">
                <span v-for="(label, index) in props.labels" :key="index">{{ label }}</span>
            </div>
        </div>
    </div>
</template>

<script setup lang="ts">
import { computed } from "vue";

const props = defineProps<{ values: number[]; labels: string[] }>();

const TICKS = [100, 50, 0];

const dots = computed(() => props.values.map((value, i) => ({ x: (i / (props.values.length - 1)) * 100, y: 100 - value })));

const line = computed(() => dots.value.map((d) => `${d.x},${d.y}`).join(" "));

const summary = computed(() => props.values.map((value, i) => `${props.labels[i]}: ${value}`).join(", "));
</script>
