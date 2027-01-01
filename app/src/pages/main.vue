<template>
    <Tabs v-model="view" :unmount-on-hide="false" class="h-full gap-0">
        <header class="flex h-10 shrink-0 items-center justify-center border-b">
            <TabsList variant="line" class="p-0 group-data-horizontal/tabs:h-7">
                <TabsTrigger
                    v-for="tab in VIEWS"
                    :key="tab.value"
                    :value="tab.value"
                    class="hover:bg-muted data-active:text-primary data-active:hover:text-primary h-7 flex-none rounded-lg px-3 after:hidden"
                    :class="{ 'bg-accent!': view === tab.value }"
                >
                    <component :is="tab.icon" class="size-3.5" />
                    {{ L(`view.${tab.value}`) }}
                </TabsTrigger>
            </TabsList>
        </header>

        <TabsContent v-for="tab in VIEWS" :key="tab.value" :value="tab.value" class="flex min-h-0 min-w-0">
            <component :is="tab.page" />
        </TabsContent>
    </Tabs>
</template>

<script setup lang="ts">
import { ChartPie, Settings as SettingsIcon, ShieldAlert } from "@lucide/vue";
import { ref } from "vue";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { L } from "../lib/locale";
import Findings from "./findings.vue";
import Overview from "./overview.vue";
import Settings from "./settings.vue";

const VIEWS = [
    { value: "overview", icon: ChartPie, page: Overview },
    { value: "findings", icon: ShieldAlert, page: Findings },
    { value: "settings", icon: SettingsIcon, page: Settings },
];

const view = ref("overview");
</script>
