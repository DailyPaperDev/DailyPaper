<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { errorMessage, iconSvg, sourceLabel } from "../domain";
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
import { finishDesktopOnboardingWindow } from "../services/desktop";
import { useCollectorStore } from "../stores/collector";
import { useConfigStore } from "../stores/config";
import { useThemeStore } from "../stores/theme";
import { useOnboardingStore } from "../stores/onboarding";
import { useSettingsStore } from "../stores/settings";
import AppSelect from "../components/ui/AppSelect.vue";

const router = useRouter();
const onboarding = useOnboardingStore();
const collector = useCollectorStore();
const settings = useSettingsStore();
const config = useConfigStore();
const theme = useThemeStore();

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
const ONBOARDING_SOURCES = [
  { id: "europepmc", label: "Europe PMC" },
  { id: "pubmed", label: "PubMed" },
  { id: "biorxiv", label: "bioRxiv" },
] as const;
const standaloneOnboardingWindow = getCurrentWindow().label === "onboarding";
const step = computed(() => onboarding.step);
const coreJournals = computed(() => collector.journalGroups.core);
const extendedJournals = computed(() => collector.journalGroups.extended);
const selectedCount = computed(() => collector.selectedJournals.length);
const activeProvider = computed(() => settings.activeProvider);
const providerConfigured = computed(() => Boolean(activeProvider.value?.configured));
const modelHint = computed(() => providerOption(providerForm.value.providerType).modelHint);
const collectionStarted = computed(() => onboarding.collectionStarted);
const hasSelectedSources = computed(() => (
  ONBOARDING_SOURCES.some((source) => Boolean(config.config.collector.sources[source.id]))
));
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

function onProviderTypeChange(value: string): void {
  const next = value as ProviderType;
  providerForm.value.providerType = next;
  const defaults = switchProviderDefaults(previousType.value, next, providerForm.value.baseUrl, providerForm.value.model);
  providerForm.value.baseUrl = defaults.baseUrl;
  providerForm.value.model = defaults.model;
  previousType.value = next;
}

function closeOnboardingWindow(): void {
  void getCurrentWindow().close().catch(() => undefined);
}

function toggleTheme(): void {
  theme.toggle();
  void config.syncThemeFromStore();
}

async function chooseLanguage(language: "zh-CN" | "en-US"): Promise<void> {
  if (config.config.general.language === language) return;
  await config.update({
    general: { ...config.config.general, language },
  });
}

watch(() => onboarding.step, (next) => {
  if (next === 4 && !collector.running) onboarding.setCollectionStarted(false);
});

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

async function toggleSource(id: string): Promise<void> {
  onboarding.lastError = "";
  const sources = config.config.collector.sources;
  const ok = await config.update({
    collector: {
      ...config.config.collector,
      sources: { ...sources, [id]: !sources[id] },
    },
  });
  if (!ok) onboarding.lastError = `保存采集来源失败：${config.lastError || "未知错误"}`;
}

async function finishOnboardingFlow(): Promise<void> {
  if (standaloneOnboardingWindow) {
    try {
      await finishDesktopOnboardingWindow();
    } catch (error) {
      onboarding.lastError = `无法进入应用：${errorMessage(error)}`;
    }
    return;
  }
  await router.push({ name: "recommend" });
}

async function skipOnboarding(): Promise<void> {
  await onboarding.complete(true);
  if (onboarding.lastError) return;
  await finishOnboardingFlow();
}

async function startCollection(): Promise<void> {
  if (collector.running) return;
  onboarding.lastError = "";
  if (!hasSelectedSources.value) {
    onboarding.lastError = "至少选择一个采集来源";
    return;
  }
  const saved = await config.update({
    collector: {
      ...config.config.collector,
      sources: { ...config.config.collector.sources },
    },
  });
  if (!saved) {
    onboarding.lastError = `保存采集来源失败：${config.lastError || "未知错误"}`;
    return;
  }
  onboarding.setCollectionStarted(true);
  const started = await collector.trigger(true);
  if (!started && !collector.running) onboarding.setCollectionStarted(false);
}

