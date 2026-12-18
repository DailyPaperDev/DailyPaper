<script setup>
import { computed } from "vue";
import PaperCard from "./PaperCard.vue";
import {
  allDailyRecommendations,
  buildRecommendOrder,
  hiddenCountIn,
  isDailyRecordComplete,
  paperById,
  selectedDailyRecord,
  setDailyDate,
  state,
  toggleHidden,
} from "../store";

const records = computed(() => allDailyRecommendations());
const record = computed(() => selectedDailyRecord());
const ratings = computed(() => state.data.feedback.ratings);
const complete = computed(() => isDailyRecordComplete(record.value));
const recommended = computed(() => {
  if (!record.value || !Array.isArray(record.value.recommendedIds)) return [];
  return record.value.recommendedIds.map((paperId) => paperById(paperId)).filter(Boolean);
});
const incompleteShown = computed(() => (
  state.showHidden ? recommended.value : recommended.value.filter((paper) => ratings.value[paper.id] !== 1)
));
const order = computed(() => {
  if (!record.value || !complete.value) return null;
  if (state.recommendOrder?.date === record.value.date) return state.recommendOrder;
  return buildRecommendOrder(record.value);
});
const recommendedShown = computed(() => {
  if (!complete.value || !order.value) return [];
  return order.value.todayIds
    .map((paperId) => paperById(paperId))
    .filter(Boolean)
    .filter((paper) => state.showHidden || ratings.value[paper.id] !== 1);
});
const others = computed(() => {
  if (!complete.value || !order.value) return [];
  return order.value.otherIds
    .map((paperId) => paperById(paperId))
    .filter(Boolean)
    .filter((paper) => state.showHidden || ratings.value[paper.id] !== 1);
});
const title = computed(() => record.value ? `每日推荐 · ${record.value.date}` : "每日推荐");
const meta = computed(() => {
  if (!record.value) return `论文池 ${state.data.papers.length} 篇`;
  if (!Array.isArray(record.value.recommendedIds)) return `当日收集 ${record.value.poolCount} 篇`;
  if (!complete.value) return `今日推荐 ${incompleteShown.value.length} 篇 · 当日收集 ${record.value.poolCount} 篇`;
  return `当日收集 ${record.value.poolCount} 篇 · 今日推荐 ${recommendedShown.value.length} 篇 · 其他 ${others.value.length} 篇`;
});
const hasGroups = computed(() => {
  if (!record.value || !Array.isArray(record.value.recommendedIds)) return false;
  return complete.value ? (recommendedShown.value.length > 0 || others.value.length > 0) : incompleteShown.value.length > 0;
});
const showEmpty = computed(() => !hasGroups.value);
const hiddenRecommended = computed(() => hiddenCountIn(recommended.value));
const hiddenAll = computed(() => hiddenCountIn(state.data.papers));

async function onDateChange(event) {
  await setDailyDate(event.target.value);
}
</script>

<template>
  <section class="tab-view" id="recommend-view" aria-label="每日推荐">
    <div class="view-head">
      <div>
        <h2 class="section-title" id="recommend-title">{{ title }}</h2>
        <p class="recommend-meta" id="recommend-meta">{{ meta }}</p>
        <div class="view-tools">
          <label class="sr-only" for="daily-date-select">选择推荐日期</label>
          <select
            id="daily-date-select"
            class="control-select"
            aria-label="选择推荐日期"
            :value="record?.date || ''"
            :disabled="records.length <= 1"
            @change="onDateChange"
          >
            <option v-for="item in records" :key="item.date" :value="item.date">{{ item.date }} · {{ item.poolCount }} 篇</option>
          </select>
        </div>
      </div>
    </div>

    <div class="recommend-groups" id="recommend-list" aria-live="polite" :hidden="!hasGroups">
      <template v-if="record && Array.isArray(record.recommendedIds) && !complete">
        <section v-if="incompleteShown.length" class="paper-list">
          <PaperCard v-for="paper in incompleteShown" :key="paper.id" :paper="paper" :tokens="[]" />
        </section>
      </template>
      <template v-else-if="record && Array.isArray(record.recommendedIds) && complete">
        <section v-if="recommendedShown.length" class="recommend-group">
          <h3 class="rec-group-title">今日推荐</h3>
          <section class="paper-list">
            <PaperCard v-for="paper in recommendedShown" :key="paper.id" :paper="paper" :tokens="[]" />
          </section>
        </section>
        <section v-if="others.length" class="recommend-group">
          <h3 class="rec-group-title">其他论文 · 按感兴趣程度</h3>
          <section class="paper-list">
            <PaperCard v-for="paper in others" :key="paper.id" :paper="paper" :tokens="[]" />
          </section>
        </section>
      </template>
    </div>

    <div class="empty-state" id="recommend-empty" :hidden="!showEmpty">
      <template v-if="!record">
        <p class="empty-title">{{ state.recommendMessage || "暂时没有可推荐的论文。" }}</p>
      </template>
      <template v-else-if="!Array.isArray(record.recommendedIds)">
        <p class="empty-title">{{ state.recommendMessage || "正在准备这一天的每日推荐…" }}</p>
      </template>
      <template v-else-if="!complete">
        <p class="empty-title">今日推荐的论文当前都已隐藏。</p>
        <button v-if="hiddenRecommended" type="button" class="text-btn" data-action="show-hidden" @click="toggleHidden">
          显示已隐藏的 {{ hiddenRecommended }} 篇
        </button>
      </template>
      <template v-else>
        <p class="empty-title">论文池中的论文当前都已隐藏。</p>
        <button v-if="hiddenAll" type="button" class="text-btn" data-action="show-hidden" @click="toggleHidden">
          显示已隐藏的 {{ hiddenAll }} 篇
        </button>
      </template>
    </div>
  </section>
</template>
