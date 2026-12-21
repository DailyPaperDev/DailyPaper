<script setup lang="ts">
import { isTauri } from "@tauri-apps/api/core";
import { computed, ref } from "vue";
import { useRoute, useRouter } from "vue-router";
import { iconSvg, type IconName } from "../../domain";
import { useContentStore } from "../../stores/content";
import { useThemeStore } from "../../stores/theme";
import { useUiStore } from "../../stores/ui";

const route = useRoute();
const router = useRouter();
const content = useContentStore();
const theme = useThemeStore();
const ui = useUiStore();
const desktopShell = isTauri();
const favoriteCount = computed(() => content.favoriteCount);
const SIDEBAR_STORAGE_KEY = "dailypaper.desktopSidebarCollapsed";

function initialSidebarCollapsed(): boolean {
  if (!desktopShell) return false;
  try {
    return localStorage.getItem(SIDEBAR_STORAGE_KEY) === "1";
  } catch {
    return false;
  }
}

const sidebarCollapsed = ref(initialSidebarCollapsed());

function applySidebarState(next: boolean): void {
  if (!desktopShell) return;
  document.documentElement.dataset.sidebar = next ? "collapsed" : "expanded";
}

applySidebarState(sidebarCollapsed.value);

function toggleSidebar(): void {
  const next = !sidebarCollapsed.value;
  sidebarCollapsed.value = next;
  applySidebarState(next);
  try {
    localStorage.setItem(SIDEBAR_STORAGE_KEY, next ? "1" : "0");
  } catch {
    // 本地存储不可用时仅保留当前会话状态。
  }
}

function tabTooltip(tab: { id: string; label: string }): string | undefined {
  if (!desktopShell || !sidebarCollapsed.value) return undefined;
  if (tab.id === "favorites" && favoriteCount.value) return `${tab.label} ${favoriteCount.value}`;
  return tab.label;
}
const tabs: Array<{ id: string; label: string; icon: IconName }> = [
  { id: "recommend", label: "每日推荐", icon: "sparkles" },
  { id: "favorites", label: "收藏夹", icon: "star" },
  { id: "daily", label: "论文池", icon: "library" },
  { id: "preferences", label: "偏好", icon: "sliders-horizontal" },
  { id: "settings", label: "设置", icon: "settings" },
];

function go(name: string): void {
  if (desktopShell && ui.pdfViewerId) ui.closePdfViewer();
  if (route.name !== name) void router.push({ name });
}
</script>

<template>
  <div class="sticky-bar" id="sticky-bar">
    <div class="page-width sticky-bar-inner">
      <div class="desktop-app-brand" aria-label="DailyPaper">DailyPaper</div>
      <nav class="view-tabs" aria-label="主要视图">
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
      <button
        v-if="!desktopShell"
        type="button"
        class="icon-btn theme-toggle"
        id="theme-toggle"
        :data-tooltip="theme.resolved === 'dark' ? '浅色模式' : '深色模式'"
        :aria-label="theme.resolved === 'dark' ? '切换为浅色模式' : '切换为深色模式'"
        @click="theme.toggle()"
      >
        <span class="icon-svg" aria-hidden="true" v-html="iconSvg(theme.resolved === 'dark' ? 'sun' : 'moon')"></span>
      </button>
      <button
        v-if="desktopShell"
        type="button"
        class="sidebar-collapse-btn"
        id="sidebar-collapse-toggle"
        :data-tooltip="sidebarCollapsed ? '展开侧栏' : '收起侧栏'"
        :aria-label="sidebarCollapsed ? '展开侧栏' : '收起侧栏'"
        :aria-expanded="!sidebarCollapsed"
        @click="toggleSidebar"
      >
        <span class="icon-svg" aria-hidden="true" v-html="iconSvg(sidebarCollapsed ? 'chevron-right' : 'chevron-left')"></span>
        <span class="sidebar-collapse-label">收起侧栏</span>
      </button>
    </div>
  </div>
</template>
