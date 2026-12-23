import type { PdfAnnotation, PdfAnnotationKind, PdfAnnotationPage } from "../types/api";
import { joinList, translate as t } from "../i18n";

export const PDF_MARK_COLORS = [
  { value: "#ffd84d", colorKey: "yellow" },
  { value: "#7fd68a", colorKey: "green" },
  { value: "#71b7ff", colorKey: "blue" },
  { value: "#ff8fb3", colorKey: "pink" },
] as const;

export function markColorName(value: string): string {
  const color = PDF_MARK_COLORS.find((item) => item.value === value) ?? PDF_MARK_COLORS[0];
  return t(`annotations.colors.${color.colorKey}`);
}

export function pdfKindLabel(kind: PdfAnnotationKind): string {
  return t(`annotations.kind.${kind}`);
}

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
  if (indexes.length <= 1) return t("annotations.page", { page: (indexes[0] ?? annotation.pageIndex) + 1 });
  const contiguous = indexes.every((value, index) => index === 0 || value === indexes[index - 1] + 1);
  if (contiguous) {
    return t("annotations.pageRange", {
      start: indexes[0] + 1,
      end: indexes[indexes.length - 1] + 1,
    });
  }
  return t("annotations.pageList", {
    pages: joinList(indexes.map((index) => String(index + 1))),
  });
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
  if (!quote) return t("annotations.selection", { page: annotationPageLabel(annotation) });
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

export interface PdfPointTransform {
  toPixels(point: { x: number; y: number }): { x: number; y: number };
}

export interface PdfPageContextLike {
  transform: PdfPointTransform;
}

export interface AnnotationRevealRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface AnnotationMarkLine {
  x1: number;
  y1: number;
  x2: number;
  y2: number;
}

export function annotationRevealRect(
  annotation: PdfAnnotation,
  pageIndex: number,
): AnnotationRevealRect | null {
  const pages = annotationPages(annotation);
  const page = pages.find((entry) => entry.pageIndex === pageIndex) ?? pages[0];
  if (!page) return null;
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (const quad of page.quads) {
    for (const [x, y] of quadCorners(quad)) {
      if (!Number.isFinite(x) || !Number.isFinite(y)) continue;
      if (x < minX) minX = x;
      if (y < minY) minY = y;
      if (x > maxX) maxX = x;
      if (y > maxY) maxY = y;
    }
  }
  if (!Number.isFinite(minX) || !Number.isFinite(minY) || !Number.isFinite(maxX) || !Number.isFinite(maxY)) {
    return null;
  }
  return { x: minX, y: minY, width: Math.max(0, maxX - minX), height: Math.max(0, maxY - minY) };
}

export function annotationQuadPolygon(quad: number[], pageContext: PdfPageContextLike): string {
  return quadCorners(quad)
    .map(([x, y]) => {
      const point = pageContext.transform.toPixels({ x, y });
      return `${point.x.toFixed(2)},${point.y.toFixed(2)}`;
    })
    .join(" ");
}

export function annotationMarkLines(
  annotation: PdfAnnotation,
  quads: number[][],
  pageContext: PdfPageContextLike,
): AnnotationMarkLine[] {
  const lines: AnnotationMarkLine[] = [];
  for (const quad of quads) {
    const corners = quadCorners(quad);
    if (corners.length !== 4) continue;
    const [upperLeft, upperRight, lowerRight, lowerLeft] = corners;
    const start = annotation.kind === "strikeout"
      ? [(upperLeft[0] + lowerLeft[0]) / 2, (upperLeft[1] + lowerLeft[1]) / 2]
      : lowerLeft;
    const end = annotation.kind === "strikeout"
      ? [(upperRight[0] + lowerRight[0]) / 2, (upperRight[1] + lowerRight[1]) / 2]
      : lowerRight;
    const p1 = pageContext.transform.toPixels({ x: start[0], y: start[1] });
    const p2 = pageContext.transform.toPixels({ x: end[0], y: end[1] });
    lines.push({ x1: p1.x, y1: p1.y, x2: p2.x, y2: p2.y });
  }
  return lines;
}

export function annotationNoteBadgeTransform(
  quads: number[][],
  pageContext: PdfPageContextLike,
): string {
  const quad = quads[quads.length - 1] || [];
  const corners = quadCorners(quad);
  if (corners.length !== 4) return "translate(0 0)";
  const upperRight = corners[1];
  const point = pageContext.transform.toPixels({ x: upperRight[0], y: upperRight[1] });
  return `translate(${(point.x + 5).toFixed(2)} ${(point.y - 2).toFixed(2)})`;
}
