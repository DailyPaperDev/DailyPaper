<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { errorMessage, sourceLabel } from "../domain";
import { useRouter } from "vue-router";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  PROVIDER_OPTIONS,
  providerOption,
  switchProviderDefaults,
  type ProviderType,
} from "../domain/providers";
import type { ProviderInput } from "../services/aiproviders";
import { pickDirectory } from "../services/system";
import { useCollectorStore } from "../stores/collector";
import { useOnboardingStore } from "../stores/onboarding";
import { useSettingsStore } from "../stores/settings";

const router = useRouter();
const onboarding = useOnboardingStore();
const collector = useCollectorStore();
const settings = useSettingsStore();

const dataDirInput = ref("");
const previousType = ref<ProviderType>("openai-compatible");
const providerForm = ref({
  name: "",
  providerType: "openai-compatible" as ProviderType,
  baseUrl: "",
  model: "",
  apiKey: "",
});
const providerEditingId = ref<string | null>(null);

const steps = ["数据目录", "选择期刊", "AI 翻译", "开始采集"];
const step = computed(() => onboarding.step);
const coreJournals = computed(() => collector.journalGroups.core);
const extendedJournals = computed(() => collector.journalGroups.extended);
const selectedCount = computed(() => collector.selectedJournals.length);
const activeProvider = computed(() => settings.activeProvider);
const providerConfigured = computed(() => Boolean(activeProvider.value?.configured));
const modelHint = computed(() => providerOption(providerForm.value.providerType).modelHint);
const aiReady = computed(() => providerConfigured.value);
const stepSubtitle = computed(() => {
  if (step.value === 1) return "仅保存在本机";
  if (step.value === 2) return `已选 ${selectedCount.value} / ${collector.availableJournals.length} 个`;
  if (step.value === 3) return providerConfigured.value ? "已配置，可修改或直接继续" : "可选，用于摘要中文翻译";
  return `${selectedCount.value} 个期刊 · AI ${aiReady.value ? "已配置" : "未配置"}`;
});
const collectionStarted = computed(() => onboarding.collectionStarted);
const collectionFailed = computed(() => (
  collectionStarted.value && !collector.running
  && (Boolean(collector.status?.lastError) || collector.failedSources.length > 0)
));
const collectionDone = computed(() => (
  collectionStarted.value && !collector.running
  && !collector.status?.lastError
  && !collector.failedSources.length
  && Boolean(collector.status?.lastReport)
));

function hydrateProvider(): void {
  const active = activeProvider.value;
  if (!active) {
    providerEditingId.value = null;
    providerForm.value = {
      name: "AI 翻译",
      providerType: "openai-compatible",
      baseUrl: providerOption("openai-compatible").baseUrl,
      model: "",
      apiKey: "",
    };
    previousType.value = "openai-compatible";
    return;
  }
  providerEditingId.value = active.id;
  providerForm.value = {
    name: active.name,
    providerType: active.providerType,
    baseUrl: active.baseUrl,
    model: active.model,
    apiKey: "",
  };
  previousType.value = active.providerType;
}

function onProviderTypeChange(): void {
  const next = providerForm.value.providerType;
  const defaults = switchProviderDefaults(previousType.value, next, providerForm.value.baseUrl, providerForm.value.model);
  providerForm.value.baseUrl = defaults.baseUrl;
  providerForm.value.model = defaults.model;
  previousType.value = next;
}

onMounted(async () => {
  await Promise.all([
    collector.refresh(true),
    collector.refreshJournals(),
    settings.refresh(),
  ]);
  hydrateProvider();
});

async function pickDataDir(): Promise<void> {
  onboarding.lastError = "";
  try {
    const picked = await pickDirectory(
      dataDirInput.value.trim() || onboarding.status?.dataDir,
      "选择 DailyPaper 数据目录",
    );
    if (picked) dataDirInput.value = picked;
  } catch (error) {
    onboarding.lastError = `无法打开文件夹选择器：${errorMessage(error)}`;
  }
}

async function submitDataDir(): Promise<void> {
  onboarding.lastError = "";
  const value = dataDirInput.value.trim();
  if (value && value !== onboarding.status?.dataDir) {
    const ok = await onboarding.saveDataDir(value, true);
    if (!ok) return;
    dataDirInput.value = "";
    await Promise.all([collector.refreshJournals(), settings.refresh()]);
    hydrateProvider();
  }
  onboarding.go(2);
}

async function submitJournals(): Promise<void> {
  onboarding.lastError = "";
  if (selectedCount.value === 0) {
    onboarding.lastError = "至少需要选择一个期刊";
    return;
  }
  const ok = await collector.saveJournals(true);
  if (!ok) return;
  onboarding.go(3);
}

