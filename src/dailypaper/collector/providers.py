"""Literature source providers.

Each provider turns a source-specific response into ``CollectedPaper`` values
using only verifiable metadata. Providers never fabricate method/contribution
text; records without a DOI, usable abstract or parseable date are dropped.

The two public sources implemented here (Europe PMC and PubMed E-utilities)
need no API key.  Both use the ISSN list from the public collector config so
queries use the journal set in the collector configuration.
"""

from __future__ import annotations

import concurrent.futures
import urllib.parse
import xml.etree.ElementTree as ET
from typing import Any, Callable

from dailypaper.collector.config import CollectorConfig
from dailypaper.collector.http import CollectorHTTPError, Fetcher
from dailypaper.collector.models import CollectedPaper, ProviderReport
from dailypaper.collector.progress import CollectionProgress
from dailypaper.collector.normalize import (
    auto_tags,
    clean_text,
    dedup_keys,
    make_paper_id,
    normalize_doi,
    parse_date,
    parse_pubmed_date,
    require_abstract,
)


def _element_text(element: ET.Element | None) -> str:
    """Join all descendant text, preserving embedded markup like <i>...</i>."""
    if element is None:
        return ""
    return clean_text("".join(element.itertext()))


class BaseProvider:
    """Shared record-building and de-dup logic for all providers."""

    name = "base"

    def __init__(self, config: CollectorConfig, fetcher: Fetcher) -> None:
        self.config = config
        self.fetcher = fetcher
        self.source_config = config.sources.get(self.name, {})

    @property
    def enabled(self) -> bool:
        return bool(self.source_config.get("enabled", False))

    def build_report(self) -> ProviderReport:
        return ProviderReport(source=self.name)

    @property
    def issn_query(self) -> str:
        """ISSN field expression for the configured tracked journals."""
        issns: list[str] = []
        for journal in self.config.all_journals:
            issns.extend(self.config.journal_issns.get(journal, []))
        return " OR ".join(f'"{issn}"' for issn in dict.fromkeys(issns))

    def make_paper(
        self,
        *,
        title: str,
        doi: str,
        journal: str,
        published: str,
        abstract: str,
        source_id: str = "",
        extra_tags: list[str] | None = None,
    ) -> CollectedPaper | None:
        """Validate and normalize a raw record; return None when unusable.

        A candidate requires a DOI, title, tracked journal, an abstract meeting
        the configured minimum and an ISO publication date.  These are the
        minimum fields required for a usable local candidate.
        """
        title = clean_text(title)
        doi = normalize_doi(doi)
        journal = clean_text(journal)
        published = parse_date(published)
        abstract = require_abstract(abstract, self.config.min_abstract_chars)
        group = self.config.tracked_journals.get(journal)
        if not (title and doi and journal and published and abstract and group):
            return None
        if not dedup_keys(doi, title):
            return None
        tags = auto_tags(f"{title} {abstract}", self.config.tag_rules)
        for tag in extra_tags or []:
            cleaned = clean_text(tag)
            if cleaned and cleaned not in tags:
                tags.append(cleaned)
        return CollectedPaper(
            id=make_paper_id(doi, title, self.name, source_id),
            title=title,
            doi=doi,
            journal=journal,
            journal_group=group,
            published=published,
            abstract=abstract,
            tags=tags[:8],
            collected_date="",
            source=self.name,
            source_id=source_id,
        )


