import { defineStore } from "pinia";
import { computed, nextTick, reactive, ref } from "vue";
import { paperAnchorTop, restorePaperAnchor } from "../domain";
import { downloadPaperPdfApi, getPdfSettingsApi, savePdfSettingsApi } from "../services/pdf";
import type { LocalPdf } from "../types/api";
import { useContentStore } from "./content";
import { useUiStore } from "./ui";

export const usePdfStore = defineStore("pdf", () => {
  const content = useContentStore();
  const ui = useUiStore();

  const autoDownload = ref(true);
  const dir = ref("");
  const downloadingIds = reactive(new Set<string>());
  const statusText = computed(() => (
    `自动下载${autoDownload.value ? "已开启" : "已关闭"} · ${dir.value || "默认目录"}`
  ));

  function localPdf(paperId: string): LocalPdf | null {
    return content.localPdf(paperId);
  }

  function open(paperId: string): void {
    ui.openPdfViewer(paperId);
  }

  async function refresh(): Promise<void> {
    try {
      const settings = await getPdfSettingsApi();
      autoDownload.value = settings.autoDownload;
      dir.value = settings.dir;
    } catch (error) {
      ui.showToast(`读取 PDF 设置失败：${error instanceof Error ? error.message : String(error)}`, true);
    }
  }

  async function setAutoDownload(enabled: boolean): Promise<void> {
    try {
      const settings = await savePdfSettingsApi(enabled);
      autoDownload.value = settings.autoDownload;
      dir.value = settings.dir;
      ui.showToast(settings.autoDownload ? "已开启自动下载 PDF" : "已关闭自动下载 PDF");
    } catch (error) {
      ui.showToast(`保存 PDF 设置失败：${error instanceof Error ? error.message : String(error)}`, true);
    }
  }

  async function download(paperId: string): Promise<void> {
    if (downloadingIds.has(paperId)) return;
    downloadingIds.add(paperId);
    const anchorTop = paperAnchorTop(paperId);
    try {
      const result = await downloadPaperPdfApi(paperId);
      if (result.localPdf) content.setLocalPdf(paperId, result.localPdf);
      await nextTick();
      restorePaperAnchor(paperId, anchorTop);
      ui.showToast(result.cached ? "本地 PDF 已存在" : "PDF 已下载到本地");
      if (result.localPdf) ui.openPdfViewer(paperId);
    } catch (error) {
      await nextTick();
      restorePaperAnchor(paperId, anchorTop);
      ui.showToast(`PDF 下载失败：${error instanceof Error ? error.message : String(error)}`, true);
    } finally {
      downloadingIds.delete(paperId);
    }
  }

  return { autoDownload, dir, downloadingIds, statusText, localPdf, open, refresh, setAutoDownload, download };
});
