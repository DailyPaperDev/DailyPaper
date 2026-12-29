/**
 * Pure URL query parsing helpers for page and operation state.
 *
 * Values are validated and length-limited so malformed or very large manual
 * query strings are ignored/canonicalized instead of reaching stores or APIs.
 * Sensitive or long free-text drafts (API keys, notes, descriptions) are
 * intentionally never serialized into URLs.
 */

import type { LibrarySort, PoolSort } from "../types/api";
import { isValidIsoDate } from "./collectRange";

type UrlQueryValue = string | null | undefined;
type UrlQuery = Record<string, UrlQueryValue | UrlQueryValue[]>;

const POOL_SORTS: readonly PoolSort[] = [
  "published",
  "published_asc",
  "collected",
  "interest",
  "curated",
  "journal",
];

export const PDF_QUERY_KEYS = [
  "pdf",
  "pdfPage",
  "pdfZoom",
  "pdfFit",
  "pdfNotes",
  "pdfAnnotation",
  "pdfAnchorX",
  "pdfAnchorY",
  "pdfAttachment",
] as const;

const OPEN_FIELDS = ["abstract", "method", "contribution"] as const;
type UrlCardField = (typeof OPEN_FIELDS)[number];

const ID_PATTERN = /^[A-Za-z0-9_-]{1,120}$/;
const OPEN_ID_PATTERN = /^[A-Za-z0-9_.-]{1,120}$/;
const MAX_OPEN_TOKENS = 100;
const MAX_ZH_IDS = 100;
const MAX_PDF_PAGE = 100000;
const MIN_PDF_ZOOM_PERCENT = 25;
const MAX_PDF_ZOOM_PERCENT = 800;

function firstQueryValue(value: UrlQueryValue | UrlQueryValue[] | undefined): string {
  if (Array.isArray(value)) {
    for (const item of value) {
      if (typeof item === "string") return item;
    }
    return "";
  }
  return typeof value === "string" ? value : "";
}

function listQueryValues(value: UrlQueryValue | UrlQueryValue[] | undefined): string[] {
  if (Array.isArray(value)) {
    return value.filter((item): item is string => typeof item === "string");
  }
  return typeof value === "string" ? [value] : [];
}

export const MAX_POOL_KEYWORDS = 20;
export const MAX_POOL_KEYWORD_LENGTH = 200;

export function normalizePoolKeywords(values: readonly string[]): string[] {
  const result: string[] = [];
  const seen = new Set<string>();
  for (const raw of values) {
    const text = raw.normalize("NFKC").replace(/\s+/g, " ").trim().slice(0, MAX_POOL_KEYWORD_LENGTH);
    if (!text) continue;
    const key = text.toLocaleLowerCase();
    if (seen.has(key)) continue;
    seen.add(key);
    result.push(text);
    if (result.length >= MAX_POOL_KEYWORDS) break;
  }
  return result;
}

export function parsePoolKeywords(query: UrlQuery): string[] {
  let values = listQueryValues(query.keywords).map((value) => value.trim()).filter(Boolean);
  if (!values.length) {
    values = listQueryValues(query.keyword).map((value) => value.trim()).filter(Boolean);
  }
  return normalizePoolKeywords(values);
}

export function queryValue(query: UrlQuery, key: string): string {
  return firstQueryValue(query[key]);
}

export function queryFlag(query: UrlQuery, key: string): boolean {
  return queryValue(query, key).trim() === "1";
}

function parsePositiveInt(
  raw: string | null | undefined,
  fallback: number,
  max = MAX_PDF_PAGE,
): number {
  const text = (raw || "").trim();
  if (!/^\d{1,7}$/.test(text)) return fallback;
  const value = Number(text);
  if (!Number.isSafeInteger(value) || value < 1) return fallback;
  return Math.min(value, max);
}

function parsePageSizeQuery(
  query: UrlQuery,
  options: readonly number[],
): number | null {
  const text = queryValue(query, "pageSize").trim();
  if (!/^\d{1,4}$/.test(text)) return null;
  const value = Number(text);
  return options.includes(value) ? value : null;
}

export interface PoolRouteState {
  date: string | null;
  query: string;
  keyword: string;
  keywords: string[];
  journal: string;
  published: string;
  sort: PoolSort;
  page: number;
  pageSize: number | null;
}

