import { describe, expect, it } from "vitest";
import { nextTick } from "vue";
import ContextMenu from "../../src/components/ui/ContextMenu.vue";
import { keydown, mountWithI18n, pointerdown } from "./helpers";

async function settle(): Promise<void> {
  await nextTick();
  await nextTick();
}

function menuEl(): HTMLElement | null {
  return document.body.querySelector<HTMLElement>(".context-menu");
}

describe("ContextMenu", () => {
  it("renders nothing when closed", () => {
    mountWithI18n(ContextMenu, {
      props: { open: false, x: 10, y: 10 },
      slots: { default: "<button class=\"item\">A</button>" },
    });
    expect(menuEl()).toBeNull();
  });

  it("teleports menu to body with slot content, aria and position styles", async () => {
    mountWithI18n(ContextMenu, {
      props: { open: true, x: 120, y: 90, width: 200, maxHeight: 320, ariaLabel: "右键菜单" },
      slots: { default: "<button class=\"item\">打开</button><span class=\"second\">第二项</span>" },
    });
    await settle();
    const menu = menuEl();
    expect(menu).not.toBeNull();
    expect(menu!.parentElement).toBe(document.body);
    expect(menu!.getAttribute("role")).toBe("menu");
    expect(menu!.getAttribute("aria-label")).toBe("右键菜单");
    expect(menu!.querySelector(".item")?.textContent).toBe("打开");
    expect(menu!.querySelector(".second")?.textContent).toBe("第二项");
    expect(menu!.style.left).toBe("120px");
    expect(menu!.style.top).toBe("90px");
    expect(menu!.style.width).toBe("200px");
    expect(menu!.style.maxHeight).toBe("320px");
  });

  it("clamps negative coordinates and omits optional size styles", async () => {
    mountWithI18n(ContextMenu, {
      props: { open: true, x: -30, y: -20 },
      slots: { default: "<button>A</button>" },
    });
    await settle();
    const menu = menuEl()!;
    expect(menu.style.left).toBe("8px");
    expect(menu.style.top).toBe("8px");
    expect(menu.style.width).toBe("");
    expect(menu.style.maxHeight).toBe("");
  });

  it("emits close on outside pointerdown but not inside the menu", async () => {
    const wrapper = mountWithI18n(ContextMenu, {
      props: { open: true, x: 10, y: 10 },
      slots: { default: "<button class=\"item\">A</button>" },
    });
    await settle();
    pointerdown(menuEl()!.querySelector(".item")!);
    expect(wrapper.emitted("close")).toBeUndefined();
    pointerdown(document.body);
    expect(wrapper.emitted("close")).toHaveLength(1);
  });

  it("emits close on Escape only", async () => {
    const wrapper = mountWithI18n(ContextMenu, {
      props: { open: true, x: 10, y: 10 },
      slots: { default: "<button>A</button>" },
    });
    await settle();
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    expect(wrapper.emitted("close")).toBeUndefined();
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    expect(wrapper.emitted("close")).toHaveLength(1);
  });

  it("emits close on window scroll and resize, and detaches listeners when closed", async () => {
    const wrapper = mountWithI18n(ContextMenu, {
      props: { open: true, x: 10, y: 10 },
      slots: { default: "<button>A</button>" },
    });
    await settle();
    window.dispatchEvent(new Event("scroll"));
    expect(wrapper.emitted("close")).toHaveLength(1);
    window.dispatchEvent(new Event("resize"));
    expect(wrapper.emitted("close")).toHaveLength(2);

    await wrapper.setProps({ open: false });
    await settle();
    expect(menuEl()).toBeNull();
    window.dispatchEvent(new Event("resize"));
    pointerdown(document.body);
    expect(wrapper.emitted("close")).toHaveLength(2);
  });

  it("prevents native contextmenu on the menu", async () => {
    mountWithI18n(ContextMenu, {
      props: { open: true, x: 10, y: 10 },
      slots: { default: "<button>A</button>" },
    });
    await settle();
    const event = new Event("contextmenu", { bubbles: true, cancelable: true });
    menuEl()!.dispatchEvent(event);
    expect(event.defaultPrevented).toBe(true);
  });

  it("repositions when coordinates change while open", async () => {
    const wrapper = mountWithI18n(ContextMenu, {
      props: { open: true, x: 40, y: 50, width: 150 },
      slots: { default: "<button>A</button>" },
    });
    await settle();
    expect(menuEl()!.style.left).toBe("40px");
    expect(menuEl()!.style.top).toBe("50px");
    await wrapper.setProps({ x: 220, y: 180 });
    await settle();
    expect(menuEl()!.style.left).toBe("220px");
    expect(menuEl()!.style.top).toBe("180px");
    expect(menuEl()!.style.width).toBe("150px");
  });
});