async function enterApp(): Promise<void> {
  await onboarding.complete(false);
  if (onboarding.lastError) return;
  await finishOnboardingFlow();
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

let dragState: { x: number; y: number; pointerId: number } | null = null;

function stopPageDrag(): void {
  dragState = null;
  window.removeEventListener("pointermove", onPagePointerMove);
  window.removeEventListener("pointerup", stopPageDrag);
  window.removeEventListener("pointercancel", stopPageDrag);
}

function onPagePointerMove(event: PointerEvent): void {
  if (!dragState || event.pointerId !== dragState.pointerId) return;
  if ((event.buttons & 1) === 0) {
    stopPageDrag();
    return;
  }
  if (Math.hypot(event.clientX - dragState.x, event.clientY - dragState.y) < 4) return;
  stopPageDrag();
  void getCurrentWindow().startDragging().catch(() => undefined);
}

function onPagePointerDown(event: PointerEvent): void {
  if (event.button !== 0 || !event.isPrimary) return;
  stopPageDrag();
  dragState = { x: event.clientX, y: event.clientY, pointerId: event.pointerId };
  window.addEventListener("pointermove", onPagePointerMove);
  window.addEventListener("pointerup", stopPageDrag);
  window.addEventListener("pointercancel", stopPageDrag);
}

onBeforeUnmount(stopPageDrag);
</script>

<template>
  <section class="onboarding-page" aria-label="首次设置" @pointerdown="onPagePointerDown" @contextmenu.prevent>
    <div class="onboarding-panel">
      <header class="onboarding-header">
        <div class="onboarding-heading">
          <img class="onboarding-logo" src="/favicon.svg" alt="" draggable="false">
          <h1 class="onboarding-title">{{ steps[step - 1] }}</h1>
        </div>
        <div class="onboarding-controls">
          <button
            type="button"
            class="onboarding-icon-btn"
            id="onboarding-theme-toggle"
            :aria-label="theme.resolved === 'dark' ? '切换为浅色模式' : '切换为深色模式'"
            @click="toggleTheme"
          >
            <span class="icon-svg" aria-hidden="true" v-html="iconSvg(theme.resolved === 'dark' ? 'sun' : 'moon')"></span>
          </button>
          <div class="onboarding-lang-switch" role="group" aria-label="语言">
            <button type="button" class="onboarding-lang-btn" :class="{ 'is-active': config.config.general.language === 'zh-CN' }" :aria-pressed="config.config.general.language === 'zh-CN'" @click="chooseLanguage('zh-CN')">中文</button>
            <button type="button" class="onboarding-lang-btn" :class="{ 'is-active': config.config.general.language === 'en-US' }" :aria-pressed="config.config.general.language === 'en-US'" @click="chooseLanguage('en-US')">EN</button>
          </div>
          <button
            type="button"
            class="onboarding-icon-btn onboarding-close-btn"
            aria-label="关闭窗口"
            @click="closeOnboardingWindow"
          >
            <span class="icon-svg" aria-hidden="true" v-html="iconSvg('x')"></span>
          </button>
        </div>
      </header>

      <p v-if="onboarding.lastError" class="onboarding-error" role="alert">{{ onboarding.lastError }}</p>

      <div class="onboarding-stage">
        <div v-if="step === 1" key="1" class="onboarding-step onboarding-step-path">
          <div class="onboarding-path-block">
            <span class="onboarding-kicker">
              <span class="icon-svg" aria-hidden="true" v-html="iconSvg('database')"></span>
              当前数据目录
            </span>
            <p class="onboarding-current">{{ onboarding.status?.dataDir || "读取中…" }}</p>
            <p v-if="dataDirInput" class="onboarding-hint onboarding-picked-path">已选择：{{ dataDirInput }}</p>
          </div>
          <button type="button" class="text-btn onboarding-pick-dir" id="onboarding-pick-data-dir-btn" :disabled="onboarding.saving" @click="pickDataDir">选择文件夹</button>
        </div>

        <div v-else-if="step === 2" key="2" class="onboarding-step onboarding-step-journals">
          <div class="onboarding-journal-actions">
            <button type="button" class="text-btn" @click="collector.selectAll()">全选</button>
            <button type="button" class="text-btn" @click="collector.selectCore()">仅核心</button>
            <button type="button" class="text-btn" @click="collector.clearJournals()">清空</button>
            <span class="onboarding-count">{{ selectedCount }} / {{ collector.availableJournals.length }}</span>
          </div>
          <div class="onboarding-journals">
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
        </div>

        <form v-else-if="step === 3" key="3" id="onboarding-provider-form" class="onboarding-step onboarding-provider" @submit.prevent="submitProvider">
          <div class="onboarding-provider-inner">
          <div class="provider-grid">
            <label>
              服务类型
              <AppSelect
                :model-value="providerForm.providerType"
                :options="PROVIDER_OPTIONS"
                @update:model-value="onProviderTypeChange"
              />
            </label>
            <label>
              模型
              <input v-model="providerForm.model" type="text" spellcheck="false" :placeholder="modelHint">
            </label>
            <label class="onboarding-wide">
              API Key {{ providerConfigured ? "（留空保留）" : "" }}
              <input id="onboarding-api-key-input" v-model="providerForm.apiKey" type="password" autocomplete="off" spellcheck="false" placeholder="API Key">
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
          </div>
        </form>

        <div v-else key="4" class="onboarding-step onboarding-step-collect">
          <div class="onboarding-source-block">
            <span class="onboarding-kicker">
              <span class="icon-svg" aria-hidden="true" v-html="iconSvg('library')"></span>
              采集来源
            </span>
            <div class="onboarding-source-list" role="group" aria-label="采集来源">
              <label
                v-for="source in ONBOARDING_SOURCES"
                :key="source.id"
                class="onboarding-source-item"
                :class="{ 'is-checked': Boolean(config.config.collector.sources[source.id]) }"
              >
                <input
                  type="checkbox"
                  :checked="Boolean(config.config.collector.sources[source.id])"
                  :disabled="collector.running || config.saving"
                  @change="toggleSource(source.id)"
                >
                <span>{{ source.label }}</span>
              </label>
            </div>
          </div>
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
          </div>
        </div>
      </div>

      <footer class="onboarding-footer">
        <div class="onboarding-actions">
          <template v-if="step === 1">
            <button type="button" class="text-btn" data-action="skip-onboarding" @click="skipOnboarding">跳过</button>
            <button type="button" class="primary-btn" :disabled="onboarding.saving" @click="submitDataDir">{{ onboarding.saving ? "检查中…" : "继续" }}</button>
          </template>
          <template v-else-if="step === 2">
            <button type="button" class="text-btn" @click="onboarding.go(1)">上一步</button>
            <button type="button" class="primary-btn" :disabled="onboarding.saving" @click="submitJournals">继续</button>
          </template>
          <template v-else-if="step === 3">
            <button type="button" class="text-btn" @click="onboarding.go(2)">上一步</button>
            <button type="button" class="text-btn" @click="skipProvider">稍后配置</button>
            <button type="button" class="primary-btn" :disabled="onboarding.saving" @click="submitProvider">{{ onboarding.saving ? "保存中…" : "继续" }}</button>
          </template>
          <template v-else>
            <button type="button" class="text-btn" @click="onboarding.go(3)">上一步</button>
            <template v-if="!collectionStarted || collectionFailed">
              <button type="button" class="text-btn" @click="enterApp">先进入</button>
              <button type="button" class="primary-btn" :disabled="collector.running || !hasSelectedSources" @click="startCollection">{{ collector.running ? "正在采集…" : collectionFailed ? "重试" : "开始采集" }}</button>
            </template>
            <button v-else-if="collectionDone" type="button" class="primary-btn" @click="enterApp">进入应用</button>
            <button v-else type="button" class="text-btn" @click="enterApp">后台继续</button>
          </template>
        </div>
      </footer>
    </div>
  </section>
</template>
