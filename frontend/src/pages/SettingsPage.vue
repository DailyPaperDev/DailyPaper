<script setup lang="ts">
import { computed, nextTick, onMounted, ref } from "vue";
import {
  PROVIDER_OPTIONS,
  providerOption,
  switchProviderDefaults,
  type ProviderType,
} from "../domain/providers";
import { getLocalPathsApi } from "../services/paths";
import { useAppStore } from "../stores/app";
import { useCollectorStore } from "../stores/collector";
import { useContentStore } from "../stores/content";
import { useOnboardingStore } from "../stores/onboarding";
import { usePdfStore } from "../stores/pdf";
import { useReadingStore } from "../stores/reading";
import { useSettingsStore } from "../stores/settings";
import type { AiProvider, PathsResponse } from "../types/api";

const app = useAppStore();
const content = useContentStore();
const settings = useSettingsStore();
const collector = useCollectorStore();
const pdf = usePdfStore();
const onboarding = useOnboardingStore();
const reading = useReadingStore();

const showJournals = ref(false);
const showProviderForm = ref(false);
const localPaths = ref<PathsResponse | null>(null);
const editing = ref<AiProvider | null>(null);
const previousType = ref<ProviderType>("openai-compatible");
const form = ref({
  name: "",
  providerType: "openai-compatible" as ProviderType,
  baseUrl: "",
  model: "",
  apiKey: "",
  isDefault: false,
});

const isNew = computed(() => editing.value === null);
const modelHint = computed(() => providerOption(form.value.providerType).modelHint);
const coreJournals = computed(() => collector.journalGroups.core);
const extendedJournals = computed(() => collector.journalGroups.extended);
const selectedCount = computed(() => collector.selectedJournals.length);

onMounted(async () => {
  await Promise.all([settings.refresh(), collector.refresh(true), collector.refreshJournals(), pdf.refresh()]);
  if (!settings.activeProvider?.configured) startCreate();
  void getLocalPathsApi().then((info) => { localPaths.value = info; });
  if (reading.pendingTranslationPaperId) {
    await nextTick();
    document.getElementById("ai-api-key-input")?.focus();
  }
});

function onAutoDownloadChange(event: Event): void {
  const target = event.target as HTMLInputElement;
  void pdf.setAutoDownload(target.checked);
}

function resetForm(provider: AiProvider | null): void {
  if (provider) {
    editing.value = provider;
    previousType.value = provider.providerType;
    form.value = {
      name: provider.name,
      providerType: provider.providerType,
      baseUrl: provider.baseUrl,
      model: provider.model,
      apiKey: "",
      isDefault: provider.isDefault,
    };
  } else {
    const active = settings.activeProvider;
    const type = active?.providerType || "openai-compatible";
    editing.value = null;
    previousType.value = type;
    form.value = {
      name: active?.name || "AI 翻译",
      providerType: type,
      baseUrl: active?.baseUrl || providerOption(type).baseUrl,
      model: "",
      apiKey: "",
      isDefault: !active || active.isDefault,
    };
  }
  showProviderForm.value = true;
}

function startCreate(): void {
  resetForm(null);
}

function startEdit(provider: AiProvider): void {
  resetForm(provider);
}

function cancelForm(): void {
  showProviderForm.value = false;
  editing.value = null;
  form.value.apiKey = "";
}

function onProviderTypeChange(): void {
  const next = form.value.providerType;
  const defaults = switchProviderDefaults(previousType.value, next, form.value.baseUrl, form.value.model);
  form.value.baseUrl = defaults.baseUrl;
  form.value.model = defaults.model;
  previousType.value = next;
}

async function submitProvider(): Promise<void> {
  const ok = isNew.value
    ? await settings.create({ ...form.value })
    : await settings.update(editing.value!.id, { ...form.value });
  if (ok) {
    showProviderForm.value = false;
    editing.value = null;
    form.value.apiKey = "";
  }
}

function failText(source: { source: string; error: string | null }): string {
  return `${source.source} 采集失败：${source.error || "未知错误"}`;
}
</script>

