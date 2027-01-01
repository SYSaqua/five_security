<template>
    <div class="min-w-0 flex-1 divide-y overflow-y-auto *:grid *:grid-cols-[6rem_minmax(0,38rem)_auto] *:items-start *:justify-start *:gap-4 *:px-3 *:py-2.5">
        <section>
            <h2 class="font-semibold">{{ L("settings.language") }}</h2>
            <Select v-model="language">
                <SelectTrigger size="sm" class="w-40" :aria-label="L('settings.language')"><SelectValue /></SelectTrigger>
                <SelectContent position="popper" align="start">
                    <SelectItem v-for="(entry, id) in LANGUAGES" :key="id" :value="id">{{ entry.name }}</SelectItem>
                </SelectContent>
            </Select>
        </section>

        <section>
            <h2 class="font-semibold">{{ L("settings.export") }}</h2>
            <div>
                <p class="text-muted-foreground">{{ L("settings.export_text") }}</p>
                <p v-if="exportNote" role="status" class="mt-1" :class="exportFailed ? 'text-destructive' : 'text-emerald-700'">{{ L(exportNote) }}</p>
            </div>
            <Button variant="outline" :disabled="!report || busy" @click="Export">{{ L("settings.export_button") }}</Button>
        </section>

        <section>
            <h2 class="font-semibold">{{ L("settings.ai") }}</h2>
            <!-- A Select keeps the text its options had at first. -->
            <AiSettings :key="language" />
        </section>

        <section>
            <h2 class="font-semibold">{{ L("settings.data") }}</h2>
            <div>
                <p class="text-muted-foreground">{{ L("settings.data_text") }}</p>
                <p v-if="deleted" role="status" class="mt-1 text-emerald-700">{{ L("settings.deleted") }}</p>
                <p v-if="deleteError" role="alert" class="text-destructive mt-1">{{ deleteError }}</p>
            </div>
            <Button variant="destructive" @click="asking = true">{{ L("settings.delete") }}</Button>
        </section>

        <section>
            <h2 class="font-semibold">{{ L("settings.version") }}</h2>
            <p class="text-muted-foreground tabular-nums">{{ version }}</p>
        </section>

        <AlertDialog v-model:open="asking">
            <AlertDialogContent>
                <AlertDialogHeader>
                    <AlertDialogTitle>{{ L("settings.delete_title") }}</AlertDialogTitle>
                    <AlertDialogDescription>{{ L("settings.delete_subtitle") }}</AlertDialogDescription>
                </AlertDialogHeader>
                <AlertDialogFooter>
                    <AlertDialogCancel>{{ L("settings.cancel") }}</AlertDialogCancel>
                    <AlertDialogAction variant="destructive" @click="Delete">{{ L("settings.confirm") }}</AlertDialogAction>
                </AlertDialogFooter>
            </AlertDialogContent>
        </AlertDialog>
    </div>
</template>

<script setup lang="ts">
import { getVersion } from "@tauri-apps/api/app";
import { invoke } from "@tauri-apps/api/core";
import { onMounted, ref } from "vue";
import {
    AlertDialog,
    AlertDialogAction,
    AlertDialogCancel,
    AlertDialogContent,
    AlertDialogDescription,
    AlertDialogFooter,
    AlertDialogHeader,
    AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { Button } from "@/components/ui/button";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import AiSettings from "../components/aiSettings.vue";
import { LoadAi, Problem, SaveKey, ai } from "../lib/ai";
import { L, LANGUAGES, language } from "../lib/locale";
import { ClearData, Counters, report } from "../lib/scan";

const version = ref("–");
const busy = ref(false);
const exportNote = ref("");
const exportFailed = ref(false);
const asking = ref(false);
const deleted = ref(false);
const deleteError = ref("");

onMounted(async () => {
    version.value = await getVersion().catch(() => "–");
});

const Export = async () => {
    busy.value = true;
    exportNote.value = "";

    try {
        const saved = await invoke<boolean>("save_export", { contents: JSON.stringify(Counters(version.value), null, 2) });

        exportNote.value = saved ? "settings.exported" : "";
        exportFailed.value = false;
    } catch (failure) {
        exportNote.value = L("settings.export_failed", { message: String(failure) });
        exportFailed.value = true;
    } finally {
        busy.value = false;
    }
};

const Delete = async () => {
    deleted.value = false;
    deleteError.value = "";
    ClearData();

    try {
        for (const id of ai.value?.keys ?? []) await SaveKey(id, "");

        await invoke("ai_clear");
        await LoadAi();
        deleted.value = !ai.value?.keys.length;
    } catch (failure) {
        deleteError.value = L("settings.delete_failed", { message: Problem(failure) });
    }
};
</script>