async function submitProvider(): Promise<void> {
  onboarding.lastError = "";
  const form = providerForm.value;
  if (!form.apiKey.trim() && !providerConfigured.value) {
    onboarding.lastError = "请输入 API Key，或选择稍后配置";
    return;
  }
  if (!form.name.trim() || !form.model.trim() || !form.baseUrl.trim()) {
    onboarding.lastError = "请填写名称、模型与 Base URL（可在高级设置中修改）";
    return;
  }
  const input: ProviderInput = {
    name: form.name.trim(),
    providerType: form.providerType,
    baseUrl: form.baseUrl.trim(),
    model: form.model.trim(),
    apiKey: form.apiKey.trim(),
    isDefault: true,
  };
  const ok = providerEditingId.value
    ? await settings.update(providerEditingId.value, input, true)
    : await settings.create(input, true);
  if (!ok) return;
  providerForm.value.apiKey = "";
  hydrateProvider();
  onboarding.go(4);
}

function skipProvider(): void {
  onboarding.lastError = "";
  onboarding.go(4);
}

async function skipOnboarding(): Promise<void> {
  await onboarding.complete(true);
  await router.push({ name: "recommend" });
}

async function startCollection(): Promise<void> {
  if (collector.running) return;
  onboarding.setCollectionStarted(true);
  onboarding.lastError = "";
  const started = await collector.trigger(true);
  if (!started && !collector.running) onboarding.setCollectionStarted(false);
}

async function enterApp(): Promise<void> {
  await onboarding.complete(false);
  await router.push({ name: "recommend" });
}

function failureText(): string {
  if (collector.status?.lastError) return `采集失败：${collector.status.lastError}`;
  if (collector.failedSources.length) {
    return collector.failedSources
      .map((source) => `${source.source} 采集失败：${source.error || "未知错误"}`)
      .join("；");
  }
  return "";
}

function onPagePointerDown(event: PointerEvent): void {
  if (event.button !== 0 || !event.isPrimary) return;
  const target = event.target instanceof Element ? event.target : null;
  if (target?.closest("button, input, textarea, select, option, label, a, summary, details, form, [role='button'], [data-no-drag]")) return;
  if (window.getSelection()?.toString()) return;
  event.preventDefault();
  void getCurrentWindow().startDragging().catch(() => undefined);
}
</script>

