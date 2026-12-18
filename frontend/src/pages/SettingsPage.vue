<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { useAppStore } from "../stores/app";
import { useCollectorStore } from "../stores/collector";
import { useContentStore } from "../stores/content";
import { usePdfStore } from "../stores/pdf";
import { useSettingsStore } from "../stores/settings";
import { useUiStore } from "../stores/ui";
import { getLocalPathsApi } from "../services/paths";
import type { AiProvider, PathsResponse } from "../types/api";

const app = useAppStore();
const content = useContentStore();
const settings = useSettingsStore();
const ui = useUiStore();
const collector = useCollectorStore();
const pdf = usePdfStore();
const showJournals = ref(false);
const localPaths = ref<PathsResponse | null>(null);
const editing = ref<AiProvider | null>(null);
const form = ref({
  name: "",
  providerType: "openai-compatible",
  baseUrl: "",
  model: "",
  apiKey: "",
  isDefault: false,
});

const isNew = computed(() => editing.value === null);

onMounted(() => {
  settings.refresh();
  collector.refresh();
  collector.refreshJournals();
  pdf.refresh();
  void getLocalPathsApi().then((info) => { localPaths.value = info; });
});

function onAutoDownloadChange(event: Event): void {
  const target = event.target as HTMLInputElement;
  void pdf.setAutoDownload(target.checked);
}

function startCreate(): void {
  editing.value = null;
  form.value = {
    name: "", providerType: "openai-compatible",
    baseUrl: "", model: "", apiKey: "", isDefault: false,
  };
  document.getElementById("provider-form")?.scrollIntoView({ behavior: "smooth", block: "nearest" });
}

function startEdit(provider: AiProvider): void {
  editing.value = provider;
  form.value = {
    name: provider.name,
    providerType: provider.providerType,
    baseUrl: provider.baseUrl,
    model: provider.model,
    apiKey: "",
    isDefault: provider.isDefault,
  };
  document.getElementById("provider-form")?.scrollIntoView({ behavior: "smooth", block: "nearest" });
}

async function submitProvider(): Promise<void> {
  const data = { ...form.value };
  const ok = isNew.value
    ? await settings.create(data)
    : await settings.update(editing.value!.id, data);
  if (ok) {
    editing.value = null;
    form.value.apiKey = "";
  }
}
</script>

