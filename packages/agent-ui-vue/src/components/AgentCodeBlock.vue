<script setup lang="ts">
import { computed } from "vue";

const LINE_GROUP_SIZE = 32;

interface CodeLineGroup {
  key: number;
  text: string;
}

interface CodeGroupCache {
  code: string;
  groups: CodeLineGroup[];
  pending: string;
  nextLine: number;
}

const props = defineProps<{
  code: string;
}>();

let cache: CodeGroupCache | null = null;

function renderedGroups(state: CodeGroupCache): CodeLineGroup[] {
  if (!state.pending) return state.groups;
  return [...state.groups, { key: state.nextLine, text: state.pending }];
}

function appendToCache(state: CodeGroupCache, appended: string): void {
  if (!appended) return;
  const combined = state.pending + appended;
  const lastNewline = combined.lastIndexOf("\n");
  if (lastNewline < 0) {
    state.pending = combined;
    return;
  }
  const completePrefix = combined.slice(0, lastNewline + 1);
  const partialTail = combined.slice(lastNewline + 1);
  const completeLines = completePrefix.slice(0, -1).split("\n");
  let index = 0;
  while (completeLines.length - index >= LINE_GROUP_SIZE) {
    const lines = completeLines.slice(index, index + LINE_GROUP_SIZE);
    state.groups.push({
      key: state.nextLine,
      text: `${lines.join("\n")}\n`,
    });
    state.nextLine += LINE_GROUP_SIZE;
    index += LINE_GROUP_SIZE;
  }
  const remainder = completeLines.slice(index);
  state.pending = remainder.length > 0
    ? `${remainder.join("\n")}\n${partialTail}`
    : partialTail;
}

function groupsFor(code: string): CodeLineGroup[] {
  if (cache && code === cache.code) return renderedGroups(cache);
  if (!cache || !code.startsWith(cache.code)) {
    cache = { code: "", groups: [], pending: "", nextLine: 0 };
  }
  const appended = code.slice(cache.code.length);
  cache.code = code;
  appendToCache(cache, appended);
  return renderedGroups(cache);
}

const groups = computed(() => groupsFor(props.code));
</script>

<template>
  <pre class="agent-code-block"><code class="agent-code-block__code"><span
    v-for="group in groups"
    :key="group.key"
    class="agent-code-block__group"
  >{{ group.text }}</span></code></pre>
</template>

<style scoped>
.agent-code-block__code {
  color: var(--agent-text, #1c2430);
  font-family: inherit;
  white-space: pre;
}

.agent-code-block__group {
  display: inline;
}
</style>
