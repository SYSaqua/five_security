<template>
    <section class="flex min-h-0 min-w-0 flex-col">
        <header class="flex h-8 shrink-0 items-center justify-between gap-4 px-3">
            <h2 class="truncate font-semibold">{{ props.title }}</h2>
            <span class="text-muted-foreground shrink-0 tabular-nums">{{ props.meta }}</span>
        </header>
        <slot />
    </section>
</template>

<script setup lang="ts">
const props = defineProps<{ title: string; meta?: string }>();
</script>
