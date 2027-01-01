<template>
    <div class="bg-muted/40 overflow-x-auto rounded-lg border py-2 font-mono text-xs leading-relaxed">
        <div
            v-for="(html, index) in lines"
            :key="index"
            class="flex min-w-max pr-3"
            :class="{ 'bg-current/10': props.mark.includes(props.start + index) }"
        >
            <span class="text-muted-foreground w-12 shrink-0 pr-3 text-right select-none">{{ props.start + index }}</span>
            <!-- hljs escapes the source, so only its own spans reach the DOM. -->
            <code class="text-foreground whitespace-pre" v-html="html"></code>
        </div>
    </div>
</template>

<script setup lang="ts">
import { computed } from "vue";
import hljs from "highlight.js/lib/core";
import javascript from "highlight.js/lib/languages/javascript";
import lua from "highlight.js/lib/languages/lua";
import plaintext from "highlight.js/lib/languages/plaintext";

hljs.registerLanguage("lua", lua);
hljs.registerLanguage("javascript", javascript);
hljs.registerLanguage("plaintext", plaintext);

const props = withDefaults(
    defineProps<{ code: string; start: number; mark?: number[]; language?: "lua" | "javascript" | "plaintext" }>(),
    { mark: () => [], language: "plaintext" }
);

const lines = computed(() => props.code.split("\n").map((line) => hljs.highlight(line, { language: props.language, ignoreIllegals: true }).value));
</script>
