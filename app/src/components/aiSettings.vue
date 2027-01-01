<template>
    <div v-if="ai" class="grid gap-2">
        <p class="text-muted-foreground">{{ L("ai.text") }}</p>

        <div class="grid grid-cols-[10rem_minmax(0,1fr)] items-center gap-x-4 gap-y-1.5">
            <Label for="ai-provider">{{ L("ai.provider") }}</Label>
            <Select :model-value="ai.settings.provider || OFF" @update:model-value="Choose(String($event))">
                <SelectTrigger id="ai-provider" size="sm" class="w-full"><SelectValue /></SelectTrigger>
                <SelectContent position="popper" align="start">
                    <SelectItem :value="OFF">{{ L("ai.none") }}</SelectItem>
                    <SelectItem v-for="p in ai.providers" :key="p.id" :value="p.id">{{ p.name }}</SelectItem>
                </SelectContent>
            </Select>

            <template v-if="provider">
                <template v-for="field in FIELDS" :key="field">
                    <Label :for="`ai-${field}`">{{ L(`ai.${field}`) }}</Label>
                    <Select :model-value="ai.settings[field] || SAME" @update:model-value="Save({ [field]: $event === SAME ? '' : String($event) })">
                        <SelectTrigger :id="`ai-${field}`" size="sm" class="w-full"><SelectValue /></SelectTrigger>
                        <SelectContent position="popper" align="start">
                            <SelectItem v-if="field === 'deep'" :value="SAME">{{ L("ai.same") }}</SelectItem>
                            <SelectItem v-for="m in provider.models" :key="m.id" :value="m.id">{{ L("ai.model_price", { id: m.id, input: Dollars(m.input), output: Dollars(m.output) }) }}</SelectItem>
                        </SelectContent>
                    </Select>
                </template>

                <Label for="ai-tier">{{ L("ai.tier") }}</Label>
                <Select :model-value="ai.settings.free ? 'free' : 'paid'" @update:model-value="Save({ free: $event === 'free' })">
                    <SelectTrigger id="ai-tier" size="sm" class="w-full"><SelectValue /></SelectTrigger>
                    <SelectContent position="popper" align="start">
                        <SelectItem value="paid">{{ L("ai.paid") }}</SelectItem>
                        <SelectItem value="free">{{ L("ai.free") }}</SelectItem>
                    </SelectContent>
                </Select>

                <template v-if="!ai.settings.free">
                    <Label for="ai-limit">{{ L("ai.limit") }}</Label>
                    <Input id="ai-limit" type="number" min="0" max="1000" step="0.5" :model-value="ai.settings.limit" @change="Save({ limit: Number(($event.target as HTMLInputElement).value) })" />
                    <span class="text-muted-foreground">{{ L("ai.spent_label") }}</span>
                    <span>{{ L("ai.spent", { spent: Dollars(ai.spent) }) }}</span>
                </template>

                <Label for="ai-key">{{ L("ai.key") }}</Label>
                <form class="flex gap-1.5" @submit.prevent="Key(key)">
                    <Input id="ai-key" v-model="key" type="password" autocomplete="off" :placeholder="L(saved ? 'ai.key_saved' : 'ai.key_none')" />
                    <Button v-if="saved" type="button" variant="outline" @click="Key('')">{{ L("ai.key_delete") }}</Button>
                    <Button type="submit" :disabled="!key.trim()">{{ L("ai.key_save") }}</Button>
                </form>
            </template>
        </div>

        <p v-if="error" role="alert" class="text-destructive">{{ error }}</p>
        <AiNote />
    </div>
</template>

<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Dollars, LoadAi, Problem, SaveAi, SaveKey, ai, provider } from "../lib/ai";
import type { Settings } from "../lib/ai";
import { L } from "../lib/locale";
import AiNote from "./aiNote.vue";

/** A Select option must not be empty. */
const OFF = "off";
const SAME = "same";
const FIELDS = ["fast", "deep"] as const;

const key = ref("");
const error = ref("");

const saved = computed(() => !!provider.value && ai.value?.keys.includes(provider.value.id));

const Try = async (work: Promise<unknown>) => {
    try {
        await work;
        error.value = "";
    } catch (failure) {
        error.value = Problem(failure);
    }
};

onMounted(() => Try(LoadAi()));

const Save = (change: Partial<Settings>) => (ai.value ? Try(SaveAi({ ...ai.value.settings, ...change })) : undefined);

const Choose = (id: string) => {
    key.value = "";

    return Save({ provider: id === OFF ? "" : id, fast: ai.value?.providers.find((p) => p.id === id)?.models[0].id ?? "", deep: "", free: false });
};

const Key = async (value: string) => {
    if (!provider.value) return;

    await Try(SaveKey(provider.value.id, value));
    key.value = "";
};
</script>
