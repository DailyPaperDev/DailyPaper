<script setup lang="ts">
import { computed, ref } from "vue";
import { useRoute, useRouter } from "vue-router";
import { iconSvg, readStorage, writeStorage, type IconName } from "../../domain";
import { useAppStore } from "../../stores/app";
import { useConfigStore } from "../../stores/config";
import { useContentStore } from "../../stores/content";
import { useUiStore } from "../../stores/ui";
import { useI18n } from "vue-i18n";

const { t } = useI18n();
const route = useRoute();
const router = useRouter();
const app = useAppStore();
const config = useConfigStore();
const content = useContentStore();
const ui = useUiStore();
const favoriteCount = computed(() => content.favoriteCount);
const SIDEBAR_STORAGE_KEY = "dailypaper.desktopSidebarCollapsed";

function initialSidebarCollapsed(): boolean {
  const stored = readStorage(SIDEBAR_STORAGE_KEY);
  if (stored === "1" || stored === "0") return stored === "1";
  return config.config.appearance.sidebarCollapsedByDefault;
}

const sidebarCollapsed = ref(initialSidebarCollapsed());

function applySidebarState(next: boolean): void {
  document.documentElement.dataset.sidebar = next ? "collapsed" : "expanded";
}

applySidebarState(sidebarCollapsed.value);

function toggleSidebar(): void {
  const next = !sidebarCollapsed.value;
  sidebarCollapsed.value = next;
  applySidebarState(next);
  writeStorage(SIDEBAR_STORAGE_KEY, next ? "1" : "0");
}

function tabTooltip(tab: { id: string; label: string }): string | undefined {
  if (!sidebarCollapsed.value) return undefined;
  if (tab.id === "favorites" && favoriteCount.value) return `${tab.label} ${favoriteCount.value}`;
  return tab.label;
}
const tabs = computed<Array<{ id: string; label: string; icon: IconName }>>(() => [
  { id: "recommend", label: t("tabs.recommend"), icon: "sparkles" },
  { id: "favorites", label: t("tabs.favorites"), icon: "star" },
  { id: "library", label: t("tabs.library"), icon: "library" },
]);
const settingsTab = computed(() => ({ id: "settings", label: t("tabs.settings"), icon: "settings" as IconName }));

function go(name: string): void {
  if (ui.pdfViewerId) ui.closePdfViewer();
  if (route.name === name) {
    if (name === "recommend" && route.query.view === "pool") {
      const query = { ...route.query };
      delete query.view;
      delete query.page;
      void router.push({ name: "recommend", query });
    }
    return;
  }
  void router.push({ name });
}

const showSidebarUpdate = computed(() => app.appUpdateStatus === "downloading"
  || app.appUpdateStatus === "ready"
  || app.appUpdateStatus === "installing"
  || app.appUpdateStatus === "error");
const updateTitle = computed(() => app.appUpdateVersion
  ? t("tabs.updateTitle", { version: app.appUpdateVersion })
  : t("tabs.updateTitleGeneric"));
const updateIcon = computed<IconName>(() => {
  if (app.appUpdateStatus === "downloading") return "download";
  if (app.appUpdateStatus === "error") return "refresh-cw";
  if (app.appUpdateStatus === "installing") return "loader-circle";
  return "arrow-up";
});
const updateStatusText = computed(() => {
  if (app.appUpdateStatus === "downloading") {
    return app.appUpdateProgress === null
      ? t("tabs.downloadingUnknown")
      : t("tabs.downloadingPercent", { percent: app.appUpdateProgress });
  }
  if (app.appUpdateStatus === "installing") return t("tabs.installing");
  if (app.appUpdateStatus === "ready") return t("tabs.ready");
  if (app.appUpdateStatus === "error") return app.appUpdateError || t("tabs.updateFailed");
  return "";
});
const updateTooltip = computed(() => `${updateTitle.value} · ${updateStatusText.value}`);

function activateSidebarUpdate(): void {
  if (app.appUpdateStatus === "downloading" || app.appUpdateStatus === "installing") return;
  if (app.appUpdateStatus === "ready") void app.installAppUpdate();
  else if (app.appUpdateStatus === "error") void app.retryAppUpdate();
}
</script>

