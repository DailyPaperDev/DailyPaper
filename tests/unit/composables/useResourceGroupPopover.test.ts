import { mount } from "@vue/test-utils";
import { defineComponent, h, nextTick, ref } from "vue";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useResourceGroupPopover } from "../../../src/composables/useResourceGroupPopover";
import type { LinkItem } from "../../../src/types/api";

function mountPopover(
  paperId = "p1",
  links: LinkItem[] | undefined = [
    { label: "github", url: "https://github.com/org/repo" },
    { label: "Code repo", url: "https://github.com/org/other" },
    { label: "Dataset", url: "https://example.org/data" },
  ],
) {
  const pid = ref(paperId);
  const linkRef = ref<LinkItem[] | undefined>(links);
  let state!: ReturnType<typeof useResourceGroupPopover>;
  const Wrapper = defineComponent({
    setup() {
      state = useResourceGroupPopover(() => pid.value, () => linkRef.value);
      return () => h("div");
    },
  });
  const wrapper = mount(Wrapper);
  return { wrapper, state, pid, linkRef };
}

function rect(overrides: Partial<DOMRect> = {}): DOMRect {
  return {
    left: 200,
    top: 200,
    right: 300,
    bottom: 220,
    width: 100,
    height: 20,
    x: 200,
    y: 200,
    toJSON: () => ({}),
    ...overrides,
  } as DOMRect;
}

function setupGroupDom(state: ReturnType<typeof useResourceGroupPopover>, key = "icon:github") {
  const wrapperEl = document.createElement("div");
  wrapperEl.className = "resource-group";
  const trigger = document.createElement("button");
  wrapperEl.appendChild(trigger);
  document.body.appendChild(wrapperEl);

  const panel = document.createElement("div");
  panel.id = state.groupPanelId(key);
  Object.defineProperty(panel, "offsetWidth", { value: 120, configurable: true });
  Object.defineProperty(panel, "offsetHeight", { value: 80, configurable: true });
  document.body.appendChild(panel);

  return { wrapperEl, trigger, panel };
}

beforeEach(() => {
  vi.spyOn(window, "requestAnimationFrame").mockImplementation((callback) => {
    callback(0);
    return 1;
  });
});

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
  document.body.innerHTML = "";
});

describe("useResourceGroupPopover grouping", () => {
  it("groups links by resolved icon and skips empty URLs", () => {
    const { wrapper, state } = mountPopover();
    const groups = state.resourceGroups.value;
    expect(groups.map((group) => group.key)).toEqual(["icon:github", "icon:database"]);
    expect(groups[0]).toMatchObject({
      icon: "github",
      color: "github",
      badge: "",
      typeLabel: "GitHub 代码仓库",
    });
    expect(groups[0].links).toHaveLength(2);
    expect(groups[0].links[0]).toMatchObject({
      url: "https://github.com/org/repo",
      pathLabel: "github.com/org/repo",
    });
    expect(groups[0].links[1]).toMatchObject({
      url: "https://github.com/org/other",
      pathLabel: "github.com/org/other",
    });
    expect(groups[0].links[0].key).toBe("https://github.com/org/repo-0");
    expect(groups[1].links[0].pathLabel).toBe("example.org/data");
    wrapper.unmount();
  });

  it("updates groups reactively and handles missing link lists", async () => {
    const { wrapper, state, linkRef } = mountPopover("p1", []);
    expect(state.resourceGroups.value).toEqual([]);
    linkRef.value = undefined;
    expect(state.resourceGroups.value).toEqual([]);

    linkRef.value = [
      { label: "Other", url: "https://unknown.example/path" },
      { label: "", url: "https://unknown.example/other" },
    ];
    await nextTick();
    expect(state.resourceGroups.value).toHaveLength(1);
    expect(state.resourceGroups.value[0].icon).toBe("external-link");
    expect(state.resourceGroups.value[0].links).toHaveLength(2);

    linkRef.value = [{ label: "empty", url: "   " }];
    await nextTick();
    expect(state.resourceGroups.value).toEqual([]);
    wrapper.unmount();
  });

  it("builds sanitized panel and button ids", () => {
    const { wrapper, state } = mountPopover("paper/1 2", []);
    expect(state.groupPanelId("icon:github")).toBe("resource-panel-paper-1-2-icon-github");
    expect(state.groupButtonId("badge:链")).toContain("resource-button-paper-1-2-badge-");
    wrapper.unmount();
  });
});

