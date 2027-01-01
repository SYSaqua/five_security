<template>
    <div class="relative flex size-28 shrink-0 items-center justify-center">
        <svg class="absolute inset-0 size-full" viewBox="0 0 42 42" fill="none" stroke-width="3" stroke-linecap="round" aria-hidden="true">
            <circle class="stroke-muted" cx="21" cy="21" :r="RADIUS" :stroke-dasharray="`${ARC} ${CIRCUMFERENCE}`" transform="rotate(135 21 21)" />
            <circle
                v-if="props.value > 0"
                stroke="currentColor"
                cx="21"
                cy="21"
                :r="RADIUS"
                :stroke-dasharray="`${(ARC * props.value) / 100} ${CIRCUMFERENCE}`"
                transform="rotate(135 21 21)"
            />
        </svg>
        <slot />
    </div>
</template>

<script setup lang="ts">
const props = defineProps<{ value: number }>();

const RADIUS = 19;
const CIRCUMFERENCE = 2 * Math.PI * RADIUS;
const ARC = CIRCUMFERENCE * 0.75;
</script>
