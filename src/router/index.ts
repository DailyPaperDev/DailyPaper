import { createRouter, createWebHashHistory } from "vue-router";
import type { RouteRecordRaw } from "vue-router";
import { useUiStore } from "../stores/ui";

const routes: RouteRecordRaw[] = [
  { path: "/", redirect: { name: "recommend" } },
  { path: "/recommend", name: "recommend", component: () => import("../pages/RecommendPage.vue") },
  { path: "/favorites", name: "favorites", component: () => import("../pages/FavoritesPage.vue") },
  { path: "/library", name: "library", component: () => import("../pages/LibraryPage.vue") },
  {
    path: "/daily/:date?",
    redirect: (to) => {
      const date = typeof to.params.date === "string" ? to.params.date.trim() : "";
      return {
        name: "recommend",
        query: { ...to.query, view: "pool", ...(date ? { poolDate: date } : {}) },
      };
    },
  },
  {
    path: "/pool/:date?",
    redirect: (to) => {
      const date = typeof to.params.date === "string" ? to.params.date.trim() : "";
      return {
        name: "recommend",
        query: { ...to.query, view: "pool", ...(date ? { poolDate: date } : {}) },
      };
    },
  },
  { path: "/preferences", redirect: { name: "settings", query: { section: "recommend" } } },
  { path: "/pdf-window", name: "pdf-window", component: () => import("../pages/PdfWindowPage.vue") },
  { path: "/settings", name: "settings", component: () => import("../pages/SettingsPage.vue") },
  {
    path: "/:date(\\d{4}-\\d{2}-\\d{2})",
    redirect: (to) => ({
      name: "recommend",
      query: { view: "pool", poolDate: String(to.params.date) },
    }),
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
  const poolView = to.name === "recommend" && to.query.view === "pool";
  ui.currentPage = poolView ? "pool" : String(to.name || "recommend");
});
