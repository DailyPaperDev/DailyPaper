<script setup lang="ts">
import { computed, reactive, type CSSProperties } from "vue";
import {
  IncrementalAgentMarkdownParser,
  type MarkdownAlign,
  type MarkdownBlock,
  type MarkdownCitationNode,
} from "../markdown";
import { buildSafeSvgDataUrl, isSvgCodeBlock } from "../svg";
import type { AgentImageZoomPayload } from "../types";
import AgentCodeBlock from "./AgentCodeBlock.vue";
import AgentMarkdownInline from "./AgentMarkdownInline.vue";

const props = withDefaults(defineProps<{
  source?: string;
  blocks?: MarkdownBlock[];
  citations?: boolean;
  citationLabel?: (page: number, citation?: MarkdownCitationNode) => string;
  citationTooltip?: (page: number, citation?: MarkdownCitationNode) => string;
  compact?: boolean;
  streaming?: boolean;
  svgPreviewLabel?: string;
  svgSourceLabel?: string;
  imageZoomLabel?: string;
}>(), {
  source: "",
  citations: true,
  compact: false,
  streaming: false,
  svgPreviewLabel: "Image",
  svgSourceLabel: "Source",
  imageZoomLabel: "Zoom image",
});

const emit = defineEmits<{
  (event: "focus-citation", payload: MarkdownCitationNode): void;
  (event: "zoom-image", payload: AgentImageZoomPayload): void;
}>();

const incrementalParser = new IncrementalAgentMarkdownParser();
const parsedChunks = computed<{ blocks: readonly MarkdownBlock[]; keys: readonly number[] }>(() => {
  if (props.blocks) {
    return {
      blocks: props.blocks,
      keys: props.blocks.map((_, index) => index),
    };
  }
  const result = incrementalParser.update(props.source);
  return {
    blocks: [
      ...result.frozen.map((entry) => entry.block),
      ...result.tail.map((entry) => entry.block),
    ],
    keys: [
      ...result.frozen.map((entry) => entry.key),
      ...result.tail.map((entry) => entry.key),
    ],
  };
});
const parsedBlocks = computed(() => parsedChunks.value.blocks);
const blockKeys = computed(() => parsedChunks.value.keys);
const svgPreviews = new WeakMap<MarkdownBlock, string>();
type SvgViewMode = "preview" | "source";
const svgModes = reactive<Record<number, SvgViewMode>>({});

function alignmentStyle(align: MarkdownAlign): CSSProperties {
  return align ? { textAlign: align } : {};
}

function svgPreviewFor(block: MarkdownBlock): string | undefined {
  if (block.type !== "code") return undefined;
  const cached = svgPreviews.get(block);
  if (cached !== undefined) return cached || undefined;
  const src = isSvgCodeBlock(block) ? buildSafeSvgDataUrl(block.code) ?? "" : "";
  svgPreviews.set(block, src);
  return src || undefined;
}

function svgModeFor(key: number | undefined): SvgViewMode {
  return key !== undefined && svgModes[key] === "source" ? "source" : "preview";
}

function setSvgMode(key: number | undefined, mode: SvgViewMode): void {
  if (key !== undefined) svgModes[key] = mode;
}

function openSvgPreview(block: MarkdownBlock): void {
  const src = svgPreviewFor(block);
  if (!src) return;
  emit("zoom-image", { src, alt: props.svgPreviewLabel });
}

function forwardCitation(node: MarkdownCitationNode): void {
  emit("focus-citation", node);
}

function forwardZoomImage(payload: AgentImageZoomPayload): void {
  emit("zoom-image", payload);
}
</script>

