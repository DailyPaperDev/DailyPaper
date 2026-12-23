import type { Paper } from "../types/api";
import { joinList, translate as t } from "../i18n";

export function buildAiPrompt(paper: Paper): string {
  const content = paper.poolOnly
    ? t("prompt.abstract", { text: paper.abstract || paper.method })
    : t("prompt.details", {
        method: paper.method,
        contribution: paper.contribution,
        dataCode: paper.dataCode,
      });
  return [
    t("prompt.intro"),
    t("prompt.title", { title: paper.title }),
    t("prompt.journalDate", { journal: paper.journal, published: paper.published, doi: paper.doi }),
    content,
    t("prompt.tags", { tags: joinList(paper.tags || []) }),
    t("prompt.caution"),
    t("prompt.structure"),
  ].join("\n");
}
