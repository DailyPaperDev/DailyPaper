import { watchEffect } from "vue";
import { useRoute } from "vue-router";
import { useArchiveStore } from "../stores/archive";
import { useContentStore } from "../stores/content";
import { useFavoritesStore } from "../stores/favorites";
import { useRecommendationStore } from "../stores/recommendation";

export function useDocumentTitle(): void {
  const route = useRoute();
  const content = useContentStore();
  const recommendation = useRecommendationStore();
  const archive = useArchiveStore();
  const favorites = useFavoritesStore();

  watchEffect(() => {
    if (!content.ready) {
      document.title = "DailyPaper · 论文日报";
      return;
    }
    switch (String(route.name || "")) {
      case "recommend":
        document.title = recommendation.record
          ? `每日推荐 · ${recommendation.record.date} · 论文日报`
          : "每日推荐 · 论文日报";
        break;
      case "favorites": {
        const count = content.favoriteCount || favorites.totalFavorites;
        document.title = `收藏夹${count ? `（${count}）` : ""} · 论文日报`;
        break;
      }
      case "daily":
        document.title = archive.scope === "all"
          ? "全部历史 · 论文日报"
          : `${archive.date || ""} 日报归档 · 论文日报`;
        break;
      case "preferences":
        document.title = "偏好 · 论文日报";
        break;
      case "settings":
        document.title = "设置 · 论文日报";
        break;
      default:
        document.title = "DailyPaper · 论文日报";
    }
  });
}
