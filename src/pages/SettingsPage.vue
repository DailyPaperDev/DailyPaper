<script setup lang="ts">
import { errorMessage, sourceLabel } from "../domain";
import { computed, nextTick, onMounted, ref, watch } from "vue";
import { useRoute } from "vue-router";
import { applyQueryPatch, currentRouteTarget, useRouteWriter } from "../composables/useUrlQuery";
import { parseSettingsRouteState } from "../domain/urlState";
import {
  PROVIDER_OPTIONS,
  providerOption,
  switchProviderDefaults,
  type ProviderType,
} from "../domain/providers";
import { getLocalPathsApi, getPathMigrationStatusApi, migrateDataDirApi } from "../services/paths";
import { useAppStore } from "../stores/app";
import { useCollectorStore } from "../stores/collector";
import { useContentStore } from "../stores/content";
import { useOnboardingStore } from "../stores/onboarding";
import { usePdfStore } from "../stores/pdf";
import { useReadingStore } from "../stores/reading";
import { useSettingsStore } from "../stores/settings";
import { useUiStore } from "../stores/ui";
import type { AiFeatureKey, AiProvider, DataMigrationResponse, MigrationProgress, PathsResponse } from "../types/api";

const route = useRoute();
const writer = useRouteWriter();
const app = useAppStore();
const content = useContentStore();
const settings = useSettingsStore();
const collector = useCollectorStore();
const pdf = usePdfStore();
const onboarding = useOnboardingStore();
const reading = useReadingStore();
const ui = useUiStore();

const showJournals = ref(false);
const showSchedule = ref(false);
const providerAdvancedOpen = ref(false);
const techOpen = ref(false);
const scheduleDraft = ref<string[]>([]);
const scheduleEnabled = ref(true);
const scheduleSaving = ref(false);
const scheduleError = ref("");
const showProviderForm = ref(false);
const localPaths = ref<PathsResponse | null>(null);
const showPathEditor = ref(false);
const newDataDir = ref("");
const migrating = ref(false);
const migrationProgress = ref<MigrationProgress | null>(null);
const pathError = ref("");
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
let urlHydrated = false;

async function checkUpdates(): Promise<void> {
  await app.checkForUpdates(false);
  await app.checkAppUpdate(true);
}

function writeUrlState(): void {
  void writer.write((current) => {
    if (current.name !== "settings") return null;
    const query = applyQueryPatch(current.query, {
      journals: showJournals.value ? "1" : null,
      schedule: showSchedule.value ? "1" : null,
      paths: showPathEditor.value ? "1" : null,
      provider: showProviderForm.value ? (editing.value?.id ?? "new") : null,
      advanced: showProviderForm.value && providerAdvancedOpen.value ? "1" : null,
      tech: techOpen.value ? "1" : null,
    });
    return currentRouteTarget(current, query);
  });
}

function initScheduleDraft(): void {
  scheduleError.value = "";
  const configured = collector.schedule.times || [];
  scheduleDraft.value = configured.length ? [...configured] : ["06:00"];
  scheduleEnabled.value = collector.schedule.enabled;
}

function applyUrlState(): void {
  if (route.name !== "settings") return;
  const state = parseSettingsRouteState(route.query);
  if (showJournals.value !== state.journals) showJournals.value = state.journals;

  if (state.paths) {
    if (!showPathEditor.value) {
      pathError.value = "";
      newDataDir.value = "";
      showPathEditor.value = true;
    }
  } else if (showPathEditor.value) {
    showPathEditor.value = false;
  }

  if (state.schedule) {
    if (!showSchedule.value) {
      initScheduleDraft();
      showSchedule.value = true;
    }
  } else if (showSchedule.value) {
    showSchedule.value = false;
  }

  if (techOpen.value !== state.tech) techOpen.value = state.tech;

  if (state.provider === null) {
    if (showProviderForm.value) cancelForm();
    else if (providerAdvancedOpen.value) providerAdvancedOpen.value = false;
  } else if (state.provider === "new") {
    if (!showProviderForm.value || editing.value !== null) resetForm(null);
    providerAdvancedOpen.value = state.advanced;
  } else {
    const found = settings.providers.find((item) => item.id === state.provider);
    if (found) {
      if (!showProviderForm.value || editing.value?.id !== found.id) resetForm(found);
      providerAdvancedOpen.value = state.advanced;
    } else {
      if (showProviderForm.value) cancelForm();
      else providerAdvancedOpen.value = false;
    }
  }
}

