import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { compactUrl, resolveResourceIcon } from "../domain";
import type { IconName, ResourceColorKey, ResourceIconInfo } from "../domain";
import type { LinkItem } from "../types/api";

interface ResourceLinkView extends ResourceIconInfo {
  key: string;
  url: string;
  pathLabel: string;
}

interface ResourceGroupView {
  key: string;
  icon: IconName | null;
  badge: string;
  color: ResourceColorKey;
  typeLabel: string;
  links: ResourceLinkView[];
}

function safeIdPart(value: string): string {
  return value.replace(/[^a-zA-Z0-9_-]/g, "-");
}

/** Grouped resource links with an accessible hover/focus/click popover. */
export function useResourceGroupPopover(
  paperId: () => string,
  links: () => LinkItem[] | undefined,
) {
  const resourceGroups = computed<ResourceGroupView[]>(() => {
    const groups = new Map<string, ResourceGroupView>();
    for (const [index, link] of (links() || []).entries()) {
      const url = String(link?.url || "").trim();
      if (!url) continue;
      const info = resolveResourceIcon({ label: link.label, url });
      const key = info.icon ? `icon:${info.icon}` : `badge:${info.badge}`;
      let group = groups.get(key);
      if (!group) {
        group = {
          key,
          icon: info.icon,
          badge: info.badge,
          color: info.color,
          typeLabel: info.typeLabel,
          links: [],
        };
        groups.set(key, group);
      }
      group.links.push({
        ...info,
        key: `${url}-${index}`,
        url,
        pathLabel: compactUrl(url),
      });
    }
    return [...groups.values()];
  });

  const openGroupKey = ref<string | null>(null);
  const pinnedGroupKey = ref<string | null>(null);
  const groupPanelStyle = ref<Record<string, string>>({});
  let groupCloseTimer: number | undefined;
  let groupAnchor: DOMRect | null = null;
  let suppressGroupFocusOpenUntil = 0;

  function groupPanelId(key: string): string {
    return `resource-panel-${safeIdPart(paperId())}-${safeIdPart(key)}`;
  }

  function groupButtonId(key: string): string {
    return `resource-button-${safeIdPart(paperId())}-${safeIdPart(key)}`;
  }

  function clearGroupCloseTimer(): void {
    if (groupCloseTimer !== undefined) {
      window.clearTimeout(groupCloseTimer);
      groupCloseTimer = undefined;
    }
  }

  function positionGroupPanel(key: string): void {
    const panel = document.getElementById(groupPanelId(key));
    const anchor = groupAnchor;
    if (!panel || !anchor) return;
    const width = panel.offsetWidth;
    const height = panel.offsetHeight;
    const margin = 10;
    const gap = 8;
    const left = Math.max(margin, Math.min(anchor.right - width, window.innerWidth - width - margin));
    let top = anchor.top - height - gap;
    if (top < margin) {
      top = Math.min(anchor.bottom + gap, Math.max(margin, window.innerHeight - height - margin));
    }
    groupPanelStyle.value = {
      left: `${Math.round(left)}px`,
      top: `${Math.round(top)}px`,
      visibility: "visible",
    };
  }

  async function openGroup(key: string, anchorEl: HTMLElement, pin = false): Promise<void> {
    clearGroupCloseTimer();
    if (pin) pinnedGroupKey.value = key;
    else if (pinnedGroupKey.value && pinnedGroupKey.value !== key) pinnedGroupKey.value = null;
    groupAnchor = anchorEl.getBoundingClientRect();
    if (openGroupKey.value !== key) {
      groupPanelStyle.value = { left: "0px", top: "0px", visibility: "hidden" };
      openGroupKey.value = key;
      await nextTick();
    }
    if (openGroupKey.value === key) positionGroupPanel(key);
  }

  function closeGroup(restoreFocus = false): void {
    clearGroupCloseTimer();
    const key = openGroupKey.value;
    openGroupKey.value = null;
    pinnedGroupKey.value = null;
    groupPanelStyle.value = {};
    groupAnchor = null;
    if (restoreFocus && key) {
      suppressGroupFocusOpenUntil = Date.now() + 400;
      window.requestAnimationFrame(() => {
        document.getElementById(groupButtonId(key))?.focus();
      });
    }
  }

  function groupWrapperFrom(event: Event): HTMLElement | null {
    return event.currentTarget instanceof HTMLElement ? event.currentTarget : null;
  }

  function onGroupPointerEnter(key: string, event: PointerEvent): void {
    if (event.pointerType === "touch") return;
    const wrapper = groupWrapperFrom(event);
    if (!wrapper) return;
    void openGroup(key, wrapper, pinnedGroupKey.value === key);
  }

  function onGroupPointerLeave(key: string): void {
    if (pinnedGroupKey.value === key) return;
    clearGroupCloseTimer();
    groupCloseTimer = window.setTimeout(() => {
      groupCloseTimer = undefined;
      if (openGroupKey.value === key && pinnedGroupKey.value !== key) {
        openGroupKey.value = null;
        groupPanelStyle.value = {};
        groupAnchor = null;
      }
    }, 150);
  }

  function toggleGroup(key: string, event: MouseEvent): void {
    const trigger = event.currentTarget;
    if (!(trigger instanceof HTMLElement)) return;
    const wrapper = trigger.closest<HTMLElement>(".resource-group");
    if (!wrapper) return;
    if (openGroupKey.value === key && pinnedGroupKey.value === key) {
      closeGroup(false);
      return;
    }
    void openGroup(key, wrapper, true);
  }

  function onGroupFocusIn(key: string, event: FocusEvent): void {
    if (Date.now() < suppressGroupFocusOpenUntil) return;
    const wrapper = groupWrapperFrom(event);
    const target = event.target;
    if (!wrapper || !(target instanceof HTMLElement)) return;
    if (target.matches(":focus-visible") && openGroupKey.value !== key) {
      void openGroup(key, wrapper, false);
    }
  }

  function onGroupFocusOut(key: string, event: FocusEvent): void {
    const wrapper = groupWrapperFrom(event);
    const next = event.relatedTarget;
    if (wrapper && next instanceof Node && wrapper.contains(next)) return;
    if (openGroupKey.value === key) closeGroup(false);
  }

  function onDocumentPointerDown(event: PointerEvent): void {
    const target = event.target;
    if (target instanceof Element && target.closest(".resource-group.is-open")) return;
    closeGroup(false);
  }

  function onGroupEscape(key: string): void {
    if (openGroupKey.value === key) closeGroup(true);
  }

  function onViewportChange(): void {
    if (openGroupKey.value) closeGroup(false);
  }

  watch(openGroupKey, (key) => {
    if (key) document.addEventListener("pointerdown", onDocumentPointerDown, true);
    else document.removeEventListener("pointerdown", onDocumentPointerDown, true);
  });
  watch(paperId, () => closeGroup(false));

  onMounted(() => {
    window.addEventListener("resize", onViewportChange);
    window.addEventListener("scroll", onViewportChange, true);
  });
  onBeforeUnmount(() => {
    window.removeEventListener("resize", onViewportChange);
    window.removeEventListener("scroll", onViewportChange, true);
    document.removeEventListener("pointerdown", onDocumentPointerDown, true);
    clearGroupCloseTimer();
  });

  return {
    resourceGroups,
    openGroupKey,
    groupPanelStyle,
    groupPanelId,
    groupButtonId,
    closeGroup,
    onGroupPointerEnter,
    onGroupPointerLeave,
    toggleGroup,
    onGroupFocusIn,
    onGroupFocusOut,
    onGroupEscape,
  };
}