<template>
  <div class="agent-markdown" :class="{ 'is-compact': compact, 'is-streaming': streaming }">
    <div
      v-for="(block, blockIndex) in parsedBlocks"
      :key="blockKeys[blockIndex]"
      v-memo="[
        block,
        blockKeys[blockIndex],
        svgModes[blockKeys[blockIndex]],
        streaming && blockIndex === parsedBlocks.length - 1,
        citations,
        compact,
        citationLabel,
        citationTooltip,
        svgPreviewLabel,
        svgSourceLabel,
        imageZoomLabel,
      ]"
      class="agent-markdown__block"
      :class="`is-${block.type}`"
    >
      <p v-if="block.type === 'paragraph'" class="agent-markdown__paragraph">
        <AgentMarkdownInline
          :nodes="block.children"
          :citations="citations"
          :citation-label="citationLabel"
          :citation-tooltip="citationTooltip"
          :image-zoom-label="imageZoomLabel"
          :show-caret="streaming && blockIndex === parsedBlocks.length - 1"
          @focus-citation="forwardCitation"
          @zoom-image="forwardZoomImage"
        />
      </p>

      <component
        :is="`h${block.level}`"
        v-else-if="block.type === 'heading'"
        class="agent-markdown__heading"
        :class="`is-level-${block.level}`"
      >
        <AgentMarkdownInline
          :nodes="block.children"
          :citations="citations"
          :citation-label="citationLabel"
          :citation-tooltip="citationTooltip"
          :image-zoom-label="imageZoomLabel"
          :show-caret="streaming && blockIndex === parsedBlocks.length - 1"
          @focus-citation="forwardCitation"
          @zoom-image="forwardZoomImage"
        />
      </component>

      <template v-else-if="block.type === 'code' && svgPreviewFor(block)">
        <div class="agent-markdown__svg-block">
          <div class="agent-markdown__svg-toolbar">
            <span class="agent-markdown__svg-badge">SVG</span>
            <span class="agent-markdown__svg-caption">{{ svgPreviewLabel }}</span>
            <div class="agent-markdown__svg-modes">
              <button
                type="button"
                class="agent-markdown__svg-mode"
                :class="{ 'is-active': svgModeFor(blockKeys[blockIndex]) === 'preview' }"
                :aria-pressed="svgModeFor(blockKeys[blockIndex]) === 'preview' ? 'true' : 'false'"
                @click="setSvgMode(blockKeys[blockIndex], 'preview')"
              >{{ svgPreviewLabel }}</button>
              <button
                type="button"
                class="agent-markdown__svg-mode"
                :class="{ 'is-active': svgModeFor(blockKeys[blockIndex]) === 'source' }"
                :aria-pressed="svgModeFor(blockKeys[blockIndex]) === 'source' ? 'true' : 'false'"
                @click="setSvgMode(blockKeys[blockIndex], 'source')"
              >{{ svgSourceLabel }}</button>
            </div>
          </div>
          <div v-if="svgModeFor(blockKeys[blockIndex]) === 'source'" class="agent-markdown__svg-source">
            <div class="agent-markdown__code-block">
              <div class="agent-markdown__code-header">{{ block.language || "svg" }}</div>
              <AgentCodeBlock :code="block.code" />
            </div>
          </div>
          <div v-else class="agent-markdown__svg-preview">
            <button
              type="button"
              class="agent-markdown__svg-image-button"
              :aria-label="imageZoomLabel"
              :data-tooltip="imageZoomLabel"
              @click.stop="openSvgPreview(block)"
            >
              <img
                class="agent-markdown__svg-image"
                :src="svgPreviewFor(block)"
                :alt="svgPreviewLabel"
                loading="lazy"
                referrerpolicy="no-referrer"
              >
            </button>
          </div>
        </div>
      </template>

      <div v-else-if="block.type === 'code'" class="agent-markdown__code-block">
        <div v-if="block.language" class="agent-markdown__code-header">{{ block.language }}</div>
        <AgentCodeBlock :code="block.code" />
      </div>

      <blockquote v-else-if="block.type === 'blockquote'" class="agent-markdown__blockquote">
        <AgentMarkdown
          :blocks="block.blocks"
          :citations="citations"
          :citation-label="citationLabel"
          :citation-tooltip="citationTooltip"
          :compact="compact"
          :streaming="streaming && blockIndex === parsedBlocks.length - 1"
          :svg-preview-label="svgPreviewLabel"
          :svg-source-label="svgSourceLabel"
          :image-zoom-label="imageZoomLabel"
          @focus-citation="forwardCitation"
          @zoom-image="forwardZoomImage"
        />
      </blockquote>

      <component
        :is="block.ordered ? 'ol' : 'ul'"
        v-else-if="block.type === 'list'"
        class="agent-markdown__list"
        :class="{ 'is-ordered': block.ordered }"
        :start="block.ordered ? block.start : undefined"
      >
        <li
          v-for="(item, itemIndex) in block.items"
          :key="itemIndex"
          class="agent-markdown__list-item"
        >
          <AgentMarkdown
            :blocks="item"
            :citations="citations"
            :citation-label="citationLabel"
            :citation-tooltip="citationTooltip"
            :compact="compact"
            :streaming="streaming && blockIndex === parsedBlocks.length - 1 && itemIndex === block.items.length - 1"
            :svg-preview-label="svgPreviewLabel"
            :svg-source-label="svgSourceLabel"
            :image-zoom-label="imageZoomLabel"
            @focus-citation="forwardCitation"
            @zoom-image="forwardZoomImage"
          />
        </li>
      </component>

      <div v-else-if="block.type === 'table'" class="agent-markdown__table-wrap">
        <table class="agent-markdown__table">
          <thead>
            <tr>
              <th
                v-for="(cell, cellIndex) in block.header"
                :key="cellIndex"
                :style="alignmentStyle(block.align[cellIndex])"
              >
                <AgentMarkdownInline
                  :nodes="cell"
                  :citations="citations"
                  :citation-label="citationLabel"
                  :citation-tooltip="citationTooltip"
                  :image-zoom-label="imageZoomLabel"
                  @focus-citation="forwardCitation"
                  @zoom-image="forwardZoomImage"
                />
              </th>
            </tr>
          </thead>
          <tbody v-if="block.rows.length > 0">
            <tr v-for="(row, rowIndex) in block.rows" :key="rowIndex">
              <td
                v-for="(cell, cellIndex) in row"
                :key="cellIndex"
                :style="alignmentStyle(block.align[cellIndex])"
              >
                <AgentMarkdownInline
                  :nodes="cell"
                  :citations="citations"
                  :citation-label="citationLabel"
                  :citation-tooltip="citationTooltip"
                  :image-zoom-label="imageZoomLabel"
                  @focus-citation="forwardCitation"
                  @zoom-image="forwardZoomImage"
                />
              </td>
            </tr>
          </tbody>
        </table>
      </div>

      <hr v-else-if="block.type === 'hr'" class="agent-markdown__hr">
    </div>
  </div>
