import { afterEach } from "vitest";
import { mount, type MountingOptions, type VueWrapper } from "@vue/test-utils";
import { createPinia, setActivePinia, type Pinia } from "pinia";
import type { Component } from "vue";
import { i18n } from "../../src/i18n";

const mounted: Array<{ unmount(): void }> = [];

export function mountWithI18n(
  component: Component,
  options: MountingOptions<any> = {},
): VueWrapper<any> {
  const plugins = options.global?.plugins ? [...options.global.plugins] : [];
  const wrapper = mount(component as any, {
    ...options,
    global: { ...options.global, plugins: [i18n, ...plugins] },
  } as any) as VueWrapper<any>;
  mounted.push(wrapper);
  return wrapper;
}

export function mountWithPinia(
  component: Component,
  options: MountingOptions<any> = {},
): { wrapper: VueWrapper<any>; pinia: Pinia } {
  const pinia = createPinia();
  setActivePinia(pinia);
  const plugins = options.global?.plugins ? [...options.global.plugins] : [];
  const wrapper = mount(component as any, {
    ...options,
    global: { ...options.global, plugins: [pinia, i18n, ...plugins] },
  } as any) as VueWrapper<any>;
  mounted.push(wrapper);
  return { wrapper, pinia };
}

export function createTestPinia(): Pinia {
  const pinia = createPinia();
  setActivePinia(pinia);
  return pinia;
}

export function keydown(target: EventTarget, key: string, init: KeyboardEventInit = {}): KeyboardEvent {
  const event = new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...init });
  target.dispatchEvent(event);
  return event;
}

export function pointerdown(target: EventTarget): Event {
  const event = new Event("pointerdown", { bubbles: true, cancelable: true });
  target.dispatchEvent(event);
  return event;
}

afterEach(() => {
  while (mounted.length) {
    const wrapper = mounted.pop();
    try {
      wrapper?.unmount();
    } catch {
      // setup 已清理 DOM 时忽略卸载异常
    }
  }
});