describe("useResourceGroupPopover open/close", () => {
  it("opens pinned groups from toggle clicks and positions the panel", async () => {
    const { wrapper, state } = mountPopover();
    const { wrapperEl, trigger, panel } = setupGroupDom(state);
    wrapperEl.getBoundingClientRect = () => rect();

    state.toggleGroup("icon:github", { currentTarget: trigger } as unknown as MouseEvent);
    await nextTick();
    await nextTick();

    expect(state.openGroupKey.value).toBe("icon:github");
    expect(state.groupPanelStyle.value).toEqual({
      left: "180px",
      top: "112px",
      visibility: "visible",
    });
    expect(panel.id).toBe(state.groupPanelId("icon:github"));

    // Clicking the same pinned trigger closes it.
    state.toggleGroup("icon:github", { currentTarget: trigger } as unknown as MouseEvent);
    expect(state.openGroupKey.value).toBeNull();
    expect(state.groupPanelStyle.value).toEqual({});
    wrapper.unmount();
  });

  it("clamps the panel inside the viewport near the edges", async () => {
    const { wrapper, state } = mountPopover();
    const { wrapperEl, trigger } = setupGroupDom(state);
    wrapperEl.getBoundingClientRect = () => rect({ left: 0, top: 40, right: 50, bottom: 60, width: 50, height: 20 });

    state.toggleGroup("icon:github", { currentTarget: trigger } as unknown as MouseEvent);
    await nextTick();
    await nextTick();
    expect(state.groupPanelStyle.value).toEqual({
      left: "10px",
      top: "68px",
      visibility: "visible",
    });
    wrapper.unmount();
  });

  it("opens on mouse pointer enter but ignores touch and non-element targets", async () => {
    const { wrapper, state } = mountPopover();
    const { wrapperEl } = setupGroupDom(state);
    wrapperEl.getBoundingClientRect = () => rect();

    state.onGroupPointerEnter("icon:github", {
      pointerType: "mouse",
      currentTarget: null,
    } as unknown as PointerEvent);
    expect(state.openGroupKey.value).toBeNull();

    state.onGroupPointerEnter("icon:github", {
      pointerType: "touch",
      currentTarget: wrapperEl,
    } as unknown as PointerEvent);
    await nextTick();
    expect(state.openGroupKey.value).toBeNull();

    state.onGroupPointerEnter("icon:github", {
      pointerType: "mouse",
      currentTarget: wrapperEl,
    } as unknown as PointerEvent);
    await nextTick();
    await nextTick();
    expect(state.openGroupKey.value).toBe("icon:github");
    expect(state.groupPanelStyle.value.visibility).toBe("visible");
    wrapper.unmount();
  });

  it("closes after a 150ms pointer leave delay unless the group is pinned", async () => {
    vi.useFakeTimers();
    const { wrapper, state } = mountPopover();
    const { wrapperEl, trigger } = setupGroupDom(state);
    wrapperEl.getBoundingClientRect = () => rect();

    state.onGroupPointerEnter("icon:github", {
      pointerType: "mouse",
      currentTarget: wrapperEl,
    } as unknown as PointerEvent);
    await nextTick();
    state.onGroupPointerLeave("icon:github");
    await vi.advanceTimersByTimeAsync(149);
    expect(state.openGroupKey.value).toBe("icon:github");
    await vi.advanceTimersByTimeAsync(1);
    expect(state.openGroupKey.value).toBeNull();

    // Pinned groups ignore pointer leave.
    state.toggleGroup("icon:github", { currentTarget: trigger } as unknown as MouseEvent);
    await nextTick();
    state.onGroupPointerLeave("icon:github");
    await vi.advanceTimersByTimeAsync(500);
    expect(state.openGroupKey.value).toBe("icon:github");
    wrapper.unmount();
  });

  it("ignores toggle events without an element target or group wrapper", () => {
    const { wrapper, state } = mountPopover();
    state.toggleGroup("icon:github", { currentTarget: null } as unknown as MouseEvent);
    expect(state.openGroupKey.value).toBeNull();

    const orphan = document.createElement("button");
    state.toggleGroup("icon:github", { currentTarget: orphan } as unknown as MouseEvent);
    expect(state.openGroupKey.value).toBeNull();
    wrapper.unmount();
  });

  it("closes on outside pointerdown but keeps open for clicks inside an open group", async () => {
    const { wrapper, state } = mountPopover();
    const { wrapperEl, trigger } = setupGroupDom(state);
    wrapperEl.getBoundingClientRect = () => rect();

    state.toggleGroup("icon:github", { currentTarget: trigger } as unknown as MouseEvent);
    await nextTick();
    await nextTick();
    expect(state.openGroupKey.value).toBe("icon:github");

    const openGroup = document.createElement("div");
    openGroup.className = "resource-group is-open";
    const child = document.createElement("span");
    openGroup.appendChild(child);
    document.body.appendChild(openGroup);
    child.dispatchEvent(new Event("pointerdown", { bubbles: true }));
    expect(state.openGroupKey.value).toBe("icon:github");

    document.body.dispatchEvent(new Event("pointerdown", { bubbles: true }));
    expect(state.openGroupKey.value).toBeNull();
    wrapper.unmount();
  });

  it("opens on keyboard focus-visible and closes on focus out", async () => {
    const { wrapper, state } = mountPopover();
    const { wrapperEl, trigger } = setupGroupDom(state);
    wrapperEl.getBoundingClientRect = () => rect();
    (trigger as unknown as { matches: () => boolean }).matches = () => true;

    state.onGroupFocusIn("icon:github", {
      currentTarget: wrapperEl,
      target: trigger,
    } as unknown as FocusEvent);
    await nextTick();
    await nextTick();
    expect(state.openGroupKey.value).toBe("icon:github");

    // Non-focus-visible targets do not reopen a closed group.
    state.closeGroup(false);
    (trigger as unknown as { matches: () => boolean }).matches = () => false;
    state.onGroupFocusIn("icon:github", {
      currentTarget: wrapperEl,
      target: trigger,
    } as unknown as FocusEvent);
    expect(state.openGroupKey.value).toBeNull();

    // Focus moving within the group keeps it open; leaving closes it.
    (trigger as unknown as { matches: () => boolean }).matches = () => true;
    state.onGroupFocusIn("icon:github", {
      currentTarget: wrapperEl,
      target: trigger,
    } as unknown as FocusEvent);
    await nextTick();
    state.onGroupFocusOut("icon:github", {
      currentTarget: wrapperEl,
      relatedTarget: trigger,
    } as unknown as FocusEvent);
    expect(state.openGroupKey.value).toBe("icon:github");
    state.onGroupFocusOut("icon:github", {
      currentTarget: wrapperEl,
      relatedTarget: document.body,
    } as unknown as FocusEvent);
    expect(state.openGroupKey.value).toBeNull();
    wrapper.unmount();
  });

  it("closes on Escape and restores focus to the group button", async () => {
    const { wrapper, state } = mountPopover();
    const { wrapperEl, trigger } = setupGroupDom(state);
    wrapperEl.getBoundingClientRect = () => rect();
    const button = document.createElement("button");
    button.id = state.groupButtonId("icon:github");
    document.body.appendChild(button);

    state.toggleGroup("icon:github", { currentTarget: trigger } as unknown as MouseEvent);
    await nextTick();
    state.onGroupEscape("icon:github");
    expect(state.openGroupKey.value).toBeNull();
    expect(document.activeElement).toBe(button);

    // Escape on a closed group does nothing.
    state.onGroupEscape("icon:github");
    expect(state.openGroupKey.value).toBeNull();
    wrapper.unmount();
  });

  it("suppresses focus-open immediately after restoring focus on close", async () => {
    const { wrapper, state } = mountPopover();
    const { wrapperEl, trigger } = setupGroupDom(state);
    wrapperEl.getBoundingClientRect = () => rect();
    (trigger as unknown as { matches: () => boolean }).matches = () => true;

    state.toggleGroup("icon:github", { currentTarget: trigger } as unknown as MouseEvent);
    await nextTick();
    state.onGroupEscape("icon:github");
    state.onGroupFocusIn("icon:github", {
      currentTarget: wrapperEl,
      target: trigger,
    } as unknown as FocusEvent);
    expect(state.openGroupKey.value).toBeNull();
    wrapper.unmount();
  });

  it("closes when the window resizes or scrolls", async () => {
    const { wrapper, state } = mountPopover();
    const { wrapperEl, trigger } = setupGroupDom(state);
    wrapperEl.getBoundingClientRect = () => rect();

    state.toggleGroup("icon:github", { currentTarget: trigger } as unknown as MouseEvent);
    await nextTick();
    await nextTick();
    expect(state.openGroupKey.value).toBe("icon:github");
    window.dispatchEvent(new Event("resize"));
    expect(state.openGroupKey.value).toBeNull();

    state.toggleGroup("icon:github", { currentTarget: trigger } as unknown as MouseEvent);
    await nextTick();
    await nextTick();
    window.dispatchEvent(new Event("scroll"));
    expect(state.openGroupKey.value).toBeNull();
    wrapper.unmount();
  });

  it("closes the open group when the paper id changes", async () => {
    const { wrapper, state, pid } = mountPopover();
    const { wrapperEl, trigger } = setupGroupDom(state);
    wrapperEl.getBoundingClientRect = () => rect();

    state.toggleGroup("icon:github", { currentTarget: trigger } as unknown as MouseEvent);
    await nextTick();
    await nextTick();
    expect(state.openGroupKey.value).toBe("icon:github");

    pid.value = "p2";
    await nextTick();
    expect(state.openGroupKey.value).toBeNull();
    expect(state.groupPanelStyle.value).toEqual({});
    wrapper.unmount();
  });

  it("cleans up global listeners on unmount", async () => {
    const { wrapper, state } = mountPopover();
    const { wrapperEl, trigger } = setupGroupDom(state);
    wrapperEl.getBoundingClientRect = () => rect();
    state.toggleGroup("icon:github", { currentTarget: trigger } as unknown as MouseEvent);
    await nextTick();
    await nextTick();
    wrapper.unmount();

    window.dispatchEvent(new Event("resize"));
    // State remains untouched because listeners were removed.
    expect(state.openGroupKey.value).toBe("icon:github");
  });
});
