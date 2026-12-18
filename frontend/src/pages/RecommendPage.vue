<script setup lang="ts">
import { onMounted } from "vue";
import { useRouter } from "vue-router";
import PaperCard from "../components/paper/PaperCard.vue";
import { useCollectorStore } from "../stores/collector";
import { useContentStore } from "../stores/content";
import { usePreferencesStore } from "../stores/preferences";
import { useRecommendationStore } from "../stores/recommendation";

const router = useRouter();
const content = useContentStore();
const collector = useCollectorStore();
const recommendation = useRecommendationStore();
const preferences = usePreferencesStore();

onMounted(async () => {
  await collector.refresh();
  await recommendation.ensureDailyRecommendation();
  recommendation.rebuildOrder();
});

async function onDateChange(event: Event): Promise<void> {
  await recommendation.setDailyDate((event.target as HTMLSelectElement).value);
}
</script>

<template>
  <section class="tab-view" id="recommend-view" aria-label="每日推荐">
    <div class="view-head">
      <div>
        <h2 class="section-title" id="recommend-title">{{ recommendation.title }}</h2>
        <p class="recommend-meta" id="recommend-meta">{{ recommendation.meta }}</p>
        <div class="view-tools">
          <label class="sr-only" for="daily-date-select">选择推荐日期</label>
          <select
            id="daily-date-select"
            class="control-select"
            aria-label="选择推荐日期"
            :value="recommendation.record?.date || ''"
            :disabled="recommendation.records.length <= 1"
            @change="onDateChange"
          >
            <option v-for="item in recommendation.records" :key="item.date" :value="item.date">
              {{ item.date }} · {{ item.poolCount }} 篇
            </option>
          </select>
        </div>
      </div>
    </div>

    <div class="recommend-groups" id="recommend-list" aria-live="polite" :hidden="!recommendation.hasGroups">
      <template v-if="recommendation.record && Array.isArray(recommendation.record.recommendedIds) && !recommendation.complete">
        <section v-if="recommendation.incompleteShown.length" class="paper-list">
          <PaperCard v-for="paper in recommendation.incompleteShown" :key="paper.id" :paper="paper" />
        </section>
      </template>
      <template v-else-if="recommendation.record && Array.isArray(recommendation.record.recommendedIds) && recommendation.complete">
        <section v-if="recommendation.recommendedShown.length" class="recommend-group">
          <h3 class="rec-group-title">今日推荐</h3>
          <section class="paper-list">
            <PaperCard v-for="paper in recommendation.recommendedShown" :key="paper.id" :paper="paper" />
          </section>
        </section>
        <section v-if="recommendation.others.length" class="recommend-group">
          <h3 class="rec-group-title">其他论文 · 按感兴趣程度</h3>
          <section class="paper-list">
            <PaperCard v-for="paper in recommendation.others" :key="paper.id" :paper="paper" />
          </section>
        </section>
      </template>
    </div>

    <div class="empty-state" id="recommend-empty" :hidden="!recommendation.showEmpty">
      <template v-if="content.papers.length === 0">
        <p class="empty-title">还没有论文，先从公开来源采集首批候选。</p>
        <p>无需配置 AI 服务即可开始；采集到的论文会保存到本地数据目录。</p>
        <div class="settings-actions">
          <button
            type="button"
            class="primary-btn"
            id="first-run-collect-button"
            :disabled="collector.running"
            @click="collector.trigger(true)"
          >{{ collector.running ? "正在采集…" : "开始采集论文" }}</button>
          <button type="button" class="text-btn" @click="router.push({ name: 'settings' })">查看采集设置</button>
        </div>
        <p v-if="collector.status?.lastError" class="settings-status" role="alert">
          上次采集失败：{{ collector.status.lastError }}。可以调整期刊后重试。
        </p>
        <p v-else-if="collector.status?.lastReport && !collector.status.lastReport.applied" class="settings-status">
          最近一次采集没有新增论文；可以检查期刊选择或稍后重试。
        </p>
        <p
          v-for="source in (collector.status?.lastReport?.sources ?? []).filter((item) => !item.ok)"
          :key="source.source"
          class="settings-status"
          role="status"
        >{{ source.source }} 采集失败：{{ source.error || "未知错误" }}</p>
      </template>
      <template v-else-if="!recommendation.record">
        <p class="empty-title">{{ recommendation.recommendMessage || "暂时没有可推荐的论文。" }}</p>
      </template>
      <template v-else-if="!Array.isArray(recommendation.record.recommendedIds)">
        <p class="empty-title">{{ recommendation.recommendMessage || "正在准备这一天的每日推荐…" }}</p>
      </template>
      <template v-else-if="!recommendation.complete">
        <p class="empty-title">今日推荐的论文当前都已隐藏。</p>
        <button
          v-if="recommendation.hiddenRecommended"
          type="button"
          class="text-btn"
          data-action="show-hidden"
          @click="preferences.toggleHidden"
        >显示已隐藏的 {{ recommendation.hiddenRecommended }} 篇</button>
      </template>
      <template v-else>
        <p class="empty-title">论文池中的论文当前都已隐藏。</p>
        <button
          v-if="recommendation.hiddenAll"
          type="button"
          class="text-btn"
          data-action="show-hidden"
          @click="preferences.toggleHidden"
        >显示已隐藏的 {{ recommendation.hiddenAll }} 篇</button>
      </template>
    </div>
  </section>
</template>
