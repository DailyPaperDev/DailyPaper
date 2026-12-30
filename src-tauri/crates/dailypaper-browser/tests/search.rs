use dailypaper_browser::{
    BrowserError, SearchSource, build_search_url, extract_search_page, search_policy,
    search_source_for_url, validate_search_url,
};
use url::Url;

fn pubmed_html() -> &'static str {
    r#"<!doctype html><html><body>
      <div class="search-results-chunk" data-results-amount="5,848">
        <article class="full-docsum" data-rel-pos="1">
          <a class="docsum-title" href="/38786024/" data-article-id="38786024">
            <b>CRISPR</b>-Based Gene Therapies: From Preclinical to Clinical Treatments.
          </a>
          <span class="docsum-authors full-authors">Laurent M, Geoffroy M, Pavani G.</span>
          <span class="docsum-authors short-authors">Laurent M, et al.</span>
          <span class="docsum-journal-citation full-journal-citation">Cells. 2024 May 8;13(10):800. doi: 10.3390/cells13100800.</span>
          <span class="citation-part">PMID: <span class="docsum-pmid">38786024</span></span>
          <div class="docsum-snippet"><div class="full-view-snippet">A concise <b>CRISPR</b> delivery snippet.</div></div>
        </article>
        <article class="full-docsum" data-rel-pos="2">
          <a class="docsum-title" href="/24336571/" data-article-id="24336571">Genome-scale CRISPR-Cas9 knockout screening.</a>
          <span class="docsum-authors full-authors">Shalem O, Sanjana NE, Zhang F.</span>
          <span class="docsum-journal-citation full-journal-citation">Science. 2014 Jan 3;343(6166):84-87. doi: 10.1126/science.1247005.</span>
          <span class="citation-part">PMID: <span class="docsum-pmid">24336571</span></span>
        </article>
      </div>
    </body></html>"#
}

fn crossref_html() -> &'static str {
    r#"<!doctype html><html><body>
      <div class="list-info">
        <h6 class="number">Page 1 of 485952 results</h6>
      </div>
      <table>
        <tr><td class="item-data">
          <p class="lead">CRISPR/Cas9 Delivery Using Extracellular Vesicles</p>
          <p class="extra"><span><b>BOOK CHAPTER</b> published <b>2027</b></span><span> in <b>Methods in Molecular Biology</b></span></p>
          <p class="expand">Authors: Peter Pečan | Mateja Manček-Keber</p>
          <div class="item-links-outer"><div class="item-links">
            <a href="https://doi.org/10.1007/978-1-0716-5547-4_11" target="_blank">https://doi.org/10.1007/978-1-0716-5547-4_11</a>
          </div></div>
        </td></tr>
        <tr><td class="item-data">
          <p class="lead">Phenylboronic Acid-Functionalized Polyplexes for Oral CRISPR Delivery</p>
          <p class="extra"><span><b>JOURNAL ARTICLE</b> published <b>2022</b></span><span> in <b>Nano Letters</b></span></p>
          <p class="expand">Authors: Ada Lovelace | Grace Hopper</p>
          <div class="item-links-outer"><div class="item-links">
            <a href="https://doi.org/10.1021/acs.nanolett.2c02306">https://doi.org/10.1021/acs.nanolett.2c02306</a>
          </div></div>
        </td></tr>
      </table>
    </body></html>"#
}

fn nature_html() -> &'static str {
    r#"<!doctype html><html><body>
      <div class="c-list-header">
        <span data-test="results-data" class="u-display-flex">
          <span class="u-hide u-show-at-sm">Showing  1–50 of&nbsp;</span>
          <span>8,435 results</span>
        </span>
      </div>
      <section id="search-article-list">
        <ul class="app-article-list-row">
          <li class="app-article-list-row__item">
            <article class="u-full-height c-card c-card--flush" itemscope itemtype="http://schema.org/ScholarlyArticle">
              <div class="c-card__body">
                <h3 class="c-card__title" itemprop="name headline">
                  <a href="/articles/s41467-026-80421-y" class="c-card__link u-link-inherit">Sequential degradation and controlled release of dual genes</a>
                </h3>
                <div data-test="article-description" class="c-card__summary">
                  <p>Precise delivery and controlled release of RNA drugs.</p>
                </div>
                <ul data-test="author-list" class="app-author-list">
                  <li itemprop="creator"><span itemprop="name">Junru Li</span></li>
                  <li itemprop="creator"><span itemprop="name">Ningning Wang</span></li>
                </ul>
              </div>
              <div class="c-card__section c-meta">
                <time class="c-meta__item" datetime="2026-12-13" itemprop="datePublished">13 Dec 2026</time>
                <div class="c-meta__item" data-test="journal-title-and-link">Nature Communications</div>
              </div>
            </article>
          </li>
        </ul>
      </section>
    </body></html>"#
}

