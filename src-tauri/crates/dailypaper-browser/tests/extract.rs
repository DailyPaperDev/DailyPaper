use dailypaper_browser::{
    ArticleLink, ArticleMetadata, BrowserAccessConfig, BrowserError, JournalMetadata,
    PageExtraction, PageMode, PublisherId, extract_page, extract_page_with_access,
};

fn article_html() -> &'static str {
    r#"<!doctype html>
<html lang="en">
<head>
  <base href="https://link.springer.com/">
  <title>Fallback title</title>
  <link rel="canonical" href="https://link.springer.com/article/10.1007/s12345-026-0001-2">
  <meta name="citation_title" content="Meta Title &amp; More">
  <meta name="citation_author" content="Doe, Jane">
  <meta name="citation_author" content="Roe, Richard">
  <meta name="citation_author" content="Doe, Jane">
  <meta name="citation_doi" content="https://doi.org/10.1007/s12345-026-0001-2">
  <meta name="citation_journal_title" content="Journal of Tests">
  <meta name="citation_issn" content="1234-5678">
  <meta name="citation_online_date" content="2026-12-20">
  <meta name="citation_volume" content="12">
  <meta name="citation_issue" content="3">
  <meta name="citation_firstpage" content="100">
  <meta name="citation_lastpage" content="120">
  <meta name="citation_pdf_url" content="content/pdf/10.1007/s12345-026-0001-2.pdf">
  <script type="application/ld+json">
    {
      "@context": "https://schema.org",
      "@type": "ScholarlyArticle",
      "headline": "JSON-LD Headline",
      "abstract": "JSON-LD abstract",
      "author": [{"givenName": "Jane", "familyName": "Doe"}],
      "publisher": {"name": "Springer Nature"},
      "isPartOf": {"name": "Journal of Tests", "issn": "1234-5678"}
    }
  </script>
</head>
<body><article>Paper body</article></body>
</html>"#
}

#[test]
fn generic_meta_and_json_ld_are_merged() {
    let url = "https://link.springer.com/article/10.1007/s12345-026-0001-2";
    let page = extract_page(
        PublisherId::SpringerNature,
        PageMode::Article,
        url,
        article_html(),
    )
    .unwrap();
    let article = page.article.unwrap();
    assert_eq!(article.title.as_deref(), Some("Meta Title & More"));
    assert_eq!(article.authors, vec!["Doe, Jane", "Roe, Richard"]);
    assert_eq!(article.abstract_text.as_deref(), Some("JSON-LD abstract"));
    assert_eq!(article.doi.as_deref(), Some("10.1007/s12345-026-0001-2"));
    assert_eq!(article.journal.as_deref(), Some("Journal of Tests"));
    assert_eq!(article.issn.as_deref(), Some("1234-5678"));
    assert_eq!(article.publisher.as_deref(), Some("Springer Nature"));
    assert_eq!(article.pages.as_deref(), Some("100-120"));
    assert_eq!(article.volume.as_deref(), Some("12"));
    assert_eq!(article.issue.as_deref(), Some("3"));
    assert_eq!(article.language.as_deref(), Some("en"));
    assert_eq!(article.url.as_deref(), Some(url));
    assert_eq!(
        article.pdf_url.as_deref(),
        Some("https://link.springer.com/content/pdf/10.1007/s12345-026-0001-2.pdf")
    );
}

#[test]
fn json_ld_only_article_is_extracted_for_wiley() {
    let html = r#"<html><head>
      <script type="application/ld+json">
        {
          "@context": "https://schema.org",
          "@type": "ScholarlyArticle",
          "headline": "Wiley paper",
          "doi": "10.1002/abc.123",
          "datePublished": "2026-01-02",
          "author": [{"name": "Ada Lovelace"}],
          "isPartOf": {"@type": "Periodical", "name": "Wiley Journal", "issn": "9999-0001"},
          "publisher": "John Wiley & Sons",
          "encoding": {"contentUrl": "https://onlinelibrary.wiley.com/doi/pdf/10.1002/abc.123", "encodingFormat": "application/pdf"}
        }
      </script>
    </head><body></body></html>"#;
    let page = extract_page(
        PublisherId::Wiley,
        PageMode::Article,
        "https://onlinelibrary.wiley.com/doi/10.1002/abc.123",
        html,
    )
    .unwrap();
    let article = page.article.unwrap();
    assert_eq!(article.title.as_deref(), Some("Wiley paper"));
    assert_eq!(article.doi.as_deref(), Some("10.1002/abc.123"));
    assert_eq!(article.authors, vec!["Ada Lovelace"]);
    assert_eq!(article.journal.as_deref(), Some("Wiley Journal"));
    assert_eq!(article.issn.as_deref(), Some("9999-0001"));
    assert_eq!(article.publisher.as_deref(), Some("John Wiley & Sons"));
    assert_eq!(
        article.pdf_url.as_deref(),
        Some("https://onlinelibrary.wiley.com/doi/pdf/10.1002/abc.123")
    );
}