<template>
  <section class="tab-view" id="settings-view" aria-label="设置">
    <div class="settings-panel" id="ai-settings-form">
      <h2 class="section-title">AI 翻译服务</h2>
      <p class="settings-status" id="ai-settings-status">当前启用：{{ settings.statusText }}</p>

      <div class="provider-list">
        <div
          v-for="provider in settings.providers"
          :key="provider.id"
          class="provider-row"
        >
          <div class="provider-main">
            <span class="provider-name">
              {{ provider.name }}
              <span v-if="provider.isDefault" class="provider-badge">默认</span>
            </span>
            <span class="provider-meta">{{ provider.providerType }} · {{ provider.model }}</span>
            <span class="provider-meta">{{ provider.baseUrl }}</span>
            <span class="provider-meta">{{ provider.configured ? `Key ${provider.apiKeyHint}` : "未配置 Key" }}</span>
          </div>
          <div class="provider-actions">
            <button type="button" class="text-btn" @click="settings.setDefault(provider.id)">设为默认</button>
            <button type="button" class="text-btn" @click="settings.test(provider.id)">测试连接</button>
            <button type="button" class="text-btn" @click="startEdit(provider)">编辑</button>
            <button type="button" class="text-btn" @click="settings.remove(provider.id)">删除</button>
          </div>
        </div>
        <p v-if="settings.providers.length === 0" class="settings-status">尚无 provider，请在下方新增。</p>
      </div>

      <form id="provider-form" class="provider-form" @submit.prevent="submitProvider">
        <h3 class="provider-form-title">{{ isNew ? "新增 provider" : `编辑 ${editing?.name}` }}</h3>
        <div class="provider-grid">
          <label>
            显示名称
            <input v-model="form.name" type="text" placeholder="例如 DeepSeek / OpenAI">
          </label>
          <label>
            类型
            <select v-model="form.providerType" class="provider-select">
              <option value="openai-compatible">OpenAI-compatible</option>
              <option value="anthropic">Anthropic</option>
              <option value="gemini">Gemini</option>
            </select>
          </label>
          <label>
            Base URL
            <input v-model="form.baseUrl" type="text" spellcheck="false" placeholder="https://api.example.com/v1">
          </label>
          <label>
            模型
            <input v-model="form.model" type="text" spellcheck="false" placeholder="例如 gpt-4o / deepseek-v4.1-flash">
          </label>
          <label>
            API Key {{ editing ? "（留空保留原 Key）" : "" }}
            <input v-model="form.apiKey" type="password" autocomplete="off" spellcheck="false" placeholder="输入 API Key">
          </label>
        </div>
        <label class="provider-check">
          <input v-model="form.isDefault" type="checkbox">
          设为默认 provider
        </label>
        <div class="settings-actions">
          <button type="submit" class="primary-btn">{{ isNew ? "新增" : "保存" }}</button>
          <button v-if="!isNew" type="button" class="text-btn" @click="startCreate">取消编辑</button>
        </div>
      </form>
      <p class="settings-status">兼容旧设置：设置页与翻译接口仍支持单个 API Key，升级后会自动生成默认 provider，不会丢失原有配置。</p>
    </div>

    <div class="settings-panel" id="collector-settings">
      <h2 class="section-title">论文自动采集</h2>
      <p class="settings-status" id="collector-status">{{ collector.statusText }}</p>
      <p class="settings-status">
        每天 {{ collector.status?.scheduledHour ?? 6 }} 点自动采集；也可手动触发。采集候选会保存到本地数据库，未经人工整理的论文会标记为候选。
      </p>
      <p
        v-for="source in (collector.status?.lastReport?.sources ?? []).filter((item) => !item.ok)"
        :key="source.source"
        class="settings-status"
        role="status"
      >{{ source.source }} 采集失败：{{ source.error || "未知错误" }}</p>
      <div class="settings-actions">
        <button
          type="button"
          class="primary-btn"
          id="collect-apply-btn"
          :disabled="collector.running"
          @click="collector.trigger(true)"
        >{{ collector.running ? "采集中…" : "立即采集并入池" }}</button>
        <button
          type="button"
          class="text-btn"
          id="collect-preview-btn"
          :disabled="collector.running"
          @click="collector.trigger(false)"
        >预览采集</button>
      </div>

      <div class="collector-journals">
        <button
          type="button"
          class="text-btn"
          id="toggle-journals-btn"
          @click="showJournals = !showJournals"
        >{{ showJournals ? "收起期刊列表" : `采集期刊（已选 ${collector.selectedJournals.length}）` }}</button>
      </div>
      <div v-if="showJournals" class="collector-journal-list">
        <label class="collector-journal-item" v-for="name in collector.availableJournals" :key="name">
          <input type="checkbox" :value="name" v-model="collector.selectedJournals">
          <span>{{ name }}</span>
        </label>
        <div class="settings-actions">
          <button type="button" class="text-btn" @click="collector.selectAll()">全选</button>
          <button type="button" class="text-btn" @click="collector.clearJournals()">清空</button>
          <span class="settings-spacer"></span>
          <button type="button" class="primary-btn" id="save-journals-btn" @click="collector.saveJournals()">保存期刊</button>
        </div>
      </div>
    </div>

    <div class="settings-panel" id="pdf-settings">
      <h2 class="section-title">开放获取 PDF</h2>
      <p class="settings-status" id="pdf-settings-status">{{ pdf.statusText }}</p>
      <p class="settings-status">
        查找到开放获取 PDF 后自动下载到本地私有目录，可在论文卡片中直接打开；没有本地文件时回退到开放获取链接。
      </p>
      <label class="provider-check">
        <input
          id="pdf-auto-download"
          type="checkbox"
          :checked="pdf.autoDownload"
          @change="onAutoDownloadChange"
        >
        自动下载开放获取 PDF
      </label>
      <p class="settings-status">本地目录只保存 PDF 文件，属于本机私有数据，不进入版本控制。</p>
    </div>

    <div class="settings-panel" id="paths-settings">
      <h2 class="section-title">本地数据目录</h2>
      <p class="settings-status" id="paths-data">数据目录：{{ localPaths?.dataDir || "读取中…" }}</p>
      <p class="settings-status" id="paths-db">数据库：{{ localPaths?.dbPath || "读取中…" }}</p>
      <p class="settings-status" id="paths-pdf">PDF 目录：{{ localPaths?.pdfDir || "读取中…" }}</p>
      <p class="settings-status">
        来源：数据库 {{ localPaths?.dbSource || "-" }} · PDF {{ localPaths?.pdfSource || "-" }}；
        配置文件 {{ localPaths?.configPath || "-" }}
      </p>
      <p class="settings-status">数据库、PDF 和采集配置默认都保存在同一数据目录；请备份该目录以保护本地数据。</p>
      <p class="settings-status">{{ localPaths?.hint || "修改路径需显式执行迁移命令并重启服务。" }}</p>
    </div>

    <div class="settings-panel">
      <div class="settings-actions">
        <button type="button" class="text-btn" id="refresh-button" @click="app.checkForUpdates(true)">检查更新</button>
        <span class="settings-spacer"></span>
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