watch(
  () => [
    showJournals.value,
    showSchedule.value,
    showPathEditor.value,
    showProviderForm.value,
    editing.value?.id ?? null,
    providerAdvancedOpen.value,
    techOpen.value,
  ],
  () => {
    if (urlHydrated) writeUrlState();
  },
);

watch(() => route.fullPath, () => {
  if (route.name !== "settings" || !urlHydrated || writer.isWriting()) return;
  applyUrlState();
});

onMounted(async () => {
  await Promise.all([settings.refresh(), collector.refresh(true), collector.refreshJournals(), pdf.refresh()]);
  applyUrlState();
  if (!settings.activeProvider?.configured && !showProviderForm.value) startCreate();
  urlHydrated = true;
  writeUrlState();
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

async function onFeatureChange(key: AiFeatureKey, event: Event): Promise<void> {
  const target = event.target as HTMLInputElement;
  const wanted = target.checked;
  const ok = await settings.setFeature(key, wanted);
  if (!ok) target.checked = !wanted;
}

function resetForm(provider: AiProvider | null): void {
  providerAdvancedOpen.value = false;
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
      name: active?.name || "AI 服务",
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
  providerAdvancedOpen.value = false;
}

function onProviderDetailsToggle(event: Event): void {
  const target = event.target;
  if (target instanceof HTMLDetailsElement && target.open !== providerAdvancedOpen.value) {
    providerAdvancedOpen.value = target.open;
  }
}

function onTechDetailsToggle(event: Event): void {
  const target = event.target;
  if (target instanceof HTMLDetailsElement && target.open !== techOpen.value) {
    techOpen.value = target.open;
  }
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
    providerAdvancedOpen.value = false;
  }
}

function failText(source: { source: string; error: string | null }): string {
  return `${sourceLabel(source.source)} 采集失败：${source.error || "未知错误"}`;
}

function openSchedule(): void {
  if (!showSchedule.value) {
    initScheduleDraft();
    showSchedule.value = true;
  }
}

function closeSchedule(): void {
  scheduleError.value = "";
  showSchedule.value = false;
}

function toggleSchedule(): void {
  if (showSchedule.value) closeSchedule();
  else openSchedule();
}

function addScheduleTime(): void {
  const taken = new Set(scheduleDraft.value);
  const preferred = ["06:00", "12:00", "18:00", "21:00"];
  let next = preferred.find((item) => !taken.has(item));
  if (!next) {
    for (let hour = 0; hour < 24; hour += 1) {
      const candidate = `${String(hour).padStart(2, "0")}:00`;
      if (!taken.has(candidate)) {
        next = candidate;
        break;
      }
    }
  }
  scheduleDraft.value.push(next || "12:00");
}

function removeScheduleTime(index: number): void {
  scheduleDraft.value.splice(index, 1);
}

async function saveSchedule(): Promise<void> {
  scheduleError.value = "";
  if (!scheduleDraft.value.length) {
    scheduleError.value = "至少保留一个采集时间";
    return;
  }
  if (scheduleDraft.value.some((item) => !item)) {
    scheduleError.value = "请填写完整时间";
    return;
  }
  scheduleSaving.value = true;
  try {
    const ok = await collector.saveSchedule([...scheduleDraft.value], scheduleEnabled.value);
    if (ok) showSchedule.value = false;
    else scheduleError.value = "保存失败，请检查时间格式";
  } finally {
    scheduleSaving.value = false;
  }
}

function closePathEditor(): void {
  pathError.value = "";
  showPathEditor.value = false;
}

function togglePathEditor(): void {
  pathError.value = "";
  if (!showPathEditor.value) newDataDir.value = "";
  showPathEditor.value = !showPathEditor.value;
}

async function migrateDataDir(): Promise<void> {
  pathError.value = "";
  const value = newDataDir.value.trim();
  if (!value) {
    pathError.value = "请输入新的数据目录";
    return;
  }
  if (!window.confirm("将把数据库、PDF 与本地配置复制到新目录并校验后切换，旧目录会保留作为备份。继续？")) return;
  migrating.value = true;
  migrationProgress.value = {
    active: true,
    stage: "prepare",
    percent: 2,
    message: "正在开始迁移…",
    startedAt: null,
    updatedAt: null,
  };
  await nextTick();
  document.getElementById("migration-progress")?.scrollIntoView({ behavior: "smooth", block: "center" });
  try {
    await migrateDataDirApi(value);
    let result: DataMigrationResponse | null = null;
    const deadline = Date.now() + 10 * 60 * 1000;
    while (Date.now() < deadline) {
      await new Promise((resolve) => window.setTimeout(resolve, 300));
      const state = await getPathMigrationStatusApi();
      migrationProgress.value = state.progress;
      if (!state.running) {
        if (state.error) throw new Error(state.error);
        if (state.result) {
          result = state.result;
          break;
        }
        throw new Error("迁移未完成，请检查数据目录状态");
      }
    }
    if (!result) throw new Error("迁移超时，请检查数据目录状态");
    localPaths.value = result;
    newDataDir.value = "";
    showPathEditor.value = false;
    await Promise.all([pdf.refresh(), collector.refresh(true)]);
    ui.showToast(`数据已迁移到 ${result.dataDir}`);
  } catch (error) {
    pathError.value = errorMessage(error);
    ui.showToast(`迁移失败：${pathError.value}`, true);
  } finally {
    migrating.value = false;
    migrationProgress.value = null;
  }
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
        <p class="settings-status">
          自动采集：{{ collector.scheduleSummary }}
          <button type="button" class="text-btn" id="toggle-schedule-btn" @click="toggleSchedule">{{ showSchedule ? "收起" : "设置时间" }}</button>
        </p>
        <div v-if="showSchedule" id="schedule-editor" class="schedule-editor">
          <label class="provider-check">
            <input id="schedule-enabled" v-model="scheduleEnabled" type="checkbox">
            启用自动采集
            <span class="settings-status">北京时间</span>
          </label>
          <div v-if="scheduleDraft.length" class="schedule-times">
            <div v-for="(_, index) in scheduleDraft" :key="index" class="schedule-row">
              <input v-model="scheduleDraft[index]" type="time" :aria-label="`采集时间 ${index + 1}`">
              <button type="button" class="text-btn" @click="removeScheduleTime(index)">移除</button>
            </div>
          </div>
          <p v-else class="settings-status">尚未设置采集时间</p>
          <button
            v-if="scheduleDraft.length < 12"
            type="button"
            class="text-btn"
            id="add-schedule-time-btn"
            @click="addScheduleTime"
          >+ 添加时间</button>
          <p v-if="scheduleError" class="settings-status settings-error" role="alert">{{ scheduleError }}</p>
          <div class="settings-actions">
            <button type="button" class="primary-btn" id="save-schedule-btn" :disabled="scheduleSaving" @click="saveSchedule">
              {{ scheduleSaving ? "保存中…" : "保存时间" }}
            </button>
            <button type="button" class="text-btn" @click="closeSchedule">取消</button>
          </div>
        </div>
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
            :disabled="collector.running || migrating"
            @click="collector.trigger(true)"
          >{{ collector.running ? "采集中…" : "立即采集" }}</button>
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
          <h2 class="section-title">AI 功能</h2>
          <button v-if="!showProviderForm" type="button" class="text-btn" @click="startCreate">配置 / 添加</button>
        </div>
        <p class="settings-status" id="ai-settings-status">{{ settings.statusText }}</p>
        <div class="ai-feature-toggles" id="ai-feature-toggles" role="group" aria-label="AI 功能开关">
          <label class="provider-check ai-feature-toggle" for="ai-feature-translation">
            <input
              id="ai-feature-translation"
              type="checkbox"
              :checked="content.aiFeatures.translation"
              :disabled="settings.featureSaving"
              @change="onFeatureChange('translation', $event)"
            >
            <span class="ai-feature-name">摘要翻译</span>
            <span class="settings-status">论文卡片显示“中文”翻译按钮与译文</span>
          </label>
          <label class="provider-check ai-feature-toggle" for="ai-feature-insights">
            <input
              id="ai-feature-insights"
              type="checkbox"
              :checked="content.aiFeatures.insights"
              :disabled="settings.featureSaving"
              @change="onFeatureChange('insights', $event)"
            >
            <span class="ai-feature-name">AI 总结与解读</span>
            <span class="settings-status">显示 AI 生成方法与贡献解读</span>
          </label>
          <label class="provider-check ai-feature-toggle" for="ai-feature-recommendation">
            <input
              id="ai-feature-recommendation"
              type="checkbox"
              :checked="content.aiFeatures.recommendation"
              :disabled="settings.featureSaving"
              @change="onFeatureChange('recommendation', $event)"
            >
            <span class="ai-feature-name">AI 推荐偏好辅助</span>
            <span class="settings-status">在偏好页用 AI 解析关键词与描述</span>
          </label>
        </div>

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
          <h3 class="provider-form-title">{{ isNew ? "配置 AI 服务" : `编辑 ${editing?.name}` }}</h3>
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
          <details class="advanced-details" :open="providerAdvancedOpen" @toggle="onProviderDetailsToggle">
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
        <div class="settings-head">
          <h2 class="section-title">本地数据</h2>
          <button
            type="button"
            class="text-btn"
            id="toggle-path-editor-btn"
            :disabled="migrating"
            @click="togglePathEditor"
          >{{ showPathEditor ? "收起" : "更改路径" }}</button>
        </div>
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
        <div v-if="showPathEditor" id="path-migration-editor" class="schedule-editor">
          <label class="settings-label" for="new-data-dir-input">新数据目录</label>
          <input
            id="new-data-dir-input"
            v-model="newDataDir"
            type="text"
            spellcheck="false"
            autocomplete="off"
            placeholder="输入新的绝对路径"
            :disabled="migrating"
          >
          <p class="settings-status">将复制数据库、PDF 与本地配置并校验，旧目录保留作为备份。</p>
          <p v-if="pathError" class="settings-status settings-error" role="alert">{{ pathError }}</p>
          <div
            v-if="migrating && migrationProgress"
            id="migration-progress"
            class="collection-progress migration-progress"
            role="status"
            aria-live="polite"
          >
            <div class="progress-meta">
              <span>{{ migrationProgress.message || "正在迁移…" }}</span>
              <strong>{{ migrationProgress.percent }}%</strong>
            </div>
            <div
              class="progress-track"
              role="progressbar"
              aria-label="数据迁移进度"
              aria-valuemin="0"
              aria-valuemax="100"
              :aria-valuenow="migrationProgress.percent"
            >
              <div class="progress-fill" :style="{ width: `${migrationProgress.percent}%` }"></div>
            </div>
          </div>
          <div class="settings-actions">
            <button
              type="button"
              class="primary-btn"
              id="migrate-data-dir-btn"
              :disabled="migrating || !newDataDir.trim()"
              @click="migrateDataDir"
            >{{ migrating ? "迁移中…" : "迁移并切换" }}</button>
            <button type="button" class="text-btn" :disabled="migrating" @click="closePathEditor">取消</button>
          </div>
        </div>
        <details class="advanced-details" :open="techOpen" @toggle="onTechDetailsToggle">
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
        <button type="button" class="text-btn" id="refresh-button" @click="checkUpdates">检查更新</button>
        <button
          type="button"
          class="text-btn"
          id="ai-clear-key"
          :hidden="!content.aiConfigured"
          @click="settings.clear"
        >清除 Key</button>
      </div>
    </div>
  </section>
</template>
