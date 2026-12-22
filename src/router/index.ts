import { createRouter, createWebHashHistory } from "vue-router";
import type { RouteRecordRaw } from "vue-router";
import { useUiStore } from "../stores/ui";

const routes: RouteRecordRaw[] = [
  { path: "/", redirect: { name: "recommend" } },
  { path: "/recommend", name: "recommend", component: () => import("../pages/RecommendPage.vue") },
  { path: "/favorites", name: "favorites", component: () => import("../pages/FavoritesPage.vue") },
  { path: "/daily/:date?", alias: "/pool/:date?", name: "daily", component: () => import("../pages/PaperPoolPage.vue") },
  { path: "/preferences", name: "preferences", component: () => import("../pages/PreferencesPage.vue") },
  { path: "/pdf-window", name: "pdf-window", component: () => import("../pages/PdfWindowPage.vue") },
  { path: "/settings", name: "settings", component: () => import("../pages/SettingsPage.vue") },
  {
    path: "/:date(\\d{4}-\\d{2}-\\d{2})",
    redirect: (to) => ({ name: "daily", params: { date: to.params.date } }),
  },
  { path: "/:pathMatch(.*)*", redirect: { name: "recommend" } },
];

export const router = createRouter({
  history: createWebHashHistory(),
  routes,
  scrollBehavior: () => ({ top: 0 }),
});

router.afterEach((to) => {
  const ui = useUiStore();
  ui.currentPage = String(to.name || "recommend");
});
