import { watchEffect } from "vue";
import { useRoute } from "vue-router";
import { usePoolStore } from "../stores/pool";
import { useContentStore } from "../stores/content";
import { useFavoritesStore } from "../stores/favorites";
import { useRecommendationStore } from "../stores/recommendation";
import { translate as t } from "../i18n";

export function useDocumentTitle(): void {
  const route = useRoute();
  const content = useContentStore();
  const recommendation = useRecommendationStore();
  const pool = usePoolStore();
  const favorites = useFavoritesStore();

  watchEffect(() => {
    if (!content.ready) {
      document.title = t("titles.defaultPage");
      return;
    }
    switch (String(route.name || "")) {
      case "recommend":
        document.title = recommendation.record
          ? `${t("titles.recommend")} · ${recommendation.record.date} · ${t("titles.app")}`
          : `${t("titles.recommend")} · ${t("titles.app")}`;
        break;
      case "favorites": {
        const count = content.favoriteCount || favorites.totalFavorites;
        document.title = `${count ? t("titles.favoritesWithCount", { count }) : t("titles.favorites")} · ${t("titles.app")}`;
        break;
      }
      case "daily":
        document.title = pool.date
          ? `${t("titles.poolWithDate", { date: pool.date })} · ${t("titles.app")}`
          : `${t("titles.pool")} · ${t("titles.app")}`;
        break;
      case "preferences":
        document.title = `${t("titles.preferences")} · ${t("titles.app")}`;
        break;
      case "settings":
        document.title = `${t("titles.settings")} · ${t("titles.app")}`;
        break;
      default:
        document.title = t("titles.defaultPage");
    }
  });
}
