import type { PdfAnnotation, PdfAnnotationKind, PdfAnnotationPage } from "../types/api";

export const PDF_MARK_COLORS = [
  { value: "#ffd84d", name: "黄" },
  { value: "#7fd68a", name: "绿" },
  { value: "#71b7ff", name: "蓝" },
  { value: "#ff8fb3", name: "粉" },
] as const;

export const PDF_KIND_LABELS: Record<PdfAnnotationKind, string> = {
  highlight: "高亮",
  underline: "下划线",
  strikeout: "删除线",
};

export interface TextQuadLike {
  upperLeft: { x: number; y: number };
  upperRight: { x: number; y: number };
  lowerLeft: { x: number; y: number };
  lowerRight: { x: number; y: number };
}

export function quadNumbers(quad: TextQuadLike): number[] {
  return [
    quad.upperLeft.x,
    quad.upperLeft.y,
    quad.upperRight.x,
    quad.upperRight.y,
    quad.lowerRight.x,
    quad.lowerRight.y,
    quad.lowerLeft.x,
    quad.lowerLeft.y,
  ].map((value) => Math.round(value * 10000) / 10000);
}

export function quadCorners(quad: number[]): Array<[number, number]> {
  if (quad.length !== 8) return [];
  return [
    [quad[0], quad[1]],
    [quad[2], quad[3]],
    [quad[4], quad[5]],
    [quad[6], quad[7]],
  ];
}

export function annotationPages(annotation: PdfAnnotation): PdfAnnotationPage[] {
  const pages = Array.isArray(annotation.pages)
    ? annotation.pages.filter((page) => Array.isArray(page.quads) && page.quads.length > 0)
    : [];
  if (pages.length) return [...pages].sort((left, right) => left.pageIndex - right.pageIndex);
  if (Array.isArray(annotation.quads) && annotation.quads.length > 0) {
    return [{ pageIndex: annotation.pageIndex, quads: annotation.quads }];
  }
  return [{ pageIndex: annotation.pageIndex, quads: [] }];
}

export function annotationPageIndexes(annotation: PdfAnnotation): number[] {
  return [...new Set(annotationPages(annotation).map((page) => page.pageIndex))];
}

export function annotationPageLabel(annotation: PdfAnnotation): string {
  const indexes = annotationPageIndexes(annotation);
  if (indexes.length <= 1) return `第 ${(indexes[0] ?? annotation.pageIndex) + 1} 页`;
  const contiguous = indexes.every((value, index) => index === 0 || value === indexes[index - 1] + 1);
  if (contiguous) return `第 ${indexes[0] + 1}–${indexes[indexes.length - 1] + 1} 页`;
  return `第 ${indexes.map((index) => index + 1).join("、")} 页`;
}

export function sortAnnotations(items: PdfAnnotation[]): PdfAnnotation[] {
  return [...items].sort((left, right) => (
    (annotationPages(left)[0]?.pageIndex ?? left.pageIndex) - (annotationPages(right)[0]?.pageIndex ?? right.pageIndex)
    || left.createdAt.localeCompare(right.createdAt)
    || left.id.localeCompare(right.id)
  ));
}

export interface AnnotationPageMark {
  annotation: PdfAnnotation;
  quads: number[][];
  showNoteBadge: boolean;
}

export function annotationsForPage(items: PdfAnnotation[], pageIndex: number): AnnotationPageMark[] {
  const marks: AnnotationPageMark[] = [];
  for (const annotation of items) {
    const pages = annotationPages(annotation).filter((page) => page.quads.length > 0);
    const page = pages.find((entry) => entry.pageIndex === pageIndex);
    if (!page) continue;
    const isLastPage = pages[pages.length - 1]?.pageIndex === pageIndex;
    marks.push({
      annotation,
      quads: page.quads,
      showNoteBadge: isLastPage && Boolean(annotation.note.trim()),
    });
  }
  return marks;
}

export function annotationQuoteLabel(annotation: PdfAnnotation): string {
  const quote = annotation.quote.replace(/\s+/g, " ").trim();
  if (!quote) return `${annotationPageLabel(annotation)}选区`;
  return quote.length > 120 ? `${quote.slice(0, 117)}…` : quote;
}

export function withAlpha(hex: string, alpha: number): string {
  const match = /^#?([0-9a-f]{6})$/i.exec(hex.trim());
  if (!match) return `rgb(255 216 77 / ${alpha})`;
  const value = Number.parseInt(match[1], 16);
  const red = (value >> 16) & 255;
  const green = (value >> 8) & 255;
  const blue = value & 255;
  return `rgb(${red} ${green} ${blue} / ${alpha})`;
}