#[test]
fn journal_metadata_comes_from_json_ld_or_meta() {
    let html = r#"<html><head>
      <link rel="canonical" href="https://www.nature.com/nature/">
      <script type="application/ld+json">
        {"@context":"https://schema.org","@type":"Periodical","name":"Nature","issn":"0028-0836","publisher":{"name":"Nature Portfolio"},"url":"https://www.nature.com/nature/"}
      </script>
    </head></html>"#;
    let page = extract_page(
        PublisherId::SpringerNature,
        PageMode::Journal,
        "https://www.nature.com/nature/",
        html,
    )
    .unwrap();
    let journal = page.journal.unwrap();
    assert_eq!(journal.name.as_deref(), Some("Nature"));
    assert_eq!(journal.issn.as_deref(), Some("0028-0836"));
    assert_eq!(journal.publisher.as_deref(), Some("Nature Portfolio"));
}

#[test]
fn frontiers_nuxt_list_extracts_articles_and_links() {
    let html = r#"<html><head><title>Frontiers list</title></head><body>
    <a href="/journals/plant-science/articles/10.3389/fpls.2026.1234567/full?utm_source=test#top">Functional characterization</a>
    <a href="/journals/plant-science/articles/10.3389/fpls.2026.1234567/pdf">PDF</a>
    <a href="https://evil.example/journals/plant-science/articles/10.3389/fpls.2026.9999999/full">External</a>
    <script>
    window.__NUXT__=(function(a,b,c){return {layout:"default",data:[{totalArticles:37307,articles:[{articleId:a,doi:"10.3389/fpls.2026.1234567",title:"Functional characterization &amp; rice",publishedDate:"29 Dec 2026",abstract:"<p>Abstract</p>",publicUrl:"https://www.frontiersin.org/articles/10.3389/fpls.2026.1234567/full",totalCount:37307,authors:[{fullName:"Ada Lovelace"}],journal:{title:"Frontiers in Plant Science",slug:"plant-science",electronicISSN:b},articleType:{name:"Original Research"},articleVolume:c}]}]}}(2051665,"1664-462X","Volume 17"));</script>
    </body></html>"#;
    let page = extract_page(
        PublisherId::Frontiers,
        PageMode::List,
        "https://www.frontiersin.org/journals/plant-science/articles",
        html,
    )
    .unwrap();
    assert_eq!(page.articles.len(), 1);
    let article = &page.articles[0];
    assert_eq!(
        article.title.as_deref(),
        Some("Functional characterization & rice")
    );
    assert_eq!(article.doi.as_deref(), Some("10.3389/fpls.2026.1234567"));
    assert_eq!(article.authors, vec!["Ada Lovelace"]);
    assert_eq!(
        article.journal.as_deref(),
        Some("Frontiers in Plant Science")
    );
    assert_eq!(article.issn.as_deref(), Some("1664-462X"));
    assert_eq!(article.source_id.as_deref(), Some("2051665"));
    assert_eq!(article.volume.as_deref(), Some("Volume 17"));
    assert_eq!(article.article_type.as_deref(), Some("Original Research"));
    assert_eq!(article.published_at.as_deref(), Some("2026-12-29"));
    assert_eq!(page.total_items, Some(37307));
    let journal = page.journal.unwrap();
    assert_eq!(journal.name.as_deref(), Some("Frontiers in Plant Science"));
    assert_eq!(journal.issn.as_deref(), Some("1664-462X"));
    assert_eq!(
        journal.url.as_deref(),
        Some("https://www.frontiersin.org/journals/plant-science")
    );
    assert_eq!(page.links.len(), 1);
    assert_eq!(
        page.links[0].url,
        "https://www.frontiersin.org/journals/plant-science/articles/10.3389/fpls.2026.1234567/full"
    );
    assert_eq!(
        page.links[0].doi.as_deref(),
        Some("10.3389/fpls.2026.1234567")
    );
}