class EuropePmcProvider(BaseProvider):
    """Europe PMC REST search (JSON, no key required)."""

    name = "europepmc"
    base_url = "https://www.ebi.ac.uk/europepmc/webservices/rest/search"
    # Long HTTP/1.1 request targets can be closed by edge proxies (502/503 or
    # dropped connections).  Partitioned queries keep every URL bounded.
    partition_size = 20
    max_single_query_url = 1100

    def _build_query(self, since: str, until: str, issn_expr: str) -> str:
        parts = [f"FIRST_PDATE:[{since} TO {until}]"]
        if self.config.keywords:
            terms = " OR ".join(f'"{term}"' for term in self.config.keywords)
            parts.append(f"TITLE_ABS:({terms})")
        if issn_expr:
            parts.append(f"({issn_expr})")
        return " AND ".join(parts)

    def _search_url(self, query: str, page: int, page_size: int) -> str:
        params = {
            "query": query,
            "format": "json",
            "pageSize": page_size,
            "page": page,
            "resultType": "core",
            "sort": "P_PDATE_D desc",
        }
        return f"{self.base_url}?{urllib.parse.urlencode(params)}"

    def _fetch_pages(
        self,
        query: str,
        *,
        limit: int,
        collected_date: str,
        seen_ids: set[str],
        on_page: Callable[[int, int, int], None] | None = None,
    ) -> tuple[list[CollectedPaper], int, int]:
        """Fetch paginated results for one query. Returns (papers, requests, raw_hits)."""
        page_size = min(limit, 100)
        page = 1
        candidates: list[CollectedPaper] = []
        requests = 0
        raw_hits = 0
        while len(candidates) < limit:
            payload = self.fetcher.json(self._search_url(query, page, page_size))
            requests += 1
            if not isinstance(payload, dict):
                raise CollectorHTTPError("Europe PMC 返回非对象 JSON")
            result_list = payload.get("resultList") or {}
            results = result_list.get("result") or []
            if not isinstance(results, list):
                raise CollectorHTTPError("Europe PMC resultList.result 格式异常")
            for item in results:
                if not isinstance(item, dict):
                    continue
                raw_hits += 1
                source_id = clean_text(item.get("id"))
                if source_id and source_id in seen_ids:
                    continue
                if source_id:
                    seen_ids.add(source_id)
                journal = clean_text(item.get("journalTitle")) or clean_text(
                    (item.get("journalInfo") or {}).get("journal", {}).get("title")
                )
                journal = _journal_from_issn_lookup(journal, item, self.config)
                abstract = clean_text(item.get("abstractText"))
                keyword_list = (item.get("keywordList") or {}).get("keyword") or []
                if isinstance(keyword_list, str):
                    keyword_list = [keyword_list]
                paper = self.make_paper(
                    title=clean_text(item.get("title")),
                    doi=clean_text(item.get("doi")),
                    journal=journal,
                    published=clean_text(item.get("firstPublicationDate")) or clean_text(item.get("pubYear")),
                    abstract=abstract,
                    source_id=source_id,
                    extra_tags=[str(tag) for tag in keyword_list],
                )
                if paper is not None:
                    paper.collected_date = collected_date
                    candidates.append(paper)
                    if len(candidates) >= limit:
                        break
            if on_page is not None:
                on_page(page, raw_hits, len(candidates))
            if len(results) < page_size:
                break
            page += 1
        return candidates, requests, raw_hits

    def _partitioned_issns(self) -> list[str]:
        issns: list[str] = []
        for journal in self.config.all_journals:
            for issn in self.config.journal_issns.get(journal, []):
                cleaned = clean_text(str(issn))
                if cleaned and cleaned not in issns:
                    issns.append(cleaned)
        return issns

    def _collect_partitioned(
        self,
        *,
        since: str,
        until: str,
        limit: int,
        collected_date: str,
        progress: CollectionProgress | None,
    ) -> tuple[list[CollectedPaper], int, int, str | None]:
        issns = self._partitioned_issns()
        chunks = [issns[i : i + self.partition_size] for i in range(0, len(issns), self.partition_size)]
        if not chunks:
            raise CollectorHTTPError("Europe PMC 分批检索没有可用期刊 ISSN")

        def run_chunk(chunk: list[str]) -> tuple[list[CollectedPaper], int, int]:
            expr = " OR ".join(f'"{issn}"' for issn in chunk)
            query = self._build_query(since, until, expr)
            return self._fetch_pages(
                query,
                limit=limit,
                collected_date=collected_date,
                seen_ids=set(),
            )

        results: dict[int, tuple[list[CollectedPaper], int, int]] = {}
        errors: list[tuple[int, Exception]] = []
        completed = 0
        with concurrent.futures.ThreadPoolExecutor(
            max_workers=min(4, len(chunks)),
            thread_name_prefix="collector-europepmc",
        ) as pool:
            futures = {pool.submit(run_chunk, chunk): index for index, chunk in enumerate(chunks)}
            for future in concurrent.futures.as_completed(futures):
                index = futures[future]
                try:
                    results[index] = future.result()
                except Exception as exc:  # noqa: BLE001 - merge partial results
                    errors.append((index, exc))
                completed += 1
                if progress is not None:
                    raw_total = sum(item[2] for item in results.values())
                    cand_total = sum(len(item[0]) for item in results.values())
                    percent = 10 + int(80 * completed / len(chunks))
                    progress.update_source(
                        self.name,
                        percent=min(95, percent),
                        raw_hits=raw_total,
                        candidates=cand_total,
                        message=f"分批检索 {completed}/{len(chunks)}（命中 {raw_total} 条，候选 {cand_total} 篇）",
                    )

        if not results:
            last_exc = errors[-1][1] if errors else None
            if isinstance(last_exc, CollectorHTTPError):
                raise last_exc
            raise CollectorHTTPError(f"Europe PMC 分批检索失败：{last_exc or '未知错误'}")

        candidates: list[CollectedPaper] = []
        requests = 0
        raw_hits = 0
        seen_paper_ids: set[str] = set()
        for index in sorted(results):
            chunk_candidates, chunk_requests, chunk_raw = results[index]
            requests += chunk_requests
            raw_hits += chunk_raw
            for paper in chunk_candidates:
                if paper.id in seen_paper_ids:
                    continue
                seen_paper_ids.add(paper.id)
                if len(candidates) < limit:
                    candidates.append(paper)
        partial_error = None
        if errors:
            first_error = errors[0][1]
            partial_error = f"{len(errors)}/{len(chunks)} 批查询失败：{first_error}"
        return candidates, requests, raw_hits, partial_error

    def collect(
        self,
        *,
        since: str,
        until: str,
        limit: int,
        collected_date: str,
        progress: CollectionProgress | None = None,
    ) -> ProviderReport:
        report = self.build_report()
        if progress is not None:
            progress.begin_source(self.name)
        query = self._build_query(since, until, self.issn_query)

        def on_page(page: int, raw_hits: int, candidate_count: int) -> None:
            if progress is None:
                return
            percent = 10 + int(80 * min(candidate_count, limit) / max(limit, 1))
            progress.update_source(
                self.name,
                percent=min(95, percent),
                raw_hits=raw_hits,
                candidates=candidate_count,
                message=f"已检索第 {page} 页，命中 {raw_hits} 条，有效候选 {candidate_count} 篇",
            )

        full_url = self._search_url(query, 1, min(limit, 100))
        if len(full_url) > self.max_single_query_url:
            # Long HTTP/1.1 request targets can be closed by edge proxies
            # (502/503 or a silent disconnect), so use bounded partitions.
            if progress is not None:
                progress.update_source(self.name, percent=10, message="并行分批检索期刊…")
            candidates, requests, raw_hits, partial_error = self._collect_partitioned(
                since=since,
                until=until,
                limit=limit,
                collected_date=collected_date,
                progress=progress,
            )
            report.candidates = candidates
            report.requests = requests
            report.raw_hits = raw_hits
            report.error = partial_error
        else:
            try:
                candidates, requests, raw_hits = self._fetch_pages(
                    query,
                    limit=limit,
                    collected_date=collected_date,
                    seen_ids=set(),
                    on_page=on_page,
                )
            except CollectorHTTPError:
                if progress is not None:
                    progress.update_source(self.name, percent=10, message="切换分批检索…")
                candidates, requests, raw_hits, partial_error = self._collect_partitioned(
                    since=since,
                    until=until,
                    limit=limit,
                    collected_date=collected_date,
                    progress=progress,
                )
                report.error = partial_error
            report.candidates = candidates
            report.requests = requests
            report.raw_hits = raw_hits

        if report.error is None and progress is not None:
            progress.update_source(
                self.name,
                percent=95,
                raw_hits=report.raw_hits,
                candidates=len(report.candidates),
                message=f"检索完成：命中 {report.raw_hits} 条，有效候选 {len(report.candidates)} 篇",
            )
        return report