export function parsePoolRouteState(
  dateParam: unknown,
  query: UrlQuery,
  pageSizeOptions: readonly number[] = [10, 20, 50],
): PoolRouteState {
  const rawDate = typeof dateParam === "string" ? dateParam.trim().slice(0, 32) : "";
  const rawJournal = queryValue(query, "journal").trim().slice(0, 200);
  const rawPublished = queryValue(query, "published").trim().slice(0, 32);
  const rawSort = queryValue(query, "sort").trim();
  const keywords = parsePoolKeywords(query);
  return {
    date: isValidIsoDate(rawDate) ? rawDate : null,
    query: queryValue(query, "q").slice(0, 500),
    keyword: keywords[0] ?? "",
    keywords,
    journal: rawJournal && rawJournal !== "all" ? rawJournal : "all",
    published: rawPublished,
    sort: POOL_SORTS.includes(rawSort as PoolSort) ? (rawSort as PoolSort) : "published",
    page: parsePositiveInt(queryValue(query, "page"), 1),
    pageSize: parsePageSizeQuery(query, pageSizeOptions),
  };
}

interface ListRouteState {
  page: number;
  pageSize: number | null;
}

export function parseListRouteState(
  query: UrlQuery,
  pageSizeOptions: readonly number[] = [10, 20, 50],
): ListRouteState {
  return {
    page: parsePositiveInt(queryValue(query, "page"), 1),
    pageSize: parsePageSizeQuery(query, pageSizeOptions),
  };
}

export type RecommendView = "recommend" | "pool";

interface RecommendRouteState extends ListRouteState {
  date: string | null;
  view: RecommendView;
}

export function parseRecommendView(query: UrlQuery): RecommendView {
  return queryValue(query, "view").trim() === "pool" ? "pool" : "recommend";
}

export function parseRecommendRouteState(
  query: UrlQuery,
  pageSizeOptions: readonly number[] = [10, 20, 50],
): RecommendRouteState {
  const rawDate = queryValue(query, "date").trim();
  return {
    date: isValidIsoDate(rawDate) ? rawDate : null,
    view: parseRecommendView(query),
    page: parsePositiveInt(queryValue(query, "page"), 1),
    pageSize: parsePageSizeQuery(query, pageSizeOptions),
  };
}

const LIBRARY_SORTS: readonly LibrarySort[] = [
  "added",
  "published",
  "title",
  "rating",
  "authors",
  "journal",
  "added_asc",
  "published_asc",
  "title_desc",
  "rating_asc",
  "authors_desc",
  "journal_desc",
];

export interface LibraryRouteState {
  query: string;
  collectionId: string | null;
  tagId: string | null;
  sort: LibrarySort;
  page: number;
  pageSize: number | null;
}

export function parseLibraryRouteState(
  query: UrlQuery,
  pageSizeOptions: readonly number[] = [10, 20, 50],
): LibraryRouteState {
  const rawCollection = queryValue(query, "collection").trim();
  const rawTag = queryValue(query, "tag").trim();
  const rawSort = queryValue(query, "sort").trim();
  return {
    query: queryValue(query, "q").slice(0, 500),
    collectionId: ID_PATTERN.test(rawCollection) ? rawCollection : null,
    tagId: ID_PATTERN.test(rawTag) ? rawTag : null,
    sort: LIBRARY_SORTS.includes(rawSort as LibrarySort)
      ? (rawSort as LibrarySort)
      : "added",
    page: parsePositiveInt(queryValue(query, "page"), 1),
    pageSize: parsePageSizeQuery(query, pageSizeOptions),
  };
}

interface OpenFieldToken {
  paperId: string;
  field: UrlCardField;
}

export function parseOpenFields(query: UrlQuery): OpenFieldToken[] {
  const raw = queryValue(query, "open").slice(0, 8000);
  if (!raw) return [];
  const result: OpenFieldToken[] = [];
  const seen = new Set<string>();
  for (const part of raw.split(",")) {
    const token = part.trim();
    if (!token) continue;
    const dot = token.lastIndexOf(".");
    if (dot <= 0) continue;
    const paperId = token.slice(0, dot);
    const field = token.slice(dot + 1);
    if (!OPEN_ID_PATTERN.test(paperId)) continue;
    if (!OPEN_FIELDS.includes(field as UrlCardField)) continue;
    const key = `${paperId}.${field}`;
    if (seen.has(key)) continue;
    seen.add(key);
    result.push({ paperId, field: field as UrlCardField });
    if (result.length >= MAX_OPEN_TOKENS) break;
  }
  return result;
}

