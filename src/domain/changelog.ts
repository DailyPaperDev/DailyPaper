import changelogData from "../../changelog.json";
import { currentLocale } from "../i18n";

interface LocalizedChangelogText {
  "zh-CN": string;
  "en-US": string;
}

interface ChangelogEntry {
  version: string;
  date: string;
  title: LocalizedChangelogText;
  items: LocalizedChangelogText[];
}

interface ChangelogFile {
  releases: ChangelogEntry[];
}

const data = changelogData as ChangelogFile;

export const APP_CHANGELOG: ChangelogEntry[] = data.releases;

export function changelogText(text: LocalizedChangelogText): string {
  return currentLocale() === "en-US" ? text["en-US"] : text["zh-CN"];
}
