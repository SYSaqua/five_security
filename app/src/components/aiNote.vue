<template>
    <div v-if="provider" class="text-muted-foreground">
        <p class="whitespace-pre-line">{{ L(`ai.note.${provider.id}`) }}</p>
        <button
            v-for="url in provider.links"
            :key="url"
            type="button"
            class="text-primary focus-visible:ring-ring block max-w-full truncate rounded-sm text-left outline-none hover:underline focus-visible:ring-2"
            :title="url"
            @click="invoke('open_link', { url })"
        >
            {{ url.replace("https://", "") }}
        </button>
    </div>
</template>

<script setup lang="ts">
import { invoke } from "@tauri-apps/api/core";
import { provider } from "../lib/ai";
import { L } from "../lib/locale";
</script>