</template>

<style scoped>
.agent-markdown {
  min-width: 0;
  color: inherit;
  font-size: 14px;
  line-height: 24px;
  overflow-wrap: anywhere;
}

.agent-markdown > .agent-markdown__block:first-child > :first-child {
  margin-top: 0;
}

.agent-markdown > .agent-markdown__block:last-child > :last-child {
  margin-bottom: 0;
}

.agent-markdown__block {
  min-width: 0;
}

.agent-markdown__paragraph {
  margin: 16px 0;
}

.agent-markdown__heading {
  margin: 32px 0 16px;
  color: var(--agent-text, #1c2430);
  font-weight: 700;
  line-height: 30px;
  letter-spacing: 0;
}

.agent-markdown__heading.is-level-1 {
  font-size: 21px;
}

.agent-markdown__heading.is-level-2 {
  font-size: 19px;
  line-height: 28px;
}

.agent-markdown__heading.is-level-3 {
  font-size: 18px;
  line-height: 26px;
}

.agent-markdown__heading.is-level-4,
.agent-markdown__heading.is-level-5,
.agent-markdown__heading.is-level-6 {
  margin: 16px 0;
  font-size: 14px;
  font-weight: 600;
  line-height: 24px;
}

.agent-markdown__block.is-heading + .agent-markdown__block.is-list .agent-markdown__list {
  margin-top: 8px;
}

.agent-markdown__blockquote {
  margin: 16px 0;
  padding-left: 14px;
  border-left: 2px solid color-mix(in srgb, var(--agent-muted, #657083) 58%, transparent);
  background: transparent;
  color: color-mix(in srgb, var(--agent-text, #1c2430) 82%, var(--agent-muted, #657083));
}

.agent-markdown__list {
  display: grid;
  gap: 6px;
  margin: 16px 0;
  padding-left: 18px;
}

.agent-markdown__list-item {
  min-width: 0;
}

.agent-markdown__list-item::marker {
  color: var(--agent-muted, #657083);
  line-height: 24px;
}

.agent-markdown__list-item > .agent-markdown > .agent-markdown__block > .agent-markdown__list {
  gap: 4px;
  margin-top: 4px;
  margin-bottom: 0;
}

.agent-markdown__code-block {
  margin: 16px 0;
  overflow: hidden;
  border: 0.5px solid var(--agent-border, #dfe3ea);
  border-radius: 12px;
  background: var(--agent-code-bg, #f1f3f6);
}

.agent-markdown__svg-block {
  margin: 16px 0;
  overflow: hidden;
  border: 0.5px solid var(--agent-border, #dfe3ea);
  border-radius: 12px;
  background: var(--agent-bg, #ffffff);
  box-shadow: 0 12px 30px -26px rgb(15 23 42 / 0.55);
  animation: agent-markdown-svg-in 320ms cubic-bezier(0.22, 1, 0.36, 1) both;
}

.agent-markdown__svg-toolbar {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 6px 10px;
  border-bottom: 1px solid var(--agent-border, #dfe3ea);
  background: color-mix(in srgb, var(--agent-surface, #f7f8fa) 78%, transparent);
}

.agent-markdown__svg-badge {
  display: inline-flex;
  align-items: center;
  height: 18px;
  padding: 0 6px;
  border-radius: 999px;
  background: color-mix(in srgb, var(--agent-accent, #2563eb) 12%, transparent);
  color: var(--agent-accent, #2563eb);
  font-size: 9.5px;
  font-weight: 750;
  letter-spacing: 0.06em;
}

.agent-markdown__svg-caption {
  color: var(--agent-muted, #657083);
  font-size: 10.5px;
  font-weight: 600;
}

.agent-markdown__svg-modes {
  display: inline-flex;
  align-items: center;
  gap: 2px;
  margin-left: auto;
  padding: 2px;
  border: 0.5px solid color-mix(in srgb, var(--agent-border, #dfe3ea) 82%, transparent);
  border-radius: 7px;
  background: color-mix(in srgb, var(--agent-bg, #ffffff) 58%, transparent);
}

.agent-markdown__svg-mode {
  padding: 2px 7px;
  border: 0;
  border-radius: 5px;
  background: transparent;
  color: var(--agent-muted, #657083);
  font: inherit;
  font-size: 10.5px;
  font-weight: 600;
  line-height: 1.45;
  cursor: pointer;
  transition: background 140ms ease, color 140ms ease;
}

.agent-markdown__svg-mode:hover {
  color: var(--agent-text, #1c2430);
}

.agent-markdown__svg-mode.is-active {
  background: color-mix(in srgb, var(--agent-surface, #f7f8fa) 92%, var(--agent-text, #1c2430) 8%);
  color: var(--agent-text, #1c2430);
}

.agent-markdown__svg-mode:focus-visible {
  outline: 2px solid var(--agent-accent, #2563eb);
  outline-offset: 1px;
}

.agent-markdown__svg-preview {
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 12px;
  overflow: auto;
  background: var(--agent-svg-bg, #ffffff);
  scrollbar-color: transparent transparent;
  scrollbar-width: thin;
  transition: scrollbar-color 180ms ease;
}

.agent-markdown__svg-preview:hover,
.agent-markdown__svg-preview:focus-within {
  scrollbar-color: var(--agent-scrollbar-thumb, rgba(100, 116, 139, 0.35)) transparent;
}

.agent-markdown__svg-image {
  display: block;
  width: auto;
  max-width: 100%;
  height: auto;
  max-height: 460px;
  object-fit: contain;
}

.agent-markdown__svg-image-button {
  display: flex;
  align-items: center;
  justify-content: center;
  max-width: 100%;
  padding: 0;
  border: 0;
  border-radius: 8px;
  background: transparent;
  cursor: zoom-in;
  transition: transform 180ms cubic-bezier(0.22, 1, 0.36, 1);
}

.agent-markdown__svg-image-button:hover {
  transform: scale(1.012);
}

.agent-markdown__svg-image-button:focus-visible {
  outline: 2px solid var(--agent-accent, #2563eb);
  outline-offset: 2px;
}

.agent-markdown__svg-source {
  background: color-mix(in srgb, var(--agent-surface, #f7f8fa) 62%, transparent);
}

.agent-markdown__svg-source .agent-markdown__code-block {
  margin: 0;
  border: 0;
  border-radius: 0;
  box-shadow: none;
}

.agent-markdown__code-header {
  padding: 7px 14px;
  border-bottom: 0.5px solid var(--agent-border, #dfe3ea);
  background: color-mix(in srgb, var(--agent-surface, #f7f8fa) 70%, transparent);
  color: var(--agent-muted, #657083);
  font-size: 11px;
  font-weight: 500;
  line-height: 18px;
}

.agent-markdown__code-block pre {
  margin: 0;
  padding: 12px 16px;
  overflow-x: auto;
  font-family: var(--agent-mono, ui-monospace, SFMono-Regular, Menlo, Consolas, monospace);
  font-size: 11px;
  line-height: 19px;
  tab-size: 2;
  scrollbar-color: transparent transparent;
  scrollbar-width: thin;
  transition: scrollbar-color 180ms ease;
}

.agent-markdown__table-wrap {
  margin: 16px 0;
  overflow-x: auto;
  border: 0;
  border-radius: 0;
  background: transparent;
  scrollbar-color: transparent transparent;
  scrollbar-width: thin;
  transition: scrollbar-color 180ms ease;
}

.agent-markdown__code-block pre:hover,
.agent-markdown__code-block pre:focus-within,
.agent-markdown__table-wrap:hover,
.agent-markdown__table-wrap:focus-within {
  scrollbar-color: var(--agent-scrollbar-thumb, rgba(100, 116, 139, 0.35)) transparent;
}

.agent-markdown__code-block pre::-webkit-scrollbar,
.agent-markdown__table-wrap::-webkit-scrollbar {
  width: 5px;
  height: 5px;
}

.agent-markdown__code-block pre::-webkit-scrollbar-track,
.agent-markdown__table-wrap::-webkit-scrollbar-track {
  background: transparent;
}

.agent-markdown__code-block pre::-webkit-scrollbar-thumb,
.agent-markdown__table-wrap::-webkit-scrollbar-thumb {
  border-radius: 999px;
  background: transparent;
  transition: background 180ms ease;
}

.agent-markdown__code-block pre:hover::-webkit-scrollbar-thumb,
.agent-markdown__code-block pre:focus-within::-webkit-scrollbar-thumb,
.agent-markdown__table-wrap:hover::-webkit-scrollbar-thumb,
.agent-markdown__table-wrap:focus-within::-webkit-scrollbar-thumb {
  background: var(--agent-scrollbar-thumb, rgba(100, 116, 139, 0.35));
}

.agent-markdown__table {
  width: 100%;
  border-collapse: collapse;
  font-size: 13px;
  line-height: 22px;
}

.agent-markdown__table th,
.agent-markdown__table td {
  padding: 10px 16px;
  border-bottom: 0.5px solid color-mix(in srgb, var(--agent-border, #dfe3ea) 86%, transparent);
  text-align: left;
  vertical-align: top;
}

.agent-markdown__table th:first-child,
.agent-markdown__table td:first-child {
  padding-left: 0;
}

.agent-markdown__table th:last-child,
.agent-markdown__table td:last-child {
  padding-right: 0;
}

.agent-markdown__table th {
  background: transparent;
  color: var(--agent-text, #1c2430);
  font-weight: 500;
}

.agent-markdown__table tbody tr:last-child td {
  border-bottom: 0;
}

.agent-markdown__hr {
  height: 0.5px;
  margin: 32px 0;
  border: 0;
  background: var(--agent-border, #dfe3ea);
}

.agent-markdown.is-compact {
  font-size: 13px;
  line-height: 20px;
}

.agent-markdown.is-compact .agent-markdown__paragraph,
.agent-markdown.is-compact .agent-markdown__list,
.agent-markdown.is-compact .agent-markdown__blockquote {
  margin: 4px 0;
}

.agent-markdown.is-compact .agent-markdown__heading {
  margin: 8px 0 4px;
  font-size: inherit;
  font-weight: 600;
  line-height: inherit;
}

.agent-markdown.is-compact .agent-markdown__block.is-heading + .agent-markdown__block.is-list .agent-markdown__list {
  margin-top: 2px;
}

.agent-markdown.is-compact .agent-markdown__list {
  gap: 2px;
}

.agent-markdown.is-compact .agent-markdown__list-item::marker {
  color: inherit;
  line-height: inherit;
}

.agent-markdown.is-compact .agent-markdown__list-item > .agent-markdown > .agent-markdown__block > .agent-markdown__list {
  gap: 2px;
  margin-top: 2px;
}

.agent-markdown.is-compact .agent-markdown__code-block,
.agent-markdown.is-compact .agent-markdown__svg-block,
.agent-markdown.is-compact .agent-markdown__table-wrap,
.agent-markdown.is-compact .agent-markdown__blockquote {
  margin: 4px 0;
}

.agent-markdown.is-compact .agent-markdown__code-block pre {
  padding: 8px 10px;
  font-size: 11px;
  line-height: 16px;
}

.agent-markdown.is-compact .agent-markdown__table {
  font-size: inherit;
  line-height: inherit;
}

.agent-markdown.is-compact .agent-markdown__table th,
.agent-markdown.is-compact .agent-markdown__table td {
  padding: 4px 8px;
}

.agent-markdown.is-compact .agent-markdown__table th:first-child,
.agent-markdown.is-compact .agent-markdown__table td:first-child {
  padding-left: 0;
}

.agent-markdown.is-compact .agent-markdown__table th:last-child,
.agent-markdown.is-compact .agent-markdown__table td:last-child {
  padding-right: 0;
}

.agent-markdown.is-compact .agent-markdown__blockquote {
  padding-left: 8px;
}

.agent-markdown.is-compact .agent-markdown__hr {
  margin: 8px 0;
}

.agent-markdown.is-compact .agent-markdown__svg-toolbar {
  padding: 5px 8px;
}

.agent-markdown.is-compact .agent-markdown__svg-source .agent-markdown__code-block {
  margin: 0;
}

.agent-markdown.is-compact :deep(.agent-markdown__inline-code) {
  padding: 0 3px;
  border-radius: 4px;
  font-size: 1em;
}

.agent-markdown.is-compact :deep(.agent-markdown__link) {
  color: inherit;
  font-weight: inherit;
  text-decoration: underline dotted;
}

@keyframes agent-markdown-svg-in {
  from {
    opacity: 0;
    transform: translateY(5px) scale(0.992);
  }
  to {
    opacity: 1;
    transform: translateY(0) scale(1);
  }
}

@media (prefers-reduced-motion: reduce) {
  .agent-markdown__code-block pre,
  .agent-markdown__svg-block,
  .agent-markdown__svg-preview,
  .agent-markdown__svg-image-button,
  .agent-markdown__svg-mode,
  .agent-markdown__table-wrap,
  .agent-markdown__code-block pre::-webkit-scrollbar-thumb,
  .agent-markdown__table-wrap::-webkit-scrollbar-thumb {
    transition: none;
  }
}
</style>
