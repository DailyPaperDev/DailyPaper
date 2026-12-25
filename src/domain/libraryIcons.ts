import type { IconName } from "./icons";

export interface LibraryCollectionIcon {
  id: string;
  icon: IconName;
  color: string;
  labelKey: string;
}

export const DEFAULT_LIBRARY_COLLECTION_ICON = "folder";

export const LIBRARY_COLLECTION_ICONS: LibraryCollectionIcon[] = [
  { id: "folder", icon: "folder", color: "#3b82f6", labelKey: "library.iconFolder" },
  { id: "star", icon: "star", color: "#f59e0b", labelKey: "library.iconStar" },
  { id: "heart", icon: "heart", color: "#f43f5e", labelKey: "library.iconHeart" },
  { id: "book-open", icon: "book-open", color: "#10b981", labelKey: "library.iconBookOpen" },
  { id: "flask-conical", icon: "flask-conical", color: "#8b5cf6", labelKey: "library.iconFlask" },
  { id: "globe", icon: "globe", color: "#06b6d4", labelKey: "library.iconGlobe" },
  { id: "graduation-cap", icon: "graduation-cap", color: "#6366f1", labelKey: "library.iconGraduation" },
  { id: "microscope", icon: "microscope", color: "#14b8a6", labelKey: "library.iconMicroscope" },
  { id: "code", icon: "code", color: "#0284c7", labelKey: "library.iconCode" },
  { id: "database", icon: "database", color: "#f97316", labelKey: "library.iconDatabase" },
  { id: "library", icon: "library", color: "#dc2626", labelKey: "library.iconLibrary" },
  { id: "lightbulb", icon: "lightbulb", color: "#ca8a04", labelKey: "library.iconLightbulb" },
  { id: "rocket", icon: "rocket", color: "#db2777", labelKey: "library.iconRocket" },
  { id: "leaf", icon: "leaf", color: "#16a34a", labelKey: "library.iconLeaf" },
  { id: "palette", icon: "palette", color: "#c026d3", labelKey: "library.iconPalette" },
  { id: "compass", icon: "compass", color: "#65a30d", labelKey: "library.iconCompass" },
  { id: "atom", icon: "atom", color: "#0ea5e9", labelKey: "library.iconAtom" },
  { id: "dna", icon: "dna", color: "#e11d48", labelKey: "library.iconDna" },
  { id: "telescope", icon: "telescope", color: "#7c3aed", labelKey: "library.iconTelescope" },
  { id: "test-tube", icon: "test-tube", color: "#d97706", labelKey: "library.iconTestTube" },
];

export function collectionIcon(id?: string | null): LibraryCollectionIcon {
  return LIBRARY_COLLECTION_ICONS.find((item) => item.id === id)
    || LIBRARY_COLLECTION_ICONS[0];
}
