<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { useRouter } from "vue-router";
import {
  PROVIDER_OPTIONS,
  providerOption,
  switchProviderDefaults,
  type ProviderType,
} from "../domain/providers";
import type { ProviderInput } from "../services/aiproviders";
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
const started = ref(false);

const steps = ["数据目录", "期刊范围", "AI 翻译", "开始采集"];
const step = computed(() => onboarding.step);
const coreJournals = computed(() => collector.journalGroups.core);
const extendedJournals = computed(() => collector.journalGroups.extended);
const selectedCount = computed(() => collector.selectedJournals.length);
const activeProvider = computed(() => settings.activeProvider);
const providerConfigured = computed(() => Boolean(activeProvider.value?.configured));
const modelHint = computed(() => providerOption(providerForm.value.providerType).modelHint);
const aiReady = computed(() => providerConfigured.value);
const collectionStarted = computed(() => started.value);
const collectionFailed = computed(() => (
  !collector.running && (Boolean(collector.status?.lastError) || collector.failedSources.length > 0)
));
const collectionDone = computed(() => (
  started.value && !collector.running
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

async function submitDataDir(): Promise<void> {
  onboarding.lastError = "";
  const value = dataDirInput.value.trim();
  if (value && value !== onboarding.status?.dataDir) {
    const ok = await onboarding.saveDataDir(value);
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
  const ok = await collector.saveJournals();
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
    ? await settings.update(providerEditingId.value, input)
    : await settings.create(input);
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
  started.value = true;
  onboarding.lastError = "";
  await collector.trigger(true);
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

function sourceLabel(source: string): string {
  return source === "europepmc" ? "Europe PMC" : source === "pubmed" ? "PubMed" : source;
}
</script>

<template>
  <section class="page-width onboarding-page" aria-label="首次设置">
    <div class="onboarding-panel">
      <div class="onboarding-head">
        <div>
          <p class="onboarding-brand">DailyPaper</p>
          <h1 class="onboarding-title">{{ steps[step - 1] }}</h1>
        </div>
        <button type="button" class="text-btn" data-action="skip-onboarding" @click="skipOnboarding">跳过引导</button>
      </div>

      <ol class="onboarding-steps" aria-label="设置进度">
        <li
          v-for="(label, index) in steps"
          :key="label"
          class="onboarding-step"
          :class="{ 'is-active': step === index + 1, 'is-done': step > index + 1 }"
          :aria-current="step === index + 1 ? 'step' : undefined"
        >
          <button
            type="button"
            :disabled="step <= index + 1"
            @click="onboarding.go(index + 1)"
          ><span class="step-index">{{ index + 1 }}</span>{{ label }}</button>
        </li>
      </ol>

      <p v-if="onboarding.lastError" class="onboarding-error" role="alert">{{ onboarding.lastError }}</p>

      <div v-if="step === 1" class="onboarding-body">
        <p class="onboarding-help">
          数据库、PDF 与配置都只保存在本机数据目录，不会上传。首次使用可在此更换位置。
        </p>
        <p class="onboarding-current">
          当前数据目录：<code>{{ onboarding.status?.dataDir || "读取中…" }}</code>
        </p>
        <label class="onboarding-field">
          新数据目录（留空保持当前）
          <input
            v-model="dataDirInput"
            type="text"
            spellcheck="false"
            autocomplete="off"
            :placeholder="onboarding.status?.defaultDataDir || '例如 /home/you/DailyPaperData'"
          >
        </label>
        <p class="onboarding-hint">
          已有论文或评分的数据库不会被自动移动；如需迁移请使用 <code>dailypaper migrate</code>。
        </p>
        <div class="onboarding-actions">
          <button type="button" class="primary-btn" :disabled="onboarding.saving" @click="submitDataDir">
            {{ onboarding.saving ? "检查中…" : "继续" }}
          </button>
        </div>
      </div>

      <div v-else-if="step === 2" class="onboarding-body">
        <p class="onboarding-help">
          采集会从 Europe PMC 与 PubMed 检索所选期刊；已选 {{ selectedCount }} / {{ collector.availableJournals.length }} 个。
        </p>
        <div class="onboarding-journal-actions">
          <button type="button" class="text-btn" @click="collector.selectAll()">全选</button>
          <button type="button" class="text-btn" @click="collector.selectCore()">仅核心期刊</button>
          <button type="button" class="text-btn" @click="collector.clearJournals()">清空</button>
        </div>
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
        <div class="onboarding-actions">
          <button type="button" class="text-btn" @click="onboarding.go(1)">上一步</button>
          <button type="button" class="primary-btn" :disabled="onboarding.saving" @click="submitJournals">保存并继续</button>
        </div>
      </div>

      <div v-else-if="step === 3" class="onboarding-body">
        <p class="onboarding-help">
          摘要中文翻译需要 AI 服务；采集、推荐和评分无需配置，可稍后再设置。
        </p>
        <p v-if="providerConfigured" class="onboarding-status">
          当前已配置：{{ activeProvider?.name }} · {{ activeProvider?.model }}
        </p>
        <form class="onboarding-provider" @submit.prevent="submitProvider">
          <div class="provider-grid">
            <label>
              服务类型
              <select v-model="providerForm.providerType" class="provider-select" @change="onProviderTypeChange">
                <option v-for="option in PROVIDER_OPTIONS" :key="option.value" :value="option.value">
                  {{ option.label }}
                </option>
              </select>
            </label>
            <label>
              模型
              <input v-model="providerForm.model" type="text" spellcheck="false" :placeholder="modelHint">
            </label>
            <label>
              API Key {{ providerConfigured ? "（留空保留原 Key）" : "" }}
              <input
                id="onboarding-api-key-input"
                v-model="providerForm.apiKey"
                type="password"
                autocomplete="off"
                spellcheck="false"
                placeholder="粘贴 API Key"
              >
            </label>
            <label>
              显示名称
              <input v-model="providerForm.name" type="text" placeholder="例如 DeepSeek / Anthropic">
            </label>
          </div>
          <details class="advanced-details">
            <summary>高级：Base URL</summary>
            <label class="onboarding-field">
              Base URL
              <input v-model="providerForm.baseUrl" type="text" spellcheck="false" :placeholder="providerOption(providerForm.providerType).baseUrl">
            </label>
          </details>
          <div class="onboarding-actions">
            <button type="button" class="text-btn" @click="onboarding.go(2)">上一步</button>
            <button type="button" class="text-btn" @click="skipProvider">稍后配置</button>
            <span class="settings-spacer"></span>
            <button type="submit" class="primary-btn" :disabled="onboarding.saving">
              {{ onboarding.saving ? "保存中…" : "保存并继续" }}
            </button>
          </div>
        </form>
      </div>

      <div v-else class="onboarding-body">
        <p class="onboarding-help">
          准备就绪。现在可以从公开来源采集首批论文，完成后自动进入每日推荐。
        </p>
        <dl class="onboarding-summary">
          <div>
            <dt>数据目录</dt>
            <dd><code>{{ onboarding.status?.dataDir || "默认目录" }}</code></dd>
          </div>
          <div>
            <dt>采集期刊</dt>
            <dd>{{ selectedCount }} 个</dd>
          </div>
          <div>
            <dt>AI 翻译</dt>
            <dd>{{ aiReady ? `${activeProvider?.name || "已配置"} · ${activeProvider?.model || ""}` : "未配置，可稍后在设置中填写" }}</dd>
          </div>
        </dl>

        <div v-if="collectionStarted" class="collection-progress" role="status" aria-live="polite">
          <div class="progress-meta">
            <span>{{ collector.running ? collector.progressMessage : collectionDone ? "采集完成" : "采集状态" }}</span>
            <strong>{{ collector.percent }}%</strong>
          </div>
          <div class="progress-track" role="progressbar" aria-label="采集进度" aria-valuemin="0" aria-valuemax="100" :aria-valuenow="collector.percent">
            <div class="progress-fill" :class="{ 'is-error': collectionFailed }" :style="{ width: `${collector.percent}%` }"></div>
          </div>
          <ul v-if="collector.progress?.sources?.length" class="progress-sources">
            <li v-for="source in collector.progress.sources" :key="source.source" :class="`is-${source.status}`">
              <span>{{ sourceLabel(source.source) }}</span>
              <span>{{ source.message }}</span>
            </li>
          </ul>
          <p v-if="collectionFailed" class="onboarding-error" role="alert">{{ failureText() }}</p>
          <p v-else-if="collectionDone && collector.status?.lastReport?.applied === 0" class="onboarding-hint">
            本次没有新增论文，可调整期刊后重试。
          </p>
        </div>

        <div class="onboarding-actions">
          <button type="button" class="text-btn" @click="onboarding.go(3)">上一步</button>
          <span class="settings-spacer"></span>
          <template v-if="!collectionStarted || collectionFailed">
            <button type="button" class="text-btn" @click="enterApp">先进入应用</button>
            <button type="button" class="primary-btn" :disabled="collector.running" @click="startCollection">
              {{ collector.running ? "正在采集…" : collectionFailed ? "重试采集" : "开始采集论文" }}
            </button>
          </template>
          <button v-else-if="collectionDone" type="button" class="primary-btn" @click="enterApp">进入每日推荐</button>
          <button v-else type="button" class="text-btn" @click="enterApp">后台继续，先进入应用</button>
        </div>
      </div>
    </div>
  </section>
</template>