class PubMedProvider(BaseProvider):
    """NCBI E-utilities search + EFetch (XML, no key required)."""

    name = "pubmed"
    esearch_url = "https://eutils.ncbi.nlm.nih.gov/entrez/eutils/esearch.fcgi"
    efetch_url = "https://eutils.ncbi.nlm.nih.gov/entrez/eutils/efetch.fcgi"
    batch_size = 150

    def _eutils_params(self, params: dict[str, Any]) -> dict[str, Any]:
        full = dict(params)
        full["tool"] = "DailyPaper"
        if self.config.contact_email:
            full["email"] = self.config.contact_email
        return full

    def _fetch_json(self, url: str, params: dict[str, Any]) -> Any:
        full = self._eutils_params(params)
        post = getattr(self.fetcher, "post_json", None)
        if callable(post):
            try:
                return post(url, full)
            except CollectorHTTPError as exc:
                if "HTTP " not in str(exc):
                    raise
        return self.fetcher.json(f"{url}?{urllib.parse.urlencode(full)}")

    def _fetch_text(self, url: str, params: dict[str, Any]) -> str:
        full = self._eutils_params(params)
        post = getattr(self.fetcher, "post_text", None)
        if callable(post):
            try:
                return post(url, full)
            except CollectorHTTPError as exc:
                if "HTTP " not in str(exc):
                    raise
        return self.fetcher.text(f"{url}?{urllib.parse.urlencode(full)}")

    def collect(
        self,
        *,
        since: str,
        until: str,
        limit: int,
        collected_date: str,
        progress: CollectionProgress | None = None,
    ) -> ProviderReport:
        report = self.build_report()
        if progress is not None:
            progress.begin_source(self.name)
        edat = f"({since.replace('-', '/')}[EDAT] : {until.replace('-', '/')}[EDAT])"
        term = f"({self.issn_query}) AND {edat}" if self.issn_query else edat
        if self.config.keywords:
            terms = " OR ".join(f'"{item}"[Title/Abstract]' for item in self.config.keywords)
            term += f" AND ({terms})"

        search_params = {
            "db": "pubmed", "term": term, "retmode": "json",
            "retmax": limit, "sort": "pub date",
        }
        payload = self._fetch_json(self.esearch_url, search_params)
        report.requests += 1
        idlist = ((payload.get("esearchresult") or {}).get("idlist") if isinstance(payload, dict) else None) or []
        pmids = [str(item) for item in idlist][:limit]
        report.raw_hits = len(pmids)
        if not pmids:
            if progress is not None:
                progress.update_source(self.name, percent=95, raw_hits=0, message="未检索到记录")
            return report

        batches = [pmids[start : start + self.batch_size] for start in range(0, len(pmids), self.batch_size)]
        total_batches = len(batches)
        if progress is not None:
            progress.update_source(
                self.name,
                percent=15,
                raw_hits=report.raw_hits,
                message=f"检索到 {len(pmids)} 条记录，抓取 {total_batches} 批详情…",
            )

        def fetch_batch(batch: list[str]) -> list[CollectedPaper]:
            fetch_params = {"db": "pubmed", "id": ",".join(batch), "retmode": "xml", "rettype": "abstract"}
            xml_payload = self._fetch_text(self.efetch_url, fetch_params)
            return self._parse_xml(xml_payload, collected_date)

        results: dict[int, list[CollectedPaper]] = {}
        if total_batches == 1:
            results[0] = fetch_batch(batches[0])
            report.requests += 1
            if progress is not None:
                progress.update_source(
                    self.name,
                    percent=90,
                    raw_hits=report.raw_hits,
                    candidates=len(results[0]),
                    message=f"已抓取 {len(results[0])} 篇有效候选",
                )
        else:
            with concurrent.futures.ThreadPoolExecutor(
                max_workers=min(4, total_batches),
                thread_name_prefix=f"collector-{self.name}",
            ) as pool:
                futures = {pool.submit(fetch_batch, batch): index for index, batch in enumerate(batches)}
                completed = 0
                for future in concurrent.futures.as_completed(futures):
                    index = futures[future]
                    results[index] = future.result()
                    report.requests += 1
                    completed += 1
                    if progress is not None:
                        progress.update_source(
                            self.name,
                            percent=20 + int(65 * completed / total_batches),
                            raw_hits=report.raw_hits,
                            candidates=sum(len(items) for items in results.values()),
                            message=f"已抓取 {completed}/{total_batches} 批详情",
                        )

        for index in sorted(results):
            for paper in results[index]:
                report.candidates.append(paper)
                if len(report.candidates) >= limit:
                    break
            if len(report.candidates) >= limit:
                break
        if progress is not None:
            progress.update_source(
                self.name,
                percent=95,
                raw_hits=report.raw_hits,
                candidates=len(report.candidates),
                message=f"抓取完成：命中 {report.raw_hits} 条，有效候选 {len(report.candidates)} 篇",
            )
        return report

    def _parse_xml(self, payload: str, collected_date: str) -> list[CollectedPaper]:
        try:
            root = ET.fromstring(payload)
        except ET.ParseError as exc:
            raise CollectorHTTPError(f"PubMed EFetch XML 解析失败：{exc}") from exc

        papers: list[CollectedPaper] = []
        for article in root.findall(".//PubmedArticle"):
            pmid = clean_text(article.findtext(".//MedlineCitation/PMID"))
            title = _element_text(article.find(".//Article/ArticleTitle"))
            journal = clean_text(article.findtext(".//Article/Journal/Title"))
            journal = _journal_from_issn_lookup(journal, article, self.config, xml=True)
            doi = ""
            for article_id in article.findall(".//PubmedData/ArticleIdList/ArticleId"):
                if (article_id.get("IdType") or "").lower() == "doi" and article_id.text:
                    doi = clean_text(article_id.text)
                    break
            if not doi:
                for location in article.findall(".//Article/ELocationID"):
                    if (location.get("EIdType") or "").lower() == "doi" and location.text:
                        doi = clean_text(location.text)
                        break
            abstract = " ".join(
                _element_text(node)
                for node in article.findall(".//Article/Abstract/AbstractText")
                if _element_text(node)
            )
            date_node = article.find(".//Article/ArticleDate")
            if date_node is None:
                date_node = article.find(".//Article/Journal/JournalIssue/PubDate")
            date_parts: dict[str, str] = {}
            if date_node is not None:
                for child in date_node:
                    date_parts[child.tag.lower()] = clean_text(child.text)
            published = parse_pubmed_date(date_parts)
            tags = [
                _element_text(node)
                for node in article.findall(".//MedlineCitation/KeywordList/Keyword")
                if _element_text(node)
            ]
            paper = self.make_paper(
                title=title,
                doi=doi,
                journal=journal,
                published=published,
                abstract=abstract,
                source_id=pmid,
                extra_tags=tags,
            )
            if paper is not None:
                paper.collected_date = collected_date
                papers.append(paper)
        return papers


