import type { PdfAnnotation, PdfAnnotationKind } from "../types/api";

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

export function sortAnnotations(items: PdfAnnotation[]): PdfAnnotation[] {
  return [...items].sort((left, right) => (
    left.pageIndex - right.pageIndex
    || left.createdAt.localeCompare(right.createdAt)
    || left.id.localeCompare(right.id)
  ));
}

export function annotationQuoteLabel(annotation: PdfAnnotation): string {
  const quote = annotation.quote.replace(/\s+/g, " ").trim();
  if (!quote) return `第 ${annotation.pageIndex + 1} 页选区`;
  return quote.length > 120 ? `${quote.slice(0, 117)}…` : quote;
}
