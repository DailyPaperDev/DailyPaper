import type {
  LibraryCollectionResponse,
  LibraryDoiResponse,
  LibraryOkResponse,
  LibraryPageResponse,
  LibraryPdfImportDecision,
  LibraryPdfImportResponse,
  LibraryPaperMetadata,
  LibrarySendResponse,
  LibrarySort,
} from "../types/api";
import {
  addDesktopLibraryByDoi,
  createDesktopLibraryCollection,
  deleteDesktopLibraryAttachment,
  deleteDesktopLibraryCollection,
  deleteDesktopLibraryTag,
  getDesktopLibraryAttachmentMetadata,
  getDesktopLibraryPage,
  importDesktopLibraryPdf,
  readDesktopLibraryAttachment,
  renameDesktopLibraryCollection,
  sendDesktopLibraryPaper,
  setDesktopLibraryPaperCollections,
  setDesktopLibraryPaperTags,
} from "./desktop";

export interface LibraryPageQuery {
  query?: string;
  collectionId?: string | null;
  tagId?: string | null;
  sort?: LibrarySort;
  page: number;
  pageSize: number;
}

export function fetchLibraryPageApi(query: LibraryPageQuery): Promise<LibraryPageResponse> {
  return getDesktopLibraryPage(query);
}

export function createLibraryCollectionApi(name: string): Promise<LibraryCollectionResponse> {
  return createDesktopLibraryCollection(name);
}

export function renameLibraryCollectionApi(
  collectionId: string,
  name: string,
): Promise<LibraryCollectionResponse> {
  return renameDesktopLibraryCollection(collectionId, name);
}

export function deleteLibraryCollectionApi(collectionId: string): Promise<LibraryOkResponse> {
  return deleteDesktopLibraryCollection(collectionId);
}

export function setLibraryPaperCollectionsApi(
  paperId: string,
  collectionIds: string[],
): Promise<unknown> {
  return setDesktopLibraryPaperCollections(paperId, collectionIds);
}

export function setLibraryPaperTagsApi(paperId: string, tags: string[]): Promise<unknown> {
  return setDesktopLibraryPaperTags(paperId, tags);
}

export function deleteLibraryTagApi(tagId: string): Promise<LibraryOkResponse> {
  return deleteDesktopLibraryTag(tagId);
}

export interface LibraryImportPdfOptions {
  decision?: LibraryPdfImportDecision | null;
  metadata?: LibraryPaperMetadata | null;
  metadataMatched?: boolean | null;
}

export function importLibraryPdfApi(
  filePath: string,
  paperId: string | null = null,
  collectionId: string | null = null,
  options?: LibraryImportPdfOptions,
): Promise<LibraryPdfImportResponse> {
  return importDesktopLibraryPdf(filePath, paperId, collectionId, options);
}

export function sendLibraryPaperApi(
  paperId: string,
  collectionId: string | null = null,
): Promise<LibrarySendResponse> {
  return sendDesktopLibraryPaper(paperId, collectionId);
}

export function addLibraryByDoiApi(
  doi: string,
  autoDownloadPdf = true,
): Promise<LibraryDoiResponse> {
  return addDesktopLibraryByDoi(doi, autoDownloadPdf);
}

export function deleteLibraryAttachmentApi(attachmentId: string): Promise<LibraryOkResponse> {
  return deleteDesktopLibraryAttachment(attachmentId);
}

export function readLibraryAttachmentBytes(attachmentId: string): Promise<ArrayBuffer> {
  return readDesktopLibraryAttachment(attachmentId);
}

export function getLibraryAttachmentMetadata(attachmentId: string) {
  return getDesktopLibraryAttachmentMetadata(attachmentId);
}