#[test]
fn frontiers_nested_articles_are_extracted_beyond_legacy_scan_window() {
    let padding = "x".repeat(4097);
    let html = [
        r#"<html><head><title>Frontiers list</title></head><body>
        <a href="/journals/plant-science/articles/10.3389/fpls.2026.2051665/full">Beyond Nutrient Uptake</a>
        <script>
        window.__NUXT__=(function(a,b){return {layout:"default",data:[{padding:""#,
        &padding,
        r#"",articles:[{articleId:2051665,doi:"10.3389\u002Ffpls.2026.2051665",title:"Beyond Nutrient Uptake",publishedDate:"29 Dec 2026",publicUrl:"https:\u002F\u002Fwww.frontiersin.org\u002Farticles\u002F10.3389\u002Ffpls.2026.2051665",authors:[{fullName:"Ada Lovelace"}],journal:{title:a},articleType:{name:"Review"},articleVolume:b}]}]}}( "Frontiers in Plant Science", "Volume 17 - 2026"));</script>
        </body></html>"#,
    ]
    .concat();
    let page = extract_page(
        PublisherId::Frontiers,
        PageMode::List,
        "https://www.frontiersin.org/journals/plant-science/articles",
        &html,
    )
    .unwrap();
    assert_eq!(page.articles.len(), 1);
    let article = &page.articles[0];
    assert_eq!(article.doi.as_deref(), Some("10.3389/fpls.2026.2051665"));
    assert_eq!(
        article.journal.as_deref(),
        Some("Frontiers in Plant Science")
    );
    assert_eq!(article.volume.as_deref(), Some("Volume 17 - 2026"));
    assert_eq!(
        article.url.as_deref(),
        Some("https://www.frontiersin.org/articles/10.3389/fpls.2026.2051665")
    );
    assert_eq!(page.links.len(), 1);
}

#[test]
fn frontiers_home_components_items_extract_articles_and_skip_research_topics() {
    let html = r#"<html><head><title>Frontiers in Plant Science</title></head><body>
      <a href="/journals/plant-science/articles/10.3389/fpls.2026.2051665/full">Beyond Nutrient Uptake</a>
      <script>
      window.__NUXT__=(function(a,b){return {layout:"default",data:[{homeComponents:[
        {tag:"research-topic",$props:{items:[
          {title:"Research topic",publicUrl:"https://www.frontiersin.org/research-topics/1/topic"}
        ]}},
        {tag:"latest-articles",$props:{items:[
          {articleId:2051665,doi:"10.3389/fpls.2026.2051665",title:"Beyond Nutrient Uptake",publishedDate:"29 Dec 2026",abstract:"<p>Abstract</p>",publicUrl:"https://www.frontiersin.org/articles/10.3389/fpls.2026.2051665",authors:[{fullName:"Ada Lovelace"},{firstName:"Grace",lastName:"Hopper"}],journal:{title:a,electronicISSN:"1664-462X"},articleType:{name:"Review"},articleVolume:b}
        ]}}
      ]}]}}( "Frontiers in Plant Science", "Volume 17 - 2026"));</script>
      </body></html>"#;
    let page = extract_page(
        PublisherId::Frontiers,
        PageMode::List,
        "https://www.frontiersin.org/journals/plant-science",
        html,
    )
    .unwrap();
    assert_eq!(page.articles.len(), 1);
    let article = &page.articles[0];
    assert_eq!(article.title.as_deref(), Some("Beyond Nutrient Uptake"));
    assert_eq!(article.doi.as_deref(), Some("10.3389/fpls.2026.2051665"));
    assert_eq!(article.authors, vec!["Ada Lovelace", "Grace Hopper"]);
    assert_eq!(article.abstract_text.as_deref(), Some("Abstract"));
    assert_eq!(article.issn.as_deref(), Some("1664-462X"));
    assert_eq!(
        article.journal.as_deref(),
        Some("Frontiers in Plant Science")
    );
    assert_eq!(article.article_type.as_deref(), Some("Review"));
    assert_eq!(article.volume.as_deref(), Some("Volume 17 - 2026"));
    assert_eq!(article.published_at.as_deref(), Some("2026-12-29"));
    assert_eq!(page.links.len(), 1);
}

#[test]
fn frontiers_current_journal_total_and_accepted_date_are_extracted() {
    let html = r#"<html><head><title>Frontiers list</title></head><body>
      <script>
      window.__NUXT__=(function(journal,title,slug,issn,total,articleId){journal.name=title;journal.slug=slug;journal.electronicISSN=issn;return {layout:"default",data:[{articles:[{articleId:articleId,doi:"10.3389/fpls.2026.2076345",title:"Accepted paper",publishedDate:"",acceptedDate:"28 Dec 2026",recentDate:"28 Dec 2026",abstract:"<p>Accepted abstract</p>",publicUrl:"https://www.frontiersin.org/articles/10.3389/fpls.2026.2076345",totalCount:total,isPartOfResearchTopic:true,authors:[{fullName:"Ada Lovelace"}],journal:{title:title,slug:slug},articleType:{name:"Original Research"},articleVolume:"Volume 17 - 2026"}],totalArticles:total,currentJournal:journal}]}}( {}, "Frontiers in Plant Science", "plant-science", "1664-462X", 37307, 2076345 ));</script>
    </body></html>"#;
    let page = extract_page(
        PublisherId::Frontiers,
        PageMode::List,
        "https://www.frontiersin.org/journals/plant-science/articles",
        html,
    )
    .unwrap();
    assert_eq!(page.articles.len(), 1);
    assert_eq!(page.total_items, Some(37307));
    let journal = page.journal.unwrap();
    assert_eq!(journal.name.as_deref(), Some("Frontiers in Plant Science"));
    assert_eq!(journal.issn.as_deref(), Some("1664-462X"));
    assert_eq!(
        journal.url.as_deref(),
        Some("https://www.frontiersin.org/journals/plant-science")
    );
    let article = &page.articles[0];
    assert_eq!(article.source_id.as_deref(), Some("2076345"));
    assert_eq!(article.published_at.as_deref(), Some("2026-12-28"));
    assert_eq!(article.abstract_text.as_deref(), Some("Accepted abstract"));
    assert_eq!(
        article.journal.as_deref(),
        Some("Frontiers in Plant Science")
    );
    assert_eq!(article.issn.as_deref(), Some("1664-462X"));
}

#[test]
fn frontiers_see_all_link_continues_home_page() {
    let page = extract_page(
        PublisherId::Frontiers,
        PageMode::List,
        "https://www.frontiersin.org/journals/plant-science",
        r#"<html><body><a href="plant-science/articles">See all (37,307)</a></body></html>"#,
    )
    .unwrap();
    assert_eq!(
        page.next_page_url.as_deref(),
        Some("https://www.frontiersin.org/journals/plant-science/articles")
    );
}

#[test]
fn frontiers_standard_next_link_is_extracted_and_validated() {
    let page = extract_page(
        PublisherId::Frontiers,
        PageMode::List,
        "https://www.frontiersin.org/journals/plant-science/articles",
        r#"<html><head><link rel="next" href="/journals/plant-science/articles?page=2#top"></head></html>"#,
    )
    .unwrap();
    assert_eq!(
        page.next_page_url.as_deref(),
        Some("https://www.frontiersin.org/journals/plant-science/articles?page=2")
    );

    let off_domain = extract_page(
        PublisherId::Frontiers,
        PageMode::List,
        "https://www.frontiersin.org/journals/plant-science/articles",
        r#"<html><head><link rel="next" href="https://evil.example/articles?page=2"></head></html>"#,
    )
    .unwrap();
    assert_eq!(off_domain.next_page_url, None);
}

fn mdpi_fixture() -> String {
    let data = serde_json::json!([
        {"data": 1},
        ["ShallowReactive", 2],
        {"journal-base-genes": 3, "journal-genes-most_recent_articles": 8},
        {"journal": 4},
        {"name": 5, "issn": 14},
        {"full": 6, "system": 7},
        "Genes",
        "genes",
        ["Ref", 9],
        {"articles": 11},
        [],
        [12, 12],
        {
            "title": 13,
            "reference": 15,
            "journal": 4,
            "authors": 17,
            "fullAbstract": 22,
            "pubdate": 23,
            "volume": 24,
            "issue": 25,
            "identifier": 26,
            "contentType": 27
        },
        "A &amp; B",
        "2073-4425",
        {"doi": 16},
        "10.3390/genes18010048",
        [18, 20],
        {"name": 19},
        "Ada Lovelace",
        {"name": 21},
        "Grace Hopper",
        "<b>Background</b> text",
        "2026-12-29T00:00:00Z",
        "18",
        "1",
        "48",
        "Research"
    ]);
    format!(
        "<html><head><title>Genes</title></head><body><script id=\"__NUXT_DATA__\" type=\"application/json\">{data}</script></body></html>"
    )
}

fn nuxt_data_html(state: serde_json::Value) -> String {
    let mut flat = vec![serde_json::Value::Null];
    let state_ref = encode_nuxt_value(&mut flat, state);
    let wrapper_ref = flat.len() as u64;
    flat.push(serde_json::json!(["ShallowReactive", state_ref]));
    flat[0] = serde_json::json!({"data": wrapper_ref});
    let data = serde_json::to_string(&flat).unwrap();
    format!("<script id=\"__NUXT_DATA__\" type=\"application/json\">{data}</script>")
}

fn encode_nuxt_value(flat: &mut Vec<serde_json::Value>, value: serde_json::Value) -> u64 {
    match value {
        serde_json::Value::Object(map) => {
            let mut encoded = serde_json::Map::new();
            for (key, value) in map {
                let reference = encode_nuxt_value(flat, value);
                encoded.insert(key, serde_json::json!(reference));
            }
            let index = flat.len() as u64;
            flat.push(serde_json::Value::Object(encoded));
            index
        }
        serde_json::Value::Array(items) => {
            let references = items
                .into_iter()
                .map(|value| serde_json::json!(encode_nuxt_value(flat, value)))
                .collect();
            let index = flat.len() as u64;
            flat.push(serde_json::Value::Array(references));
            index
        }
        scalar => {
            let index = flat.len() as u64;
            flat.push(scalar);
            index
        }
    }
}

fn mdpi_article_json(doi: &str, identifier: &str, title: &str) -> serde_json::Value {
    serde_json::json!({
        "title": title,
        "reference": {"doi": doi},
        "journal": {
            "name": {"full": "Genes", "system": "genes", "short": "Genes"},
            "issn": "2073-4425"
        },
        "authors": ["Ada Lovelace", {"name": "Grace Hopper"}],
        "fullAbstract": "<b>Background</b> text",
        "pubdate": "2026-12-29T00:00:00Z",
        "volume": "18",
        "issue": "1",
        "identifier": identifier,
        "contentType": "Research"
    })
}

#[test]
fn mdpi_journal_home_sections_are_merged_without_duplicates() {
    let first = mdpi_article_json(
        "https://doi.org/10.3390/genes18010048",
        "48",
        "<i>Genes</i> A",
    );
    let second = mdpi_article_json("10.3390/genes18010049", "49", "Genes B");
    let state = serde_json::json!({
        "journal-articles-genes": {
            "latest": [first],
            "highlyAccessed": [first, second],
            "featured": [second]
        },
        "journal-base-genes": {
            "journal": {
                "name": {"full": "Genes", "system": "genes", "short": "Genes"},
                "issn": "2073-4425"
            }
        }
    });
    let html = format!(
        "<html><head><title>Genes</title></head><body>{}</body></html>",
        nuxt_data_html(state)
    );

    let list = extract_page(
        PublisherId::Mdpi,
        PageMode::List,
        "https://www.mdpi.com/journal/genes",
        &html,
    )
    .unwrap();
    assert_eq!(list.articles.len(), 2);
    assert_eq!(list.articles[0].title.as_deref(), Some("Genes A"));
    assert_eq!(
        list.articles[0].doi.as_deref(),
        Some("10.3390/genes18010048")
    );
    assert_eq!(
        list.articles[0].authors,
        vec!["Ada Lovelace", "Grace Hopper"]
    );
    assert_eq!(
        list.articles[0].abstract_text.as_deref(),
        Some("Background text")
    );
    assert_eq!(
        list.articles[0].url.as_deref(),
        Some("https://www.mdpi.com/2073-4425/18/1/48")
    );
    assert_eq!(list.total_items, None);
    assert_eq!(list.next_page_url, None);

    let journal_page = extract_page(
        PublisherId::Mdpi,
        PageMode::Journal,
        "https://www.mdpi.com/journal/genes",
        &html,
    )
    .unwrap();
    let journal = journal_page.journal.unwrap();
    assert_eq!(journal.name.as_deref(), Some("Genes"));
    assert_eq!(journal.issn.as_deref(), Some("2073-4425"));
    assert_eq!(journal.publisher.as_deref(), Some("MDPI"));
    assert_eq!(
        journal.url.as_deref(),
        Some("https://www.mdpi.com/journal/genes")
    );
}

#[test]
fn mdpi_search_extracts_total_count_and_standard_next_link() {
    let first = mdpi_article_json("10.3390/genes18010048", "48", "Genes A");
    let second = mdpi_article_json("10.3390/genes18010049", "49", "Genes B");
    let state = serde_json::json!({
        "articles-journal:genes-publication_date-50-1": {
            "articles": [first, second],
            "count": 15637
        },
        "journal-header-simple-genes": {
            "name": {"full": "Genes", "system": "genes", "short": "Genes"}
        }
    });
    let html = format!(
        "<html><head><title>Search</title><link rel=\"next\" href=\"/search?journal=genes&amp;sort=publication_date&amp;page=2\"></head><body>{}</body></html>",
        nuxt_data_html(state)
    );
    let page = extract_page(
        PublisherId::Mdpi,
        PageMode::List,
        "https://www.mdpi.com/search?journal=genes&sort=publication_date",
        &html,
    )
    .unwrap();

    assert_eq!(page.articles.len(), 2);
    assert_eq!(page.total_items, Some(15637));
    assert_eq!(
        page.next_page_url.as_deref(),
        Some("https://www.mdpi.com/search?journal=genes&sort=publication_date&page=2")
    );

    let journal_page = extract_page(
        PublisherId::Mdpi,
        PageMode::Journal,
        "https://www.mdpi.com/search?journal=genes&sort=publication_date",
        &html,
    )
    .unwrap();
    let journal = journal_page.journal.unwrap();
    assert_eq!(journal.name.as_deref(), Some("Genes"));
    assert_eq!(journal.publisher.as_deref(), Some("MDPI"));
    assert_eq!(
        journal.url.as_deref(),
        Some("https://www.mdpi.com/journal/genes")
    );
}

#[test]
fn mdpi_next_page_link_requires_allowed_host_and_different_url() {
    let off_domain = extract_page(
        PublisherId::Mdpi,
        PageMode::List,
        "https://www.mdpi.com/search?journal=genes",
        r#"<link rel="next" href="https://evil.example/search?page=2">"#,
    )
    .unwrap();
    assert_eq!(off_domain.next_page_url, None);

    let same_url = extract_page(
        PublisherId::Mdpi,
        PageMode::List,
        "https://www.mdpi.com/search?journal=genes",
        r#"<link rel="next" href="/search?journal=genes#results">"#,
    )
    .unwrap();
    assert_eq!(same_url.next_page_url, None);
}

#[test]
fn mdpi_continuation_links_cover_home_and_most_recent_pages() {
    let home = extract_page(
        PublisherId::Mdpi,
        PageMode::List,
        "https://www.mdpi.com/journal/genes",
        r#"<html><body><a href="/journal/genes/most-recent">See All Most Recent Articles</a></body></html>"#,
    )
    .unwrap();
    assert_eq!(
        home.next_page_url.as_deref(),
        Some("https://www.mdpi.com/journal/genes/most-recent")
    );

    let recent = extract_page(
        PublisherId::Mdpi,
        PageMode::List,
        "https://www.mdpi.com/journal/genes/most-recent",
        r#"<html><body><a href="/search?journal=genes&amp;sort=publication_date">More Articles</a></body></html>"#,
    )
    .unwrap();
    assert_eq!(
        recent.next_page_url.as_deref(),
        Some("https://www.mdpi.com/search?journal=genes&sort=publication_date")
    );
}

#[test]
fn mdpi_list_fills_collector_fields_and_honors_missing_pdf() {
    let state = serde_json::json!({
        "journal-base-genes": {
            "journal": {
                "name": {"full": "Genes", "system": "genes", "short": "Genes"},
                "issn": "2073-4425",
                "totalArticles": 15637
            }
        },
        "articles-journal:genes-publication_date-50-1": {
            "articles": [{
                "id": 2142284,
                "title": "MDPI metadata",
                "reference": {"doi": "https://doi.org/10.3390/genes18010055"},
                "journal": {
                    "name": {"full": "Genes", "system": "genes", "short": "Genes"},
                    "issn": "2073-4425"
                },
                "authors": ["Ada Lovelace", {"name": "Grace Hopper"}],
                "fullAbstract": "<p>Abstract</p>",
                "pubdate": "29 December 2026",
                "volume": "18",
                "issue": "1",
                "identifier": "55",
                "pdfExists": false,
                "language": "en",
                "contentType": "Article",
                "keywords": ["Genomics", "Rice"],
                "taxonomyConcepts": [{"conceptName": "Plant Science"}, {"name": "Genomics"}],
                "labels": [
                    {"type": "keyword", "name": "Bioinformatics"},
                    {"type": "article_type", "name": "Not a keyword"}
                ]
            }]
        }
    });
    let html = nuxt_data_html(state);
    let page = extract_page(
        PublisherId::Mdpi,
        PageMode::List,
        "https://www.mdpi.com/search?journal=genes",
        &html,
    )
    .unwrap();

    assert_eq!(page.total_items, Some(15637));
    assert_eq!(page.articles.len(), 1);
    let article = &page.articles[0];
    assert_eq!(article.source_id.as_deref(), Some("2142284"));
    assert_eq!(article.doi.as_deref(), Some("10.3390/genes18010055"));
    assert_eq!(article.authors, vec!["Ada Lovelace", "Grace Hopper"]);
    assert_eq!(article.abstract_text.as_deref(), Some("Abstract"));
    assert_eq!(article.journal.as_deref(), Some("Genes"));
    assert_eq!(article.issn.as_deref(), Some("2073-4425"));
    assert_eq!(article.publisher.as_deref(), Some("MDPI"));
    assert_eq!(article.published_at.as_deref(), Some("2026-12-29"));
    assert_eq!(article.volume.as_deref(), Some("18"));
    assert_eq!(article.issue.as_deref(), Some("1"));
    assert_eq!(article.pages.as_deref(), Some("55"));
    assert_eq!(article.language.as_deref(), Some("en"));
    assert_eq!(article.article_type.as_deref(), Some("Article"));
    assert_eq!(
        article.keywords,
        vec!["Genomics", "Rice", "Plant Science", "Bioinformatics"]
    );
    assert_eq!(
        article.url.as_deref(),
        Some("https://www.mdpi.com/2073-4425/18/1/55")
    );
    assert_eq!(article.pdf_url, None);
}

#[test]
fn list_page_merge_deduplicates_and_preserves_first_page_metadata() {
    let article = |doi: &str, url: &str, title: &str| ArticleMetadata {
        doi: Some(doi.to_owned()),
        url: Some(url.to_owned()),
        title: Some(title.to_owned()),
        ..ArticleMetadata::default()
    };
    let mut first = PageExtraction {
        title: Some("First".to_owned()),
        total_items: Some(100),
        next_page_url: Some("https://www.mdpi.com/search?page=2".to_owned()),
        articles: vec![article("10.1/a", "https://example.test/a", "A")],
        links: vec![ArticleLink {
            url: "https://example.test/a".to_owned(),
            title: Some("A".to_owned()),
            doi: Some("10.1/a".to_owned()),
        }],
        ..PageExtraction::default()
    };
    let second = PageExtraction {
        title: Some("Second".to_owned()),
        total_items: Some(999),
        next_page_url: Some("https://www.mdpi.com/search?page=3".to_owned()),
        articles: vec![
            article("10.1/a", "https://example.test/a", "A duplicate"),
            article("10.1/b", "https://example.test/b", "B"),
        ],
        links: vec![
            ArticleLink {
                url: "https://example.test/a".to_owned(),
                title: None,
                doi: None,
            },
            ArticleLink {
                url: "https://example.test/b".to_owned(),
                title: Some("B".to_owned()),
                doi: Some("10.1/b".to_owned()),
            },
        ],
        ..PageExtraction::default()
    };

    assert!(first.merge_list_page(&second));
    assert_eq!(first.title.as_deref(), Some("First"));
    assert_eq!(first.total_items, Some(100));
    assert_eq!(
        first.next_page_url.as_deref(),
        Some("https://www.mdpi.com/search?page=3")
    );
    assert_eq!(first.articles.len(), 2);
    assert_eq!(first.links.len(), 2);
    assert!(!first.merge_list_page(&second));
}

#[test]
fn list_page_merge_fills_missing_article_and_journal_metadata() {
    let mut first = PageExtraction {
        articles: vec![ArticleMetadata {
            doi: Some("10.3390/genes18010055".to_owned()),
            title: Some("First title".to_owned()),
            ..ArticleMetadata::default()
        }],
        next_page_url: Some("https://www.mdpi.com/search?page=2".to_owned()),
        ..PageExtraction::default()
    };
    let second = PageExtraction {
        journal: Some(JournalMetadata {
            name: Some("Genes".to_owned()),
            issn: Some("2073-4425".to_owned()),
            publisher: Some("MDPI".to_owned()),
            url: Some("https://www.mdpi.com/journal/genes".to_owned()),
        }),
        total_items: Some(15637),
        next_page_url: Some("https://www.mdpi.com/search?page=3".to_owned()),
        articles: vec![ArticleMetadata {
            source_id: Some("2142284".to_owned()),
            doi: Some("10.3390/genes18010055".to_owned()),
            title: Some("Later title".to_owned()),
            abstract_text: Some("Later abstract".to_owned()),
            journal: Some("Genes".to_owned()),
            issn: Some("2073-4425".to_owned()),
            publisher: Some("MDPI".to_owned()),
            keywords: vec!["Genomics".to_owned()],
            ..ArticleMetadata::default()
        }],
        ..PageExtraction::default()
    };

    assert!(first.merge_list_page(&second));
    assert_eq!(first.total_items, Some(15637));
    assert_eq!(
        first
            .journal
            .as_ref()
            .and_then(|journal| journal.name.as_deref()),
        Some("Genes")
    );
    assert_eq!(first.articles.len(), 1);
    let article = &first.articles[0];
    assert_eq!(article.title.as_deref(), Some("First title"));
    assert_eq!(article.source_id.as_deref(), Some("2142284"));
    assert_eq!(article.abstract_text.as_deref(), Some("Later abstract"));
    assert_eq!(article.journal.as_deref(), Some("Genes"));
    assert_eq!(article.issn.as_deref(), Some("2073-4425"));
    assert_eq!(article.publisher.as_deref(), Some("MDPI"));
    assert_eq!(article.keywords, vec!["Genomics"]);
    assert_eq!(
        first.next_page_url.as_deref(),
        Some("https://www.mdpi.com/search?page=3")
    );
}

#[test]
fn mdpi_nuxt_list_and_journal_are_extracted() {
    let html = mdpi_fixture();
    let page = extract_page(
        PublisherId::Mdpi,
        PageMode::List,
        "https://www.mdpi.com/journal/genes/most_recent",
        &html,
    )
    .unwrap();
    assert_eq!(page.articles.len(), 1);
    let article = &page.articles[0];
    assert_eq!(article.title.as_deref(), Some("A & B"));
    assert_eq!(article.authors, vec!["Ada Lovelace", "Grace Hopper"]);
    assert_eq!(article.abstract_text.as_deref(), Some("Background text"));
    assert_eq!(article.doi.as_deref(), Some("10.3390/genes18010048"));
    assert_eq!(article.journal.as_deref(), Some("Genes"));
    assert_eq!(article.issn.as_deref(), Some("2073-4425"));
    assert_eq!(article.volume.as_deref(), Some("18"));
    assert_eq!(article.issue.as_deref(), Some("1"));
    assert_eq!(article.pages.as_deref(), Some("48"));
    assert_eq!(article.article_type.as_deref(), Some("Research"));
    assert_eq!(
        article.url.as_deref(),
        Some("https://www.mdpi.com/2073-4425/18/1/48")
    );
    assert_eq!(
        article.pdf_url.as_deref(),
        Some("https://www.mdpi.com/2073-4425/18/1/48/pdf")
    );

    let journal_page = extract_page(
        PublisherId::Mdpi,
        PageMode::Journal,
        "https://www.mdpi.com/journal/genes",
        &html,
    )
    .unwrap();
    let journal = journal_page.journal.unwrap();
    assert_eq!(journal.name.as_deref(), Some("Genes"));
    assert_eq!(journal.issn.as_deref(), Some("2073-4425"));
    assert_eq!(journal.publisher.as_deref(), Some("MDPI"));
    assert_eq!(
        journal.url.as_deref(),
        Some("https://www.mdpi.com/journal/genes")
    );
}

#[test]
fn list_links_are_filtered_deduplicated_and_normalized() {
    let html = r#"<html><body>
      <a href="/2073-4425/18/1/48?utm_source=home#top">PDF</a>
      <a href="/2073-4425/18/1/48">Primary title</a>
      <a href="/2073-4425/18/1/48/pdf">Download PDF</a>
      <a href="https://evil.example/2073-4425/18/1/48">Off-domain</a>
      <a href="/journal/genes">Journal home</a>
    </body></html>"#;
    let page = extract_page(
        PublisherId::Mdpi,
        PageMode::List,
        "https://www.mdpi.com/journal/genes",
        html,
    )
    .unwrap();
    assert_eq!(page.links.len(), 1);
    assert_eq!(page.links[0].url, "https://www.mdpi.com/2073-4425/18/1/48");
    assert_eq!(page.links[0].title.as_deref(), Some("Primary title"));
}

#[test]
fn springer_and_wiley_links_derive_dois() {
    let springer = extract_page(
        PublisherId::SpringerNature,
        PageMode::List,
        "https://link.springer.com/journal/12345",
        r#"<a href="/article/10.1007/s12345-026-0001-2">Springer paper</a>"#,
    )
    .unwrap();
    assert_eq!(springer.links.len(), 1);
    assert_eq!(
        springer.links[0].doi.as_deref(),
        Some("10.1007/s12345-026-0001-2")
    );

    let wiley = extract_page(
        PublisherId::Wiley,
        PageMode::List,
        "https://onlinelibrary.wiley.com/journal/12345",
        r#"<a href="/doi/10.1002/abc.123">Wiley paper</a>"#,
    )
    .unwrap();
    assert_eq!(wiley.links.len(), 1);
    assert_eq!(wiley.links[0].doi.as_deref(), Some("10.1002/abc.123"));
}

#[test]
fn sciencedirect_extraction_is_policy_denied() {
    let error = extract_page(
        PublisherId::Elsevier,
        PageMode::Article,
        "https://www.sciencedirect.com/science/article/pii/S0000000000000001",
        "<html></html>",
    )
    .unwrap_err();
    assert!(matches!(error, BrowserError::PolicyDenied { .. }));
}

#[test]
fn authorized_robots_override_allows_extraction_only_for_whitelisted_hosts() {
    let access =
        BrowserAccessConfig::from_values(Some("off"), Some("www.sciencedirect.com")).unwrap();
    let article_html = r#"<html><head>
      <meta name="citation_title" content="Authorized paper">
      <meta name="citation_author" content="Ada Lovelace">
      <meta name="citation_doi" content="10.1016/j.test.2026.001">
    </head></html>"#;
    let page = extract_page_with_access(
        PublisherId::Elsevier,
        PageMode::Article,
        "https://www.sciencedirect.com/science/article/pii/S0000000000000001",
        article_html,
        &access,
    )
    .unwrap();
    assert_eq!(
        page.article.unwrap().title.as_deref(),
        Some("Authorized paper")
    );

    let list = extract_page_with_access(
        PublisherId::Elsevier,
        PageMode::List,
        "https://www.sciencedirect.com/browse/journals-and-books",
        r#"<a href="/science/article/pii/S111">Allowed</a>
           <a href="https://sciencedirect.com/science/article/pii/S222">Sibling</a>"#,
        &access,
    )
    .unwrap();
    assert_eq!(list.links.len(), 1);
    assert!(list.links[0].url.ends_with("/science/article/pii/S111"));

    let sibling_only =
        BrowserAccessConfig::from_values(Some("off"), Some("sciencedirect.com")).unwrap();
    let error = extract_page_with_access(
        PublisherId::Elsevier,
        PageMode::Article,
        "https://www.sciencedirect.com/science/article/pii/S0000000000000001",
        article_html,
        &sibling_only,
    )
    .unwrap_err();
    assert!(matches!(error, BrowserError::PolicyDenied { .. }));
}