def _journal_from_issn_lookup(
    journal: str,
    item: Any,
    config: CollectorConfig,
    *,
    xml: bool = False,
) -> str:
    """Resolve a tracked journal name from an ISSN when the raw name is missing.

    When the source returns a journal name not in the tracked set, keep it as-is
    so the provider can drop the record.  This helper only fills blanks.
    """
    if journal and journal in config.tracked_journals:
        return journal
    issns: list[str] = []
    if xml:
        for node in item.findall(".//Article/Journal/ISSN") if hasattr(item, "findall") else []:
            if node.text:
                issns.append(clean_text(node.text))
    else:
        info = item.get("journalInfo") if isinstance(item, dict) else None
        if isinstance(info, dict):
            for key in ("issn", "issnL", "issnPrint", "issnElectronic"):
                value = info.get(key)
                if value:
                    issns.append(str(value))
        if isinstance(item, dict) and item.get("issn"):
            issns.append(str(item["issn"]))
    for name, values in config.journal_issns.items():
        if any(issn and issn in values for issn in issns):
            return name
    return journal


PROVIDERS: dict[str, type[BaseProvider]] = {
    EuropePmcProvider.name: EuropePmcProvider,
    PubMedProvider.name: PubMedProvider,
}


def build_providers(config: CollectorConfig, fetcher: Fetcher) -> list[BaseProvider]:
    """Instantiate enabled providers in deterministic order."""
    providers: list[BaseProvider] = []
    for name in sorted(PROVIDERS):
        provider = PROVIDERS[name](config, fetcher)
        if provider.enabled:
            providers.append(provider)
    return providers
