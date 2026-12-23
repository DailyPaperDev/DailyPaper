export interface ChangelogEntry {
  version: string;
  versionKey?: string;
  date: string;
  titleKey: string;
  itemKeys: string[];
}

export const APP_CHANGELOG: ChangelogEntry[] = [
  {
    version: "0.4.0",
    date: "2026-12-22",
    titleKey: "changelog.v040.title",
    itemKeys: [
      "changelog.v040.item1",
      "changelog.v040.item2",
      "changelog.v040.item3",
      "changelog.v040.item4",
    ],
  },
  {
    version: "0.3.0",
    date: "2026-12-18",
    titleKey: "changelog.v030.title",
    itemKeys: [
      "changelog.v030.item1",
      "changelog.v030.item2",
      "changelog.v030.item3",
    ],
  },
];

export const UNRELEASED_CHANGELOG: ChangelogEntry = {
  version: "",
  versionKey: "changelog.unreleased.version",
  date: "",
  titleKey: "changelog.unreleased.title",
  itemKeys: [
    "changelog.unreleased.item1",
    "changelog.unreleased.item2",
    "changelog.unreleased.item3",
    "changelog.unreleased.item4",
    "changelog.unreleased.item5",
  ],
};