<template>
  <section class="onboarding-page" aria-label="首次设置" @pointerdown="onPagePointerDown">
    <div class="onboarding-panel">
      <header class="onboarding-header">
        <div class="onboarding-brand">
          <img class="onboarding-logo" src="/favicon.svg" alt="" draggable="false">
          <span>DailyPaper</span>
        </div>
        <button
          type="button"
          class="text-btn onboarding-skip"
          data-action="skip-onboarding"
          @click="skipOnboarding"
        >跳过</button>
      </header>

      <div class="onboarding-intro">
        <p class="onboarding-step-label">第 {{ step }} 步，共 {{ steps.length }} 步</p>
        <h1 class="onboarding-title">{{ steps[step - 1] }}</h1>
        <p class="onboarding-subtitle">{{ stepSubtitle }}</p>
      </div>

      <ol class="onboarding-steps" aria-label="设置进度">
        <li
          v-for="(label, index) in steps"
          :key="label"
          class="onboarding-step"
          :class="{ 'is-active': step === index + 1, 'is-done': step > index + 1 }"
          :aria-current="step === index + 1 ? 'step' : undefined"
        ><span class="sr-only">{{ index + 1 }}. {{ label }}</span></li>
      </ol>

      <p v-if="onboarding.lastError" class="onboarding-error" role="alert">{{ onboarding.lastError }}</p>

      <div v-if="step === 1" class="onboarding-body">
        <div class="onboarding-path-block">
          <span class="onboarding-label">数据目录</span>
          <p class="onboarding-current">{{ onboarding.status?.dataDir || "读取中…" }}</p>
          <p v-if="dataDirInput" class="onboarding-hint onboarding-picked-path">已选择：{{ dataDirInput }}</p>
        </div>
        <div class="onboarding-actions">
          <button type="button" class="text-btn" id="onboarding-pick-data-dir-btn" :disabled="onboarding.saving" @click="pickDataDir">
            选择文件夹
          </button>
          <span class="settings-spacer"></span>
          <button type="button" class="primary-btn" :disabled="onboarding.saving" @click="submitDataDir">
            {{ onboarding.saving ? "检查中…" : "继续" }}
          </button>
        </div>
      </div>

      <div v-else-if="step === 2" class="onboarding-body">
        <div class="onboarding-journal-actions" data-no-drag>
          <button type="button" class="text-btn" @click="collector.selectAll()">全选</button>
          <button type="button" class="text-btn" @click="collector.selectCore()">仅核心</button>
          <button type="button" class="text-btn" @click="collector.clearJournals()">清空</button>
        </div>
        <div class="onboarding-journals" data-no-drag>
          <div v-if="coreJournals.length" class="journal-group">
            <p class="journal-group-title">核心期刊</p>
            <div class="collector-journal-list">
              <label v-for="name in coreJournals" :key="name" class="collector-journal-item">
                <input type="checkbox" :value="name" v-model="collector.selectedJournals">
                <span>{{ name }}</span>
              </label>
            </div>
          </div>
          <div v-if="extendedJournals.length" class="journal-group">
            <p class="journal-group-title">扩展期刊</p>
            <div class="collector-journal-list">
              <label v-for="name in extendedJournals" :key="name" class="collector-journal-item">
                <input type="checkbox" :value="name" v-model="collector.selectedJournals">
                <span>{{ name }}</span>
              </label>
            </div>
          </div>
        </div>
        <div class="onboarding-actions">
          <button type="button" class="text-btn" @click="onboarding.go(1)">上一步</button>
          <span class="settings-spacer"></span>
          <button type="button" class="primary-btn" :disabled="onboarding.saving" @click="submitJournals">继续</button>
        </div>
      </div>

      <div v-else-if="step === 3" class="onboarding-body">
        <form class="onboarding-provider" data-no-drag @submit.prevent="submitProvider">
          <div class="provider-grid">
            <label>
              服务类型
              <select v-model="providerForm.providerType" class="provider-select" @change="onProviderTypeChange">
                <option v-for="option in PROVIDER_OPTIONS" :key="option.value" :value="option.value">{{ option.label }}</option>
              </select>
            </label>
            <label>
              模型
              <input v-model="providerForm.model" type="text" spellcheck="false" :placeholder="modelHint">
            </label>
            <label class="onboarding-wide">
              API Key {{ providerConfigured ? "（留空保留）" : "" }}
              <input
                id="onboarding-api-key-input"
                v-model="providerForm.apiKey"
                type="password"
                autocomplete="off"
                spellcheck="false"
                placeholder="API Key"
              >
            </label>
          </div>
          <details class="advanced-details">
            <summary>高级设置</summary>
            <label>
              显示名称
              <input v-model="providerForm.name" type="text" placeholder="名称">
            </label>
            <label>
              Base URL
              <input v-model="providerForm.baseUrl" type="text" spellcheck="false" :placeholder="providerOption(providerForm.providerType).baseUrl">
            </label>
          </details>
          <div class="onboarding-actions">
            <button type="button" class="text-btn" @click="onboarding.go(2)">上一步</button>
            <button type="button" class="text-btn" @click="skipProvider">稍后配置</button>
            <span class="settings-spacer"></span>
            <button type="submit" class="primary-btn" :disabled="onboarding.saving">
              {{ onboarding.saving ? "保存中…" : "继续" }}
            </button>
          </div>
        </form>
      </div>

      <div v-else class="onboarding-body">
        <div v-if="collectionStarted" class="collection-progress" role="status" aria-live="polite">
          <div class="progress-meta">
            <span>{{ collector.running ? collector.progressMessage : collectionDone ? "采集完成" : "采集状态" }}</span>
            <strong>{{ collector.percent }}%</strong>
          </div>
          <div class="progress-track" role="progressbar" aria-label="采集进度" aria-valuemin="0" aria-valuemax="100" :aria-valuenow="collector.percent">
            <div class="progress-fill" :class="{ 'is-error': collectionFailed }" :style="{ width: `${collector.percent}%` }"></div>
          </div>
          <ul v-if="collector.running && collector.progress?.sources?.length" class="progress-sources">
            <li v-for="source in collector.progress.sources" :key="source.source" :class="`is-${source.status}`">
              <span>{{ sourceLabel(source.source) }}</span>
              <span>{{ source.message }}</span>
            </li>
          </ul>
          <p v-if="collectionFailed" class="onboarding-error" role="alert">{{ failureText() }}</p>
          <p v-else-if="collectionDone && collector.status?.lastReport?.applied === 0" class="onboarding-hint">
            本次没有新增论文
          </p>
        </div>
        <div class="onboarding-actions">
          <button type="button" class="text-btn" @click="onboarding.go(3)">上一步</button>
          <span class="settings-spacer"></span>
          <template v-if="!collectionStarted || collectionFailed">
            <button type="button" class="text-btn" @click="enterApp">先进入</button>
            <button type="button" class="primary-btn" :disabled="collector.running" @click="startCollection">
              {{ collector.running ? "正在采集…" : collectionFailed ? "重试" : "开始采集" }}
            </button>
          </template>
          <button v-else-if="collectionDone" type="button" class="primary-btn" @click="enterApp">进入应用</button>
          <button v-else type="button" class="text-btn" @click="enterApp">后台继续</button>
        </div>
      </div>
    </div>
  </section>
</template>
