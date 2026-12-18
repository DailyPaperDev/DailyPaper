<script setup lang="ts">
import { onMounted } from "vue";
import SettingsPanel from "../components/settings/SettingsPanel.vue";
import { useSettingsStore } from "../stores/settings";

const settings = useSettingsStore();
onMounted(() => settings.refresh());
</script>

<template>
  <section class="tab-view" id="settings-view" aria-label="设置">
    <SettingsPanel />
  </section>
</template>
