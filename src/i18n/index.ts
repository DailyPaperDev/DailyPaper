import { createI18n } from "vue-i18n";
import zhCN from "./messages/zh-CN";
import enUS from "./messages/en-US";
import { poolPageMessages } from "./modules/poolPages";
import { storeMessages } from "./modules/stores";
import { domainMessages } from "./modules/domain";
import { paperMessages } from "./modules/paper";
import { pdfMessages } from "./modules/pdf";
import { settingsMessages } from "./modules/settings";
import { onboardingMessages } from "./modules/onboarding";
import { collectorMessages } from "./modules/collector";
import { libraryMessages } from "./modules/library";
import { agentMessages } from "./modules/agent";

type AppLocale = "zh-CN" | "en-US";

export const i18n = createI18n({
  legacy: false,
  globalInjection: true,
  locale: "zh-CN",
  fallbackLocale: "zh-CN",
  messages: {
    "zh-CN": {
      ...zhCN,
      ...poolPageMessages["zh-CN"],
      ...storeMessages["zh-CN"],
      ...domainMessages["zh-CN"],
      ...paperMessages["zh-CN"],
      ...pdfMessages["zh-CN"],
      ...settingsMessages["zh-CN"],
      ...onboardingMessages["zh-CN"],
      ...collectorMessages["zh-CN"],
      ...libraryMessages["zh-CN"],
      ...agentMessages["zh-CN"],
    },
    "en-US": {
      ...enUS,
      ...poolPageMessages["en-US"],
      ...storeMessages["en-US"],
      ...domainMessages["en-US"],
      ...paperMessages["en-US"],
      ...pdfMessages["en-US"],
      ...settingsMessages["en-US"],
      ...onboardingMessages["en-US"],
      ...collectorMessages["en-US"],
      ...libraryMessages["en-US"],
      ...agentMessages["en-US"],
    },
  },
});

export function translate(key: string, params?: Record<string, unknown>): string {
  return i18n.global.t(key, params ?? {}) as string;
}

export function setAppLocale(locale: string | null | undefined): void {
  if (locale !== "zh-CN" && locale !== "en-US") return;
  i18n.global.locale.value = locale;
  document.documentElement.lang = locale;
  document.documentElement.dataset.language = locale;
}

export function currentLocale(): AppLocale {
  return i18n.global.locale.value === "en-US" ? "en-US" : "zh-CN";
}

export function joinList(items: readonly string[]): string {
  return items.join(currentLocale() === "en-US" ? ", " : "、");
}