<template>
  <section class="tab-view" id="settings-view" aria-label="设置">
    <div class="settings-stack">
      <div class="settings-panel" id="collector-settings">
        <div class="settings-head">
          <h2 class="section-title">论文采集</h2>
          <button
            type="button"
            class="text-btn"
            id="toggle-journals-btn"
            @click="showJournals = !showJournals"
          >{{ showJournals ? "收起期刊" : `期刊 ${selectedCount}/${collector.availableJournals.length}` }}</button>
        </div>
        <p class="settings-status" id="collector-status">{{ collector.statusText }}</p>
        <p class="settings-status">每日 {{ collector.status?.scheduledHour ?? 6 }}:00 自动采集，也可手动触发。</p>
        <p
          v-for="source in collector.failedSources"
          :key="source.source"
          class="settings-status settings-error"
          role="status"
        >{{ failText(source) }}</p>
        <div class="settings-actions">
          <button
            type="button"
            class="primary-btn"
            id="collect-apply-btn"
            :disabled="collector.running"
            @click="collector.trigger(true)"
          >{{ collector.running ? "采集中…" : "立即采集" }}</button>
          <button
            type="button"
            class="text-btn"
            id="collect-preview-btn"
            :disabled="collector.running"
            @click="collector.trigger(false)"
          >仅预览</button>
        </div>
        <div v-if="showJournals" class="collector-journals">
          <template v-if="coreJournals.length">
            <p class="journal-group-title">核心期刊</p>
            <div class="collector-journal-list">
              <label v-for="name in coreJournals" :key="name" class="collector-journal-item">
                <input type="checkbox" :value="name" v-model="collector.selectedJournals">
                <span>{{ name }}</span>
              </label>
            </div>
          </template>
          <template v-if="extendedJournals.length">
            <p class="journal-group-title">扩展期刊</p>
            <div class="collector-journal-list">
              <label v-for="name in extendedJournals" :key="name" class="collector-journal-item">
                <input type="checkbox" :value="name" v-model="collector.selectedJournals">
                <span>{{ name }}</span>
              </label>
            </div>
          </template>
          <div class="settings-actions">
            <button type="button" class="text-btn" @click="collector.selectAll()">全选</button>
            <button type="button" class="text-btn" @click="collector.selectCore()">仅核心</button>
            <button type="button" class="text-btn" @click="collector.clearJournals()">清空</button>
            <span class="settings-spacer"></span>
            <button type="button" class="primary-btn" id="save-journals-btn" @click="collector.saveJournals()">保存期刊</button>
          </div>
        </div>
      </div>

      <div class="settings-panel" id="ai-settings-form">
        <div class="settings-head">
          <h2 class="section-title">AI 翻译</h2>
          <button v-if="!showProviderForm" type="button" class="text-btn" @click="startCreate">配置 / 添加</button>
        </div>
        <p class="settings-status" id="ai-settings-status">{{ settings.statusText }}</p>

        <div v-if="settings.providers.length && !showProviderForm" class="provider-list">
          <div v-for="provider in settings.providers" :key="provider.id" class="provider-row provider-row-compact">
            <div class="provider-main">
              <span class="provider-name">
                {{ provider.name }}
                <span v-if="provider.isDefault" class="provider-badge">默认</span>
              </span>
              <span class="provider-meta">{{ provider.model }} · {{ provider.configured ? `Key ${provider.apiKeyHint}` : "未配置 Key" }}</span>
            </div>
            <div class="provider-actions">
              <button v-if="!provider.isDefault" type="button" class="text-btn" @click="settings.setDefault(provider.id)">设为默认</button>
              <button type="button" class="text-btn" @click="settings.test(provider.id)">测试</button>
              <button type="button" class="text-btn" @click="startEdit(provider)">编辑</button>
              <button type="button" class="text-btn" @click="settings.remove(provider.id)">删除</button>
            </div>
          </div>
        </div>

        <form v-if="showProviderForm" id="provider-form" class="provider-form" @submit.prevent="submitProvider">
          <h3 class="provider-form-title">{{ isNew ? "配置 AI 翻译" : `编辑 ${editing?.name}` }}</h3>
          <div class="provider-grid">
            <label>
              服务类型
              <select v-model="form.providerType" class="provider-select" @change="onProviderTypeChange">
                <option v-for="option in PROVIDER_OPTIONS" :key="option.value" :value="option.value">
                  {{ option.label }}
                </option>
              </select>
            </label>
            <label>
              模型
              <input v-model="form.model" type="text" spellcheck="false" :placeholder="modelHint">
            </label>
            <label>
              API Key {{ editing?.configured ? "（留空保留）" : "" }}
              <input
                id="ai-api-key-input"
                v-model="form.apiKey"
                type="password"
                autocomplete="off"
                spellcheck="false"
                placeholder="输入 API Key"
              >
            </label>
            <label>
              显示名称
              <input v-model="form.name" type="text" placeholder="例如 DeepSeek / OpenAI">
            </label>
          </div>
          <details class="advanced-details">
            <summary>高级设置</summary>
            <label>
              Base URL
              <input v-model="form.baseUrl" type="text" spellcheck="false" :placeholder="providerOption(form.providerType).baseUrl">
            </label>
            <label class="provider-check">
              <input v-model="form.isDefault" type="checkbox">
              设为默认 provider
            </label>
          </details>
          <div class="settings-actions">
            <button type="submit" class="primary-btn">
              {{ isNew ? "保存" : "保存修改" }}
            </button>
            <button type="button" class="text-btn" @click="cancelForm">取消</button>
          </div>
        </form>
      </div>

      <div class="settings-panel" id="pdf-settings">
        <h2 class="section-title">本地数据</h2>
        <label class="provider-check settings-inline">
          <input
            id="pdf-auto-download"
            type="checkbox"
            :checked="pdf.autoDownload"
            @change="onAutoDownloadChange"
          >
          <span>自动下载开放获取 PDF</span>
          <span class="settings-status" id="pdf-settings-status">{{ pdf.statusText }}</span>
        </label>
        <div id="paths-settings" class="settings-path">
          <span class="settings-label">数据目录</span>
          <code id="paths-data">{{ localPaths?.dataDir || "读取中…" }}</code>
        </div>
        <p class="settings-status">数据库、PDF 与本地配置仅保存在此目录，请定期备份。</p>
        <details class="advanced-details">
          <summary>技术信息</summary>
          <p class="settings-status" id="paths-db">数据库：{{ localPaths?.dbPath || "-" }}</p>
          <p class="settings-status" id="paths-pdf">PDF 目录：{{ localPaths?.pdfDir || "-" }}</p>
          <p class="settings-status">路径配置：{{ localPaths?.configPath || "-" }}</p>
          <p class="settings-status">{{ localPaths?.hint || "" }}</p>
        </details>
      </div>

      <div class="settings-footer">
        <button type="button" class="text-btn" id="onboarding-reopen-btn" @click="onboarding.open()">重新运行首次引导</button>
        <span class="settings-spacer"></span>
        <button type="button" class="text-btn" id="refresh-button" @click="app.checkForUpdates(true)">检查更新</button>
        <button
          type="button"
          class="text-btn"
          id="ai-clear-key"
          :hidden="!content.data?.aiConfigured"
          @click="settings.clear"
        >清除 Key</button>
      </div>
    </div>
  </section>
</template>
