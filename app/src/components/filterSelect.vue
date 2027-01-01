<template>
    <Select v-model="model">
        <SelectTrigger size="sm" class="min-w-0 flex-auto rounded-lg" :aria-label="props.label">
            <SelectValue class="min-w-0"><span class="truncate">{{ current }}</span></SelectValue>
        </SelectTrigger>
        <SelectContent position="popper" align="start">
            <SelectItem v-for="option in props.options" :key="option.value" :value="option.value">{{ Text(option) }}</SelectItem>
        </SelectContent>
    </Select>
</template>

<script setup lang="ts">
import { computed } from "vue";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";

export interface FilterOption {
    value: string;
    label: string;
    count: number;
}

const props = defineProps<{ label: string; options: FilterOption[] }>();
const model = defineModel<string>({ required: true });

const Text = (option: FilterOption) => `${option.label} (${option.count})`;

const current = computed(() => {
    const option = props.options.find((o) => o.value === model.value);

    return option ? Text(option) : "";
});
</script>