export function parseZhPaperIds(query: UrlQuery): string[] {
  const raw = queryValue(query, "zh").slice(0, 8000);
  if (!raw) return [];
  const result: string[] = [];
  const seen = new Set<string>();
  for (const part of raw.split(",")) {
    const id = part.trim();
    if (!ID_PATTERN.test(id) || seen.has(id)) continue;
    seen.add(id);
    result.push(id);
    if (result.length >= MAX_ZH_IDS) break;
  }
  return result;
}

export function parsePdfPaperId(query: UrlQuery): string | null {
  const raw = queryValue(query, "pdf").trim();
  return ID_PATTERN.test(raw) ? raw : null;
}

export function parsePdfPage(query: UrlQuery): number | null {
  const raw = queryValue(query, "pdfPage").trim();
  if (!/^\d{1,7}$/.test(raw)) return null;
  const value = Number(raw);
  if (!Number.isSafeInteger(value) || value < 1 || value > MAX_PDF_PAGE) return null;
  return value;
}

export function parsePdfZoomPercent(query: UrlQuery): number | null {
  const raw = queryValue(query, "pdfZoom").trim();
  if (!/^\d{1,4}$/.test(raw)) return null;
  const value = Number(raw);
  if (value < MIN_PDF_ZOOM_PERCENT || value > MAX_PDF_ZOOM_PERCENT) return null;
  return value;
}

export function parsePdfFitWidth(query: UrlQuery): boolean {
  return queryFlag(query, "pdfFit");
}

export function parsePdfNotes(query: UrlQuery): boolean | null {
  const raw = queryValue(query, "pdfNotes").trim();
  if (raw === "1") return true;
  if (raw === "0") return false;
  return null;
}

export function parsePdfAnnotationId(query: UrlQuery): string | null {
  const raw = queryValue(query, "pdfAnnotation").trim();
  return ID_PATTERN.test(raw) ? raw : null;
}

export function parsePdfAttachmentId(query: UrlQuery): string | null {
  const raw = queryValue(query, "pdfAttachment").trim();
  return ID_PATTERN.test(raw) ? raw : null;
}

function parsePdfAnchorFraction(query: UrlQuery, key: string): number | null {
  const raw = queryValue(query, key).trim();
  if (!/^(?:0(?:\.\d{1,6})?|1(?:\.0{1,6})?)$/.test(raw)) return null;
  const value = Number(raw);
  return Number.isFinite(value) && value >= 0 && value <= 1 ? value : null;
}

export function parsePdfAnchorX(query: UrlQuery): number | null {
  return parsePdfAnchorFraction(query, "pdfAnchorX");
}

export function parsePdfAnchorY(query: UrlQuery): number | null {
  return parsePdfAnchorFraction(query, "pdfAnchorY");
}

export function parseOnboardingStep(query: UrlQuery): number | null {
  const raw = queryValue(query, "onboarding").trim();
  if (!/^[1-5]$/.test(raw)) return null;
  return Number(raw);
}

export function parseOnboardingCollectionStarted(query: UrlQuery): boolean {
  return queryFlag(query, "collect");
}

const SETTINGS_SECTIONS = ["app", "appearance", "collector", "ai", "data", "recommend"] as const;
export type SettingsSection = (typeof SETTINGS_SECTIONS)[number];

interface SettingsRouteState {
  section: SettingsSection;
  journals: boolean;
  schedule: boolean;
  paths: boolean;
  provider: string | null;
  advanced: boolean;
  tech: boolean;
}

function parseSettingsSection(query: UrlQuery): SettingsSection {
  const raw = queryValue(query, "section").trim();
  if ((SETTINGS_SECTIONS as readonly string[]).includes(raw)) return raw as SettingsSection;
  if (queryFlag(query, "paths") || queryFlag(query, "tech")) return "data";
  if (queryValue(query, "provider").trim() || queryFlag(query, "advanced")) return "ai";
  if (queryFlag(query, "journals") || queryFlag(query, "schedule")) return "collector";
  return "app";
}

export function parseSettingsRouteState(query: UrlQuery): SettingsRouteState {
  const rawProvider = queryValue(query, "provider").trim();
  const provider = rawProvider === "new" || ID_PATTERN.test(rawProvider)
    ? rawProvider
    : null;
  return {
    section: parseSettingsSection(query),
    journals: queryFlag(query, "journals"),
    schedule: queryFlag(query, "schedule"),
    paths: queryFlag(query, "paths"),
    provider,
    advanced: queryFlag(query, "advanced"),
    tech: queryFlag(query, "tech"),
  };
}