#[test]
fn pubmed_search_results_are_extracted_without_geometry() {
    let extraction = extract_search_page(
        SearchSource::PubMed,
        "https://pubmed.ncbi.nlm.nih.gov/?term=CRISPR+delivery&size=10",
        pubmed_html(),
        10,
    )
    .expect("extract pubmed");
    assert!(extraction.recognized);
    assert_eq!(extraction.total_items, Some(5_848));
    assert_eq!(extraction.results.len(), 2);
    let first = &extraction.results[0];
    assert_eq!(
        first.title,
        "CRISPR-Based Gene Therapies: From Preclinical to Clinical Treatments."
    );
    assert_eq!(first.authors, vec!["Laurent M", "Geoffroy M", "Pavani G"]);
    assert_eq!(first.journal.as_deref(), Some("Cells"));
    assert_eq!(first.year.as_deref(), Some("2024"));
    assert_eq!(first.doi.as_deref(), Some("10.3390/cells13100800"));
    assert_eq!(first.pmid.as_deref(), Some("38786024"));
    assert_eq!(
        first.url.as_deref(),
        Some("https://pubmed.ncbi.nlm.nih.gov/38786024/")
    );
    assert_eq!(
        first.snippet.as_deref(),
        Some("A concise CRISPR delivery snippet.")
    );
}

#[test]
fn crossref_search_results_are_extracted_and_limited() {
    let extraction = extract_search_page(
        SearchSource::CrossRef,
        "https://search.crossref.org/search/works?q=CRISPR+delivery&from_ui=yes",
        crossref_html(),
        1,
    )
    .expect("extract crossref");
    assert!(extraction.recognized);
    assert_eq!(extraction.total_items, Some(485_952));
    assert_eq!(extraction.results.len(), 1);
    let first = &extraction.results[0];
    assert_eq!(
        first.title,
        "CRISPR/Cas9 Delivery Using Extracellular Vesicles"
    );
    assert_eq!(first.authors, vec!["Peter Pečan", "Mateja Manček-Keber"]);
    assert_eq!(
        first.journal.as_deref(),
        Some("Methods in Molecular Biology")
    );
    assert_eq!(first.year.as_deref(), Some("2027"));
    assert_eq!(first.doi.as_deref(), Some("10.1007/978-1-0716-5547-4_11"));
    assert_eq!(
        first.url.as_deref(),
        Some("https://doi.org/10.1007/978-1-0716-5547-4_11")
    );
}

#[test]
fn empty_search_pages_are_still_recognized() {
    let pubmed = extract_search_page(
        SearchSource::PubMed,
        "https://pubmed.ncbi.nlm.nih.gov/?term=unlikely",
        r#"<div class="results-amount"><span class="value">0</span> results</div><p>No results were found.</p>"#,
        10,
    )
    .expect("empty pubmed");
    assert!(pubmed.recognized);
    assert!(pubmed.results.is_empty());
    assert_eq!(pubmed.total_items, Some(0));

    let crossref = extract_search_page(
        SearchSource::CrossRef,
        "https://search.crossref.org/search/works?q=unlikely",
        r#"<div class="list-info"><h6 class="number">Page 1 of 0 results</h6></div><table></table>"#,
        10,
    )
    .expect("empty crossref");
    assert!(crossref.recognized);
    assert!(crossref.results.is_empty());
    assert_eq!(crossref.total_items, Some(0));
}

