<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { pdfFileUrl } from "../../services/pdf";
import { useContentStore } from "../../stores/content";
import { usePdfStore } from "../../stores/pdf";
import { useUiStore } from "../../stores/ui";

const ui = useUiStore();
const content = useContentStore();
const pdf = usePdfStore();

const paperId = computed(() => ui.pdfViewerId);
const paper = computed(() => paperId.value ? content.paperById(paperId.value) : null);
const title = computed(() => paper.value?.shortTitle || paper.value?.title || "本地 PDF");
const url = computed(() => paperId.value ? pdfFileUrl(paperId.value) : "");
const fileName = computed(() => pdf.localPdf(paperId.value || "")?.fileName || "dailypaper.pdf");
const loading = ref(true);
const error = ref("");

async function check(): Promise<void> {
  error.value = "";
  loading.value = true;
  if (!paperId.value) return;
  try {
    const response = await fetch(url.value, { method: "HEAD", cache: "no-store" });
    if (!response.ok) {
      throw new Error(response.status === 404 ? "本地 PDF 不存在，可先下载开放获取 PDF" : `加载失败（HTTP ${response.status}）`);
    }
  } catch (cause) {
    error.value = cause instanceof Error ? cause.message : "本地 PDF 加载失败";
  } finally {
    loading.value = false;
  }
}

function close(): void {
  ui.closePdfViewer();
}

function onKey(event: KeyboardEvent): void {
  if (event.key === "Escape") close();
}

watch(paperId, () => { void check(); }, { immediate: true });
onMounted(() => document.addEventListener("keydown", onKey));
onBeforeUnmount(() => document.removeEventListener("keydown", onKey));
</script>

<template>
  <div class="pdf-overlay" id="pdf-viewer" role="dialog" aria-modal="true" :aria-label="`PDF 查看器：${title}`">
    <div class="pdf-overlay-bar">
      <div class="pdf-overlay-heading">
        <button type="button" class="text-btn" id="pdf-close-btn" @click="close">← 返回</button>
        <span class="pdf-overlay-name">{{ title }}</span>
      </div>
      <div class="pdf-overlay-actions">
        <a :href="url" target="_blank" rel="noopener noreferrer" class="text-btn" id="pdf-new-window">新窗口打开 ↗</a>
        <a :href="url" :download="fileName" class="text-btn" id="pdf-download-link">下载</a>
      </div>
    </div>
    <div class="pdf-overlay-body">
      <div v-if="loading" class="pdf-overlay-hint" id="pdf-loading">正在检查本地 PDF…</div>
      <div v-else-if="error" class="pdf-overlay-hint is-error" id="pdf-error" role="alert">
        {{ error }}
        <button type="button" class="text-btn" @click="check">重试</button>
      </div>
      <iframe v-else :src="url" class="pdf-frame" :title="`PDF：${title}`"></iframe>
    </div>
  </div>
</template>
