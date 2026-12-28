<script setup lang="ts">
import type { MarkdownCitationNode, MarkdownInlineNode } from "../markdown";
import type { AgentImageZoomPayload } from "../types";

const props = withDefaults(defineProps<{
  nodes: MarkdownInlineNode[];
  citations?: boolean;
  links?: boolean;
  media?: boolean;
  citationLabel?: (page: number, citation?: MarkdownCitationNode) => string;
  citationTooltip?: (page: number, citation?: MarkdownCitationNode) => string;
  imageZoomLabel?: string;
  showCaret?: boolean;
}>(), {
  citations: true,
  links: true,
  media: true,
  imageZoomLabel: "Zoom image",
  showCaret: false,
});

const emit = defineEmits<{
  (event: "focus-citation", payload: MarkdownCitationNode): void;
  (event: "zoom-image", payload: AgentImageZoomPayload): void;
}>();

function citationTitleFor(node: MarkdownCitationNode): string {
  return props.citationLabel ? props.citationLabel(node.page ?? 0, node) : node.label;
}

function citationTooltipFor(node: MarkdownCitationNode): string {
  if (props.citationTooltip) {
    return props.citationTooltip(node.page ?? 0, node) || citationTitleFor(node);
  }
  if (node.targets && node.targets.length > 1) {
    return node.targets.map((target) => {
      const quote = target.quote?.replace(/\s+/g, " ").trim();
      if (!quote) return target.label;
      const clipped = quote.length > 220 ? `${quote.slice(0, 219).trimEnd()}…` : quote;
      return `“${clipped}”\n${target.label}`;
    }).join("\n");
  }
  const label = citationTitleFor(node);
  const quote = node.quote?.replace(/\s+/g, " ").trim();
  if (!quote) return label;
  const clipped = quote.length > 220 ? `${quote.slice(0, 219).trimEnd()}…` : quote;
  return `“${clipped}”\n${label}`;
}
</script>

<template>
  <template v-for="(node, index) in nodes" :key="index">
    <template v-if="node.type === 'text'">{{ node.text }}</template>
    <strong v-else-if="node.type === 'strong'" class="agent-markdown__strong">
      <AgentMarkdownInline
        :nodes="node.children"
        :citations="citations"
        :links="links"
        :media="media"
        :citation-label="citationLabel"
        :citation-tooltip="citationTooltip"
        :image-zoom-label="imageZoomLabel"
        @focus-citation="emit('focus-citation', $event)"
        @zoom-image="emit('zoom-image', $event)"
      />
    </strong>
    <em v-else-if="node.type === 'em'" class="agent-markdown__em">
      <AgentMarkdownInline
        :nodes="node.children"
        :citations="citations"
        :links="links"
        :media="media"
        :citation-label="citationLabel"
        :citation-tooltip="citationTooltip"
        :image-zoom-label="imageZoomLabel"
        @focus-citation="emit('focus-citation', $event)"
        @zoom-image="emit('zoom-image', $event)"
      />
    </em>
    <del v-else-if="node.type === 'del'" class="agent-markdown__del">
      <AgentMarkdownInline
        :nodes="node.children"
        :citations="citations"
        :links="links"
        :media="media"
        :citation-label="citationLabel"
        :citation-tooltip="citationTooltip"
        :image-zoom-label="imageZoomLabel"
        @focus-citation="emit('focus-citation', $event)"
        @zoom-image="emit('zoom-image', $event)"
      />
    </del>
    <code v-else-if="node.type === 'code'" class="agent-markdown__inline-code">{{ node.text }}</code>
    <a
      v-else-if="node.type === 'link' && links"
      class="agent-markdown__link"
      :href="node.href"
      target="_blank"
      rel="noopener noreferrer"
    >
      <AgentMarkdownInline
        :nodes="node.children"
        :citations="citations"
        :links="links"
        :media="media"
        :citation-label="citationLabel"
        :citation-tooltip="citationTooltip"
        :image-zoom-label="imageZoomLabel"
        @focus-citation="emit('focus-citation', $event)"
        @zoom-image="emit('zoom-image', $event)"
      />
    </a>
    <AgentMarkdownInline
      v-else-if="node.type === 'link'"
      :nodes="node.children"
      :citations="citations"
      :links="false"
      :media="media"
      :citation-label="citationLabel"
      :citation-tooltip="citationTooltip"
      :image-zoom-label="imageZoomLabel"
      @focus-citation="emit('focus-citation', $event)"
      @zoom-image="emit('zoom-image', $event)"
    />
    <button
      v-else-if="node.type === 'image' && media"
      type="button"
      class="agent-markdown__image-button"
      :aria-label="imageZoomLabel"
      :data-tooltip="imageZoomLabel"
      @click.stop="emit('zoom-image', { src: node.src, alt: node.alt })"
    >
      <img
        class="agent-markdown__image"
        :src="node.src"
        :alt="node.alt"
        referrerpolicy="no-referrer"
      >
    </button>
    <template v-else-if="node.type === 'image'">{{ node.alt }}</template>
    <button
      v-else-if="node.type === 'citation' && citations"
      type="button"
      class="agent-markdown__citation"
      :class="{
        'is-kind-figure': node.kind === 'figure',
        'is-kind-passage': node.kind === 'passage',
      }"
      :aria-label="citationTitleFor(node)"
      :data-tooltip="citationTooltipFor(node)"
      data-tooltip-delay="120"
      @click.stop="emit('focus-citation', node)"
    >
      <AgentMarkdownInline
        v-if="node.children?.length"
        :nodes="node.children"
        :citations="false"
        :links="false"
        :media="false"
        :citation-label="citationLabel"
        :citation-tooltip="citationTooltip"
        :image-zoom-label="imageZoomLabel"
        @focus-citation="emit('focus-citation', $event)"
        @zoom-image="emit('zoom-image', $event)"
      />
      <template v-else>{{ node.label }}</template>
    </button>
    <template v-else-if="node.type === 'citation'">{{ node.label }}</template>
    <br v-else-if="node.type === 'break'">
  </template>
  <span v-if="showCaret" class="agent-markdown__caret" aria-hidden="true" />