#[test]
fn search_urls_are_encoded_and_hosts_are_enforced() {
    let pubmed = build_search_url(SearchSource::PubMed, "CRISPR delivery & repair", 8).unwrap();
    assert_eq!(pubmed.host_str(), Some("pubmed.ncbi.nlm.nih.gov"));
    assert_eq!(
        pubmed
            .query_pairs()
            .find(|(key, _)| key == "term")
            .unwrap()
            .1,
        "CRISPR delivery & repair"
    );
    assert_eq!(
        pubmed
            .query_pairs()
            .find(|(key, _)| key == "size")
            .unwrap()
            .1,
        "10"
    );

    let crossref = build_search_url(SearchSource::CrossRef, "CRISPR delivery", 20).unwrap();
    assert_eq!(crossref.host_str(), Some("search.crossref.org"));
    assert_eq!(crossref.path(), "/search/works");
    assert_eq!(
        crossref
            .query_pairs()
            .find(|(key, _)| key == "q")
            .unwrap()
            .1,
        "CRISPR delivery"
    );

    assert!(matches!(
        validate_search_url(
            SearchSource::PubMed,
            &Url::parse("https://pubmed.ncbi.nlm.nih.gov.evil.example/").unwrap()
        ),
        Err(BrowserError::HostNotAllowed { .. })
    ));
    assert!(matches!(
        validate_search_url(
            SearchSource::CrossRef,
            &Url::parse("https://pubmed.ncbi.nlm.nih.gov/").unwrap()
        ),
        Err(BrowserError::HostNotAllowed { .. })
    ));
    assert!(matches!(
        SearchSource::parse("openalex"),
        Err(BrowserError::InvalidConfig(_))
    ));
    assert_eq!(
        search_policy(SearchSource::PubMed).allowed_hosts,
        &["pubmed.ncbi.nlm.nih.gov"]
    );
}

#[test]
fn nature_search_results_are_extracted_from_official_site() {
    let extraction = extract_search_page(
        SearchSource::Nature,
        "https://www.nature.com/search?q=CRISPR&order=relevance",
        nature_html(),
        10,
    )
    .expect("extract nature");
    assert!(extraction.recognized);
    assert_eq!(extraction.total_items, Some(8_435));
    assert_eq!(extraction.results.len(), 1);
    let first = &extraction.results[0];
    assert_eq!(
        first.title,
        "Sequential degradation and controlled release of dual genes"
    );
    assert_eq!(first.authors, vec!["Junru Li", "Ningning Wang"]);
    assert_eq!(first.journal.as_deref(), Some("Nature Communications"));
    assert_eq!(first.year.as_deref(), Some("2026"));
    assert_eq!(first.doi.as_deref(), Some("10.1038/s41467-026-80421-y"));
    assert_eq!(
        first.url.as_deref(),
        Some("https://www.nature.com/articles/s41467-026-80421-y")
    );
    assert_eq!(
        first.snippet.as_deref(),
        Some("Precise delivery and controlled release of RNA drugs.")
    );
}

#[test]
fn nature_urls_and_direct_source_lookup_use_official_hosts() {
    let nature = build_search_url(SearchSource::Nature, "CRISPR delivery", 20).unwrap();
    assert_eq!(nature.host_str(), Some("www.nature.com"));
    assert_eq!(nature.path(), "/search");
    assert_eq!(
        nature.query_pairs().find(|(key, _)| key == "q").unwrap().1,
        "CRISPR delivery"
    );
    assert_eq!(
        nature
            .query_pairs()
            .find(|(key, _)| key == "order")
            .unwrap()
            .1,
        "relevance"
    );
    assert_eq!(search_source_for_url(&nature), Some(SearchSource::Nature));
    assert_eq!(
        search_source_for_url(
            &Url::parse("https://www.nature.com/articles/s41586-024-00000-0").unwrap()
        ),
        None
    );
    assert_eq!(
        search_source_for_url(&Url::parse("https://pubmed.ncbi.nlm.nih.gov/123/").unwrap()),
        Some(SearchSource::PubMed)
    );
    assert_eq!(
        search_source_for_url(&Url::parse("https://search.crossref.org/").unwrap()),
        Some(SearchSource::CrossRef)
    );
    assert_eq!(
        search_source_for_url(&Url::parse("https://example.org/").unwrap()),
        None
    );
    assert!(matches!(
        validate_search_url(
            SearchSource::Nature,
            &Url::parse("https://nature.com.evil.example/").unwrap()
        ),
        Err(BrowserError::HostNotAllowed { .. })
    ));
}
