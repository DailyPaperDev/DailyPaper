import { describe, expect, it, vi } from "vitest";
import { nextTick } from "vue";
import AppModal from "../../src/components/ui/AppModal.vue";
import { keydown, mountWithI18n, pointerdown } from "./helpers";
import { translate as t } from "../../src/i18n";

async function settle(): Promise<void> {
  await nextTick();
  await nextTick();
}

function dialogEl(): HTMLElement {
  const el = document.body.querySelector<HTMLElement>(".app-modal-dialog");
  if (!el) throw new Error("dialog not rendered");
  return el;
}

function overlayEl(): HTMLElement {
  const el = document.body.querySelector<HTMLElement>(".app-modal-overlay");
  if (!el) throw new Error("overlay not rendered");
  return el;
}

describe("AppModal", () => {
  it("renders nothing when closed", () => {
    const wrapper = mountWithI18n(AppModal, {
      props: { open: false, title: "标题" },
      slots: { default: "<p>内容</p>" },
    });
    expect(wrapper.find(".app-modal-overlay").exists()).toBe(false);
    expect(document.body.querySelector(".app-modal-overlay")).toBeNull();
  });

  it("teleports dialog to body with title, slots, classes and aria attributes", async () => {
    const wrapper = mountWithI18n(AppModal, {
      props: {
        open: true,
        title: "测试标题",
        width: 420,
        dialogClass: "my-dialog",
        overlayClass: "my-overlay",
        footerClass: "my-footer",
        closeClass: "my-close",
        titleId: "custom-title",
        describedBy: "custom-desc",
        role: "alertdialog",
      },
      slots: {
        default: "<p class=\"body-slot\">正文</p>",
        footer: "<button class=\"footer-btn\">确定</button>",
        "header-actions": "<span class=\"header-action\">操作</span>",
      },
    });
    await settle();

    const overlay = overlayEl();
    expect(overlay.parentElement).toBe(document.body);
    expect(overlay.classList.contains("app-modal-overlay")).toBe(true);
    expect(overlay.classList.contains("my-overlay")).toBe(true);
    expect(overlay.getAttribute("role")).toBe("presentation");

    const dialog = dialogEl();
    expect(dialog.parentElement).toBe(overlay);
    expect(dialog.classList.contains("my-dialog")).toBe(true);
    expect(dialog.getAttribute("role")).toBe("alertdialog");
    expect(dialog.getAttribute("aria-modal")).toBe("true");
    expect(dialog.getAttribute("aria-labelledby")).toBe("custom-title");
    expect(dialog.getAttribute("aria-describedby")).toBe("custom-desc");
    expect(dialog.getAttribute("tabindex")).toBe("-1");
    expect((dialog as HTMLElement).style.width).toBe("420px");

    const heading = dialog.querySelector("h2");
    expect(heading?.textContent).toBe("测试标题");
    expect(heading?.id).toBe("custom-title");
    expect(dialog.querySelector(".header-action")?.textContent).toBe("操作");
    expect(dialog.querySelector(".body-slot")?.textContent).toBe("正文");

    const footer = dialog.querySelector("footer");
    expect(footer?.classList.contains("app-modal-actions")).toBe(true);
    expect(footer?.classList.contains("my-footer")).toBe(true);
    expect(footer?.querySelector(".footer-btn")?.textContent).toBe("确定");

    const close = dialog.querySelector<HTMLButtonElement>(".app-modal-close");
    expect(close?.classList.contains("my-close")).toBe(true);
    expect(close?.getAttribute("aria-label")).toBe(t("common.close"));
    expect(wrapper.find(".app-modal-dialog").exists()).toBe(false);
  });

  it("supports string width, default role, title slot and omits footer when no footer slot", async () => {
    mountWithI18n(AppModal, {
      props: { open: true, width: "50%", titleId: "slot-title" },
      slots: {
        title: "<h2 class=\"slot-title\">自定义标题</h2>",
        "header-actions": "<span class=\"header-action\">操作</span>",
      },
    });
    await settle();
    const dialog = dialogEl();
    expect(dialog.style.width).toBe("50%");
    expect(dialog.getAttribute("role")).toBe("dialog");
    expect(dialog.getAttribute("aria-labelledby")).toBe("slot-title");
    expect(dialog.querySelector(".slot-title")?.textContent).toBe("自定义标题");
    expect(dialog.querySelector(".header-action")).not.toBeNull();
    expect(dialog.querySelector("footer")).toBeNull();
    expect(dialog.querySelectorAll("h2")).toHaveLength(1);
  });

  it("omits width style when width is not provided and generates heading id", async () => {
    mountWithI18n(AppModal, { props: { open: true, title: "自动 ID" } });
    await settle();
    const dialog = dialogEl();
    expect(dialog.style.width).toBe("");
    const heading = dialog.querySelector("h2");
    expect(heading?.id).toMatch(/^app-modal-title-/);
    expect(dialog.getAttribute("aria-labelledby")).toBe(heading?.id);
  });

  it("emits close on Escape and overlay self pointerdown only", async () => {
    const wrapper = mountWithI18n(AppModal, {
      props: { open: true, title: "关闭测试" },
      slots: { default: "<button class=\"inner\">内部</button>" },
    });
    await settle();

    const dialog = dialogEl();
    const esc = keydown(dialog, "Escape");
    expect(esc.defaultPrevented).toBe(true);
    expect(wrapper.emitted("close")).toHaveLength(1);

    const inner = dialog.querySelector<HTMLElement>(".inner")!;
    pointerdown(inner);
    expect(wrapper.emitted("close")).toHaveLength(1);

    pointerdown(dialog);
    expect(wrapper.emitted("close")).toHaveLength(1);

    pointerdown(overlayEl());
    expect(wrapper.emitted("close")).toHaveLength(2);
  });

  it("blocks closing while busy", async () => {
    const wrapper = mountWithI18n(AppModal, {
      props: { open: true, title: "忙碌", busy: true },
      slots: { default: "<p>内容</p>" },
    });
    await settle();
    const dialog = dialogEl();
    expect(dialog.getAttribute("aria-busy")).toBe("true");
    const close = dialog.querySelector<HTMLButtonElement>(".app-modal-close")!;
    expect(close.disabled).toBe(true);

    close.click();
    keydown(dialog, "Escape");
    pointerdown(overlayEl());
    await nextTick();
    expect(wrapper.emitted("close")).toBeUndefined();
  });

  it("hides close button when closable is false and hides header without title", async () => {
    mountWithI18n(AppModal, {
      props: { open: true, title: "不可关闭", closable: false },
      slots: { default: "<p>内容</p>" },
    });
    await settle();
    expect(dialogEl().querySelector(".app-modal-close")).toBeNull();
    expect(dialogEl().querySelector("header")).not.toBeNull();
  });

  it("omits header when there is no title and not closable", async () => {
    mountWithI18n(AppModal, {
      props: { open: true, closable: false },
      slots: { default: "<p>无标题</p>" },
    });
    await settle();
    const dialog = dialogEl();
    expect(dialog.querySelector("header")).toBeNull();
    expect(dialog.getAttribute("aria-labelledby")).toBeNull();
  });

  it("focuses [data-autofocus] and traps Tab focus", async () => {
    const wrapper = mountWithI18n(AppModal, {
      props: { open: false, closable: false },
      attachTo: document.body,
      slots: {
        default: `
          <button id="first">first</button>
          <button id="auto" data-autofocus>auto</button>
          <button id="last">last</button>
        `,
      },
    });
    await wrapper.setProps({ open: true });
    await settle();

    const first = document.body.querySelector<HTMLButtonElement>("#first")!;
    const auto = document.body.querySelector<HTMLButtonElement>("#auto")!;
    const last = document.body.querySelector<HTMLButtonElement>("#last")!;
    expect(document.activeElement).toBe(auto);

    keydown(auto, "Tab");
    expect(document.activeElement).toBe(last);

    keydown(last, "Tab", { shiftKey: true });
    expect(document.activeElement).toBe(auto);

    keydown(auto, "Tab", { shiftKey: true });
    expect(document.activeElement).toBe(first);

    keydown(first, "Tab", { shiftKey: true });
    expect(document.activeElement).toBe(last);

    keydown(last, "Tab");
    expect(document.activeElement).toBe(first);
  });

  it("focuses dialog when there are no focusable elements", async () => {
    const wrapper = mountWithI18n(AppModal, {
      props: { open: false, closable: false },
      attachTo: document.body,
      slots: { default: "<p>纯文本</p>" },
    });
    await wrapper.setProps({ open: true });
    await settle();
    const dialog = dialogEl();
    expect(document.activeElement).toBe(dialog);
    const event = keydown(dialog, "Tab");
    expect(event.defaultPrevented).toBe(true);
    expect(document.activeElement).toBe(dialog);
  });

  it("focuses initial element when mounted already open", async () => {
    mountWithI18n(AppModal, {
      props: { open: true, title: "已打开" },
      attachTo: document.body,
      slots: { default: "<button id=\"open-auto\" data-autofocus>auto</button>" },
    });
    await settle();
    expect(document.activeElement).toBe(document.body.querySelector("#open-auto"));
  });

  it("restores focus to the trigger when closed", async () => {
    const trigger = document.createElement("button");
    trigger.textContent = "open";
    document.body.appendChild(trigger);
    trigger.focus();

    const wrapper = mountWithI18n(AppModal, {
      props: { open: false, title: "Focus restore" },
      attachTo: document.body,
      slots: { default: "<button id=\"modal-action\">action</button>" },
    });
    await wrapper.setProps({ open: true });
    await settle();
    expect(dialogEl().contains(document.activeElement)).toBe(true);

    await wrapper.setProps({ open: false });
    await settle();
    expect(document.activeElement).toBe(trigger);
    trigger.remove();
  });
});