</template>

<style scoped>
.agent-markdown__strong {
  color: inherit;
  font-weight: 600;
}

.agent-markdown__em {
  font-style: italic;
}

.agent-markdown__del {
  color: var(--agent-muted, #657083);
  text-decoration: line-through;
}

.agent-markdown__inline-code {
  display: inline-flex;
  align-items: center;
  box-sizing: border-box;
  padding: 0 5px;
  border: 0.5px solid var(--agent-border, #dfe3ea);
  border-radius: 7px;
  background: var(--agent-code-bg, #f1f3f6);
  font-family: var(--agent-mono, ui-monospace, SFMono-Regular, Menlo, Consolas, monospace);
  font-size: 0.875em;
}

.agent-markdown__link {
  color: var(--agent-accent, #2563eb);
  font-weight: 500;
  text-decoration: none;
  text-underline-offset: 3px;
  transition: color 120ms ease, text-decoration-color 120ms ease;
}

.agent-markdown__link:hover {
  text-decoration: underline;
}

.agent-markdown__image {
  display: block;
  min-width: 1px;
  min-height: 1px;
  max-width: 100%;
  height: auto;
  padding: 6px;
  border: 1px solid var(--agent-border, #dfe3ea);
  border-radius: 10px;
  background: var(--agent-svg-bg, #ffffff);
  object-fit: contain;
  box-shadow: 0 4px 14px -12px rgb(15 23 42 / 0.35);
  transition: border-color 160ms ease, box-shadow 180ms ease, transform 180ms cubic-bezier(0.22, 1, 0.36, 1);
}

.agent-markdown__image-button {
  display: inline-block;
  max-width: 100%;
  margin: 0.65em 0;
  padding: 0;
  border: 0;
  border-radius: 10px;
  background: transparent;
  vertical-align: top;
  cursor: zoom-in;
}

.agent-markdown__image-button:hover .agent-markdown__image {
  border-color: color-mix(in srgb, var(--agent-accent, #2563eb) 34%, var(--agent-border, #dfe3ea));
  box-shadow: 0 10px 22px -14px rgb(15 23 42 / 0.45);
  transform: translateY(-1px);
}

.agent-markdown__image-button:focus-visible {
  outline: 2px solid var(--agent-accent, #2563eb);
  outline-offset: 2px;
}

.agent-markdown__link:focus-visible,
.agent-markdown__citation:focus-visible {
  outline: 2px solid var(--agent-accent, #2563eb);
  outline-offset: 1px;
}

.agent-markdown__link:focus-visible {
  border-radius: 3px;
}

.agent-markdown__citation {
  --citation-accent: var(--agent-accent, #2563eb);
  display: inline;
  margin: 0;
  padding: 0;
  border: 0;
  border-radius: 3px;
  background: transparent;
  color: color-mix(in srgb, var(--citation-accent) 82%, var(--agent-text, #1c2430));
  font: inherit;
  line-height: inherit;
  text-align: inherit;
  text-decoration-line: underline;
  text-decoration-style: solid;
  text-decoration-thickness: 1px;
  text-decoration-color: color-mix(in srgb, var(--citation-accent) 48%, transparent);
  text-underline-offset: 2.5px;
  text-decoration-skip-ink: auto;
  vertical-align: baseline;
  cursor: pointer;
  transition: color 120ms ease, text-decoration-color 120ms ease;
}

.agent-markdown__citation:hover {
  color: var(--citation-accent);
  text-decoration-color: currentColor;
  text-decoration-thickness: 1.5px;
}

.agent-markdown__citation.is-kind-figure {
  --citation-accent: var(--amber, #b45309);
}

.agent-markdown__citation.is-kind-passage {
  --citation-accent: var(--green, #15803d);
}

.agent-markdown__citation:active {
  color: color-mix(in srgb, var(--citation-accent) 74%, var(--agent-text, #1c2430));
}

.agent-markdown__caret {
  display: inline-block;
  width: 2px;
  height: 1.08em;
  margin-left: 3px;
  border-radius: 2px;
  background: var(--agent-accent, #2563eb);
  box-shadow: 0 0 10px color-mix(in srgb, var(--agent-accent, #2563eb) 62%, transparent);
  vertical-align: -0.16em;
  animation: agent-markdown-caret 1s ease-in-out infinite;
}

@keyframes agent-markdown-caret {
  0%, 45% {
    opacity: 1;
    transform: scaleY(1);
  }
  55%, 100% {
    opacity: 0.18;
    transform: scaleY(0.82);
  }
}

@media (prefers-reduced-motion: reduce) {
  .agent-markdown__link,
  .agent-markdown__citation,
  .agent-markdown__image,
  .agent-markdown__caret {
    animation: none;
    transition: none;
  }
}
</style>
