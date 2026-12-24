import { computed } from "vue";
import { useI18n } from "vue-i18n";
import { PAGE_SIZE_OPTIONS } from "../../stores/ui";

export type PageSizeLabel = "long" | "short";

export interface PagerOption {
  value: number;
  label: string;
}

export function usePageSizeOptions(variant: PageSizeLabel = "short") {
  const { t } = useI18n();
  return computed<PagerOption[]>(() => PAGE_SIZE_OPTIONS.map((size) => ({
    value: size,
    label: t(variant === "long" ? "pager.pageSizeOption" : "pager.pageSizeOptionShort", { size }),
  })));
}