<template>
  <div class="sticky-bar" id="sticky-bar">
    <div class="sticky-bar-inner">
      <nav class="view-tabs" :aria-label="t('tabs.navLabel')">
        <button
          v-for="tab in tabs"
          :key="tab.id"
          type="button"
          class="view-tab"
          :class="{ 'is-active': route.name === tab.id }"
          :data-tab="tab.id"
          :data-tooltip="tabTooltip(tab)"
          :aria-label="sidebarCollapsed ? tabTooltip(tab) : undefined"
          :aria-current="route.name === tab.id ? 'page' : 'false'"
          @click="go(tab.id)"
        >
          <span class="tab-icon icon-svg" aria-hidden="true" v-html="iconSvg(tab.icon)"></span>
          <span class="tab-label">{{ tab.label }}</span><span v-if="tab.id === 'favorites'" class="tab-count" id="favorites-count">{{ favoriteCount ? ` ${favoriteCount}` : "" }}</span>
        </button>
      </nav>
      <div class="sidebar-footer">
        <div
          v-if="showSidebarUpdate && !sidebarCollapsed"
          id="sidebar-app-update"
          class="sidebar-update-card"
          :data-status="app.appUpdateStatus"
        >
          <div class="sidebar-update-head">
            <span
              class="sidebar-update-icon icon-svg"
              :class="{ 'is-spinning': app.appUpdateStatus === 'installing' }"
              aria-hidden="true"
              v-html="iconSvg(updateIcon)"
            ></span>
            <div class="sidebar-update-copy">
              <strong class="sidebar-update-title">{{ updateTitle }}</strong>
              <span class="sidebar-update-text">{{ updateStatusText }}</span>
            </div>
            <button
              v-if="app.appUpdateStatus === 'ready'"
              type="button"
              class="sidebar-update-action"
              id="sidebar-app-update-restart"
              @click="app.installAppUpdate()"
            >{{ t("tabs.restartUpdate") }}</button>
            <button
              v-else-if="app.appUpdateStatus === 'error'"
              type="button"
              class="sidebar-update-action"
              id="sidebar-app-update-retry"
              @click="app.retryAppUpdate()"
            >{{ t("common.retry") }}</button>
          </div>
          <div
            v-if="app.appUpdateStatus === 'downloading'"
            class="sidebar-update-progress"
            role="progressbar"
            :aria-label="t('tabs.updateProgressLabel')"
            aria-valuemin="0"
            aria-valuemax="100"
            :aria-valuenow="app.appUpdateProgress ?? 0"
          >
            <span :style="{ width: `${app.appUpdateProgress ?? 0}%` }"></span>
          </div>
        </div>
        <button
          v-else-if="showSidebarUpdate && sidebarCollapsed"
          id="sidebar-app-update"
          type="button"
          class="sidebar-update-rail"
          :data-status="app.appUpdateStatus"
          :data-tooltip="updateTooltip"
          :aria-label="updateTooltip"
          :aria-disabled="app.appUpdateStatus === 'downloading' || app.appUpdateStatus === 'installing'"
          @click="activateSidebarUpdate"
        >
          <span
            class="icon-svg"
            :class="{ 'is-spinning': app.appUpdateStatus === 'installing' }"
            aria-hidden="true"
            v-html="iconSvg(updateIcon)"
          ></span>
          <span
            v-if="app.appUpdateStatus === 'downloading'"
            class="sidebar-update-rail-progress"
            aria-hidden="true"
          >
            <span :style="{ width: `${app.appUpdateProgress ?? 0}%` }"></span>
          </span>
          <span
            v-if="app.appUpdateStatus === 'ready' || app.appUpdateStatus === 'error'"
            class="sidebar-update-dot"
            aria-hidden="true"
          ></span>
        </button>
        <button
          type="button"
          class="sidebar-collapse-btn"
          id="sidebar-collapse-toggle"
          :data-tooltip="sidebarCollapsed ? t('tabs.expandSidebar') : t('tabs.collapseSidebar')"
          :aria-label="sidebarCollapsed ? t('tabs.expandSidebar') : t('tabs.collapseSidebar')"
          :aria-expanded="!sidebarCollapsed"
          @click="toggleSidebar"
        >
          <span class="icon-svg" aria-hidden="true" v-html="iconSvg(sidebarCollapsed ? 'chevron-right' : 'chevron-left')"></span>
          <span class="sidebar-collapse-label">{{ t("tabs.collapseSidebar") }}</span>
        </button>
        <button
          type="button"
          class="view-tab sidebar-settings-btn"
          :class="{ 'is-active': route.name === settingsTab.id }"
          id="sidebar-settings-tab"
          data-tab="settings"
          :data-tooltip="tabTooltip(settingsTab)"
          :aria-label="sidebarCollapsed ? tabTooltip(settingsTab) : undefined"
          :aria-current="route.name === settingsTab.id ? 'page' : 'false'"
          @click="go(settingsTab.id)"
        >
          <span class="tab-icon icon-svg" aria-hidden="true" v-html="iconSvg(settingsTab.icon)"></span>
          <span class="tab-label">{{ settingsTab.label }}</span>
        </button>
      </div>
    </div>
  </div>
</template>
