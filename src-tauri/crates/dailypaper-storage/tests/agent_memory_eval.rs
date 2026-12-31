use std::{cmp::Ordering, collections::BTreeMap};

use dailypaper_storage::{
    AgentConversationIndexRow, AgentMemoryInput, AgentMemoryKind, AgentMemoryListQuery,
    AgentMemoryScope, AgentMemorySearchQuery, AgentMemorySourceInput, AgentMemorySourceKind,
    AgentMemoryStatus, Storage,
};
use serde_json::json;
use tempfile::tempdir;

const EVAL_PAPER: &str = "paper-eval";
const METRIC_K: usize = 5;
const MIN_RECALL_AT_5: f64 = 0.90;
const MIN_MRR: f64 = 0.90;
const MIN_NDCG_AT_5: f64 = 0.90;

struct CorpusEntry {
    label: &'static str,
    kind: AgentMemoryKind,
    text: &'static str,
    entities: &'static [&'static str],
}

struct EvalQuery {
    name: &'static str,
    query: &'static str,
    judgments: &'static [(&'static str, u8)],
}

#[derive(Clone, Copy, Debug, Default)]
struct RetrievalMetrics {
    recall_at_5: f64,
    mrr: f64,
    ndcg_at_5: f64,
}

const EVAL_CORPUS: &[CorpusEntry] = &[
    CorpusEntry {
        label: "e_brca1_hr",
        kind: AgentMemoryKind::Fact,
        text: "Homologous recombination BRCA1 pathway repairs DNA double-strand breaks.",
        entities: &["BRCA1", "homologous recombination"],
    },
    CorpusEntry {
        label: "e_rad51_hr",
        kind: AgentMemoryKind::Summary,
        text: "BRCA1 promotes RAD51 assembly on homologous recombination intermediates.",
        entities: &["BRCA1", "RAD51", "homologous recombination"],
    },
    CorpusEntry {
        label: "e_hr_stability",
        kind: AgentMemoryKind::Summary,
        text: "Homologous recombination preserves genome stability during DNA replication stress.",
        entities: &["homologous recombination"],
    },
    CorpusEntry {
        label: "e_folding_hydrophobic",
        kind: AgentMemoryKind::Fact,
        text: "Protein folding depends on hydrophobic interactions and molecular chaperones.",
        entities: &["protein folding"],
    },
    CorpusEntry {
        label: "e_folding_chaperone",
        kind: AgentMemoryKind::Fact,
        text: "Molecular chaperones bind exposed hydrophobic patches to prevent aggregation.",
        entities: &["molecular chaperones"],
    },
    CorpusEntry {
        label: "e_kras_inhibitor",
        kind: AgentMemoryKind::Fact,
        text: "KRAS G12D inhibitors block MAPK signaling in pancreatic cancer.",
        entities: &["KRAS", "MAPK"],
    },
    CorpusEntry {
        label: "e_crispr_edit",
        kind: AgentMemoryKind::Fact,
        text: "CRISPR-Cas9 editing efficiency varies with chromatin accessibility.",
        entities: &["CRISPR-Cas9"],
    },
    CorpusEntry {
        label: "e_p53_checkpoint",
        kind: AgentMemoryKind::Summary,
        text: "p53 activates the cell cycle checkpoint after DNA damage.",
        entities: &["p53"],
    },
    CorpusEntry {
        label: "c_protein_folding",
        kind: AgentMemoryKind::Summary,
        text: "蛋白质折叠机制依赖疏水作用和分子伴侣。",
        entities: &["蛋白质折叠", "疏水作用"],
    },
    CorpusEntry {
        label: "c_hydrophobic_drive",
        kind: AgentMemoryKind::Fact,
        text: "疏水作用驱动蛋白质折叠并减少错误聚集。",
        entities: &["疏水作用"],
    },
    CorpusEntry {
        label: "c_hr_repair",
        kind: AgentMemoryKind::Summary,
        text: "同源重组修复通路维持基因组稳定性。",
        entities: &["同源重组"],
    },
    CorpusEntry {
        label: "c_dna_break",
        kind: AgentMemoryKind::Fact,
        text: "DNA 修复通路依赖同源重组处理双链断裂。",
        entities: &["同源重组", "DNA修复"],
    },
    CorpusEntry {
        label: "c_single_cell",
        kind: AgentMemoryKind::Summary,
        text: "单细胞测序揭示肿瘤微环境中的免疫细胞异质性。",
        entities: &["单细胞测序"],
    },
    CorpusEntry {
        label: "c_mrna_delivery",
        kind: AgentMemoryKind::Fact,
        text: "mRNA 递送系统实现组织特异性蛋白表达。",
        entities: &["mRNA递送"],
    },
    CorpusEntry {
        label: "c_p53_checkpoint",
        kind: AgentMemoryKind::Summary,
        text: "p53 在 DNA 损伤后激活细胞周期检查点。",
        entities: &["p53"],
    },
    CorpusEntry {
        label: "c_p53_cdkn1a",
        kind: AgentMemoryKind::Fact,
        text: "p53 上调 CDKN1A 并诱导细胞周期停滞。",
        entities: &["p53", "CDKN1A"],
    },
    CorpusEntry {
        label: "c_crispr_screen",
        kind: AgentMemoryKind::Summary,
        text: "CRISPR 筛选鉴定出调控细胞周期的关键基因。",
        entities: &["CRISPR"],
    },
    CorpusEntry {
        label: "m_brca1_pathway",
        kind: AgentMemoryKind::Summary,
        text: "BRCA1 参与 DNA 修复通路并维持基因组稳定性。",
        entities: &["BRCA1"],
    },
    CorpusEntry {
        label: "m_hr_pathway",
        kind: AgentMemoryKind::Fact,
        text: "DNA 修复通路中的同源重组依赖 BRCA1 招募。",
        entities: &["BRCA1", "同源重组"],
    },
];

const EVAL_QUERIES: &[EvalQuery] = &[
    EvalQuery {
        name: "english_brca1_recombination",
        query: "homologous recombination BRCA1",
        judgments: &[("e_brca1_hr", 2), ("e_rad51_hr", 2), ("e_hr_stability", 1)],
    },
    EvalQuery {
        name: "english_protein_folding",
        query: "protein folding hydrophobic interactions",
        judgments: &[("e_folding_hydrophobic", 2), ("e_folding_chaperone", 1)],
    },
    EvalQuery {
        name: "chinese_protein_folding",
        query: "蛋白质折叠 疏水作用",
        judgments: &[("c_protein_folding", 2), ("c_hydrophobic_drive", 2)],
    },
    EvalQuery {
        name: "chinese_homologous_recombination",
        query: "同源重组 修复通路",
        judgments: &[("c_hr_repair", 2), ("c_dna_break", 2), ("m_hr_pathway", 2)],
    },
    EvalQuery {
        name: "mixed_brca1_dna_repair",
        query: "BRCA1 DNA修复通路",
        judgments: &[
            ("m_brca1_pathway", 2),
            ("m_hr_pathway", 2),
            ("c_dna_break", 1),
        ],
    },
    EvalQuery {
        name: "mixed_p53_checkpoint",
        query: "p53 细胞周期检查点",
        judgments: &[("c_p53_checkpoint", 2), ("c_p53_cdkn1a", 1)],
    },
    EvalQuery {
        name: "mixed_mrna_tissue_expression",
        query: "mRNA 组织特异性表达",
        judgments: &[("c_mrna_delivery", 2)],
    },
];

async fn test_storage() -> (tempfile::TempDir, Storage) {
    let temp = tempdir().unwrap();
    let database = temp.path().join("radar.db");
    let storage = Storage::open(&database).await.unwrap();
    (temp, storage)
}

fn memory_input(
    scope: AgentMemoryScope,
    scope_id: &str,
    kind: AgentMemoryKind,
    text: &str,
    entities: &[&str],
) -> AgentMemoryInput {
    AgentMemoryInput {
        scope,
        scope_id: scope_id.to_owned(),
        kind,
        text: text.to_owned(),
        importance: 0.5,
        confidence: 0.5,
        status: AgentMemoryStatus::Active,
        metadata: json!({}),
        sources: Vec::new(),
        entities: entities.iter().map(|value| (*value).to_owned()).collect(),
        conflicts_with: Vec::new(),
        superseded_by: None,
    }
}

async fn seed_paper_memory(
    storage: &Storage,
    paper_id: &str,
    page_index: u32,
    kind: AgentMemoryKind,
    text: &str,
    entities: &[&str],
) -> String {
    let mut input = memory_input(AgentMemoryScope::Paper, paper_id, kind, text, entities);
    input.sources = vec![AgentMemorySourceInput {
        kind: AgentMemorySourceKind::PaperPage,
        paper_id: Some(paper_id.to_owned()),
        page_index: Some(page_index),
        quote: Some(text.to_owned()),
        ..Default::default()
    }];
    storage.agent_upsert_memory(&input).await.unwrap().id
}

async fn seed_conversation_memory(
    storage: &Storage,
    conversation_id: &str,
    paper_id: &str,
    text: &str,
    entities: &[&str],
) -> String {
    let mut input = memory_input(
        AgentMemoryScope::Conversation,
        conversation_id,
        AgentMemoryKind::Decision,
        text,
        entities,
    );
    input.sources = vec![AgentMemorySourceInput {
        kind: AgentMemorySourceKind::Message,
        paper_id: Some(paper_id.to_owned()),
        conversation_id: Some(conversation_id.to_owned()),
        message_id: Some(format!("message-{conversation_id}")),
        ..Default::default()
    }];
    storage.agent_upsert_memory(&input).await.unwrap().id
}

fn conversation(conversation_id: &str, paper_id: &str) -> AgentConversationIndexRow {
    AgentConversationIndexRow {
        conversation_id: conversation_id.to_owned(),
        paper_id: Some(paper_id.to_owned()),
        attachment_id: None,
        title: format!("Conversation {conversation_id}"),
        created_at: "2026-12-30T00:00:00Z".to_owned(),
        updated_at: "2026-12-30T00:00:00Z".to_owned(),
        message_count: 2,
        compacted_at: None,
    }
}

fn naive_normalize(value: &str) -> String {
    value
        .chars()
        .flat_map(char::to_lowercase)
        .map(|character| {
            if character.is_alphanumeric() {
                character
            } else {
                ' '
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn naive_query_terms(query: &str) -> Vec<String> {
    let mut terms = naive_normalize(query)
        .split_whitespace()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    terms.sort();
    terms.dedup();
    terms
}

fn naive_lexical_ranking(query: &str, corpus: &[CorpusEntry]) -> Vec<String> {
    let terms = naive_query_terms(query);
    if terms.is_empty() {
        return Vec::new();
    }
    let mut scored = corpus
        .iter()
        .filter_map(|entry| {
            let normalized = naive_normalize(entry.text);
            let matched = terms
                .iter()
                .filter(|term| normalized.contains(term.as_str()))
                .count();
            (matched > 0).then(|| (entry.label.to_owned(), matched as f64 / terms.len() as f64))
        })
        .collect::<Vec<_>>();
    scored.sort_by(|left, right| {
        right
            .1
            .partial_cmp(&left.1)
            .unwrap_or(Ordering::Equal)
            .then_with(|| left.0.cmp(&right.0))
    });
    scored
        .into_iter()
        .take(METRIC_K)
        .map(|(label, _)| label)
        .collect()
}

async fn actual_ranking(
    storage: &Storage,
    labels_by_id: &BTreeMap<String, String>,
    query_text: &str,
) -> Vec<String> {
    let query = AgentMemorySearchQuery {
        query: query_text.to_owned(),
        scopes: vec![AgentMemoryScope::Paper],
        paper_id: Some(EVAL_PAPER.to_owned()),
        limit: METRIC_K,
        ..Default::default()
    };
    storage
        .agent_search_memories(&query)
        .await
        .unwrap()
        .into_iter()
        .map(|hit| {
            assert_eq!(hit.memory.scope, AgentMemoryScope::Paper);
            assert_eq!(hit.memory.scope_id, EVAL_PAPER);
            labels_by_id
                .get(&hit.memory.id)
                .cloned()
                .unwrap_or_else(|| panic!("unexpected memory hit: {}", hit.memory.id))
        })
        .collect()
}

fn graded_gain(grade: u8) -> f64 {
    2.0_f64.powi(i32::from(grade)) - 1.0
}

fn metrics_for_ranking(
    ranking: &[String],
    judgments: &BTreeMap<&'static str, u8>,
) -> RetrievalMetrics {
    let relevant_total = judgments.values().filter(|&&grade| grade > 0).count();
    let top = ranking.iter().take(METRIC_K).collect::<Vec<_>>();
    let found = top
        .iter()
        .filter(|label| judgments.get(label.as_str()).copied().unwrap_or(0) > 0)
        .count();
    let recall_at_5 = if relevant_total == 0 {
        0.0
    } else {
        found as f64 / relevant_total as f64
    };
    let mrr = top
        .iter()
        .enumerate()
        .find_map(|(index, label)| {
            (judgments.get(label.as_str()).copied().unwrap_or(0) > 0)
                .then_some(1.0 / (index + 1) as f64)
        })
        .unwrap_or(0.0);
    let dcg = top
        .iter()
        .enumerate()
        .map(|(index, label)| {
            let grade = judgments.get(label.as_str()).copied().unwrap_or(0);
            graded_gain(grade) / ((index + 2) as f64).log2()
        })
        .sum::<f64>();
    let mut ideal_grades = judgments
        .values()
        .copied()
        .filter(|&grade| grade > 0)
        .collect::<Vec<_>>();
    ideal_grades.sort_unstable_by(|left, right| right.cmp(left));
    let idcg = ideal_grades
        .iter()
        .take(METRIC_K)
        .enumerate()
        .map(|(index, &grade)| graded_gain(grade) / ((index + 2) as f64).log2())
        .sum::<f64>();
    let ndcg_at_5 = if idcg == 0.0 { 0.0 } else { dcg / idcg };
    RetrievalMetrics {
        recall_at_5,
        mrr,
        ndcg_at_5,
    }
}

fn aggregate_metrics(rankings: &[Vec<String>], queries: &[EvalQuery]) -> RetrievalMetrics {
    assert_eq!(rankings.len(), queries.len());
    let mut aggregate = RetrievalMetrics::default();
    for (ranking, query) in rankings.iter().zip(queries) {
        let judgments = query.judgments.iter().copied().collect::<BTreeMap<_, _>>();
        let metrics = metrics_for_ranking(ranking, &judgments);
        aggregate.recall_at_5 += metrics.recall_at_5;
        aggregate.mrr += metrics.mrr;
        aggregate.ndcg_at_5 += metrics.ndcg_at_5;
    }
    let count = queries.len() as f64;
    aggregate.recall_at_5 /= count;
    aggregate.mrr /= count;
    aggregate.ndcg_at_5 /= count;
    aggregate
}

#[tokio::test]
async fn offline_memory_recall_evaluation_meets_baseline_and_thresholds() {
    let (_temp, storage) = test_storage().await;
    let mut labels_by_id = BTreeMap::new();
    for (index, entry) in EVAL_CORPUS.iter().enumerate() {
        let id = seed_paper_memory(
            &storage,
            EVAL_PAPER,
            index as u32,
            entry.kind,
            entry.text,
            entry.entities,
        )
        .await;
        labels_by_id.insert(id, entry.label.to_owned());
    }
    let listed = storage
        .agent_list_memories(&AgentMemoryListQuery {
            scope: Some(AgentMemoryScope::Paper),
            scope_id: Some(EVAL_PAPER.to_owned()),
            limit: 100,
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(listed.len(), EVAL_CORPUS.len());

    let _paper_decoy = seed_paper_memory(
        &storage,
        "paper-other",
        0,
        AgentMemoryKind::Fact,
        "BRCA1 homologous recombination protein folding hydrophobic interactions p53 cell cycle",
        &["BRCA1", "p53"],
    )
    .await;
    let _user_decoy = storage
        .agent_upsert_memory(&memory_input(
            AgentMemoryScope::User,
            "global",
            AgentMemoryKind::Preference,
            "BRCA1 homologous recombination protein folding 蛋白质折叠 p53",
            &["BRCA1", "p53"],
        ))
        .await
        .unwrap()
        .id;

    for query in EVAL_QUERIES {
        for (label, _) in query.judgments {
            assert!(
                EVAL_CORPUS.iter().any(|entry| entry.label == *label),
                "query {} labels unknown memory {label}",
                query.name
            );
        }
    }

    let mut actual_rankings = Vec::with_capacity(EVAL_QUERIES.len());
    let mut baseline_rankings = Vec::with_capacity(EVAL_QUERIES.len());
    for query in EVAL_QUERIES {
        let actual = actual_ranking(&storage, &labels_by_id, query.query).await;
        assert!(
            !actual.is_empty(),
            "query {} returned no memories",
            query.name
        );
        actual_rankings.push(actual);
        baseline_rankings.push(naive_lexical_ranking(query.query, EVAL_CORPUS));
    }

    let actual = aggregate_metrics(&actual_rankings, EVAL_QUERIES);
    let baseline = aggregate_metrics(&baseline_rankings, EVAL_QUERIES);

    assert!(
        actual.recall_at_5 + 1e-9 >= baseline.recall_at_5,
        "actual recall {actual:?} fell below baseline {baseline:?}"
    );
    assert!(
        actual.mrr + 1e-9 >= baseline.mrr,
        "actual MRR {actual:?} fell below baseline {baseline:?}"
    );
    assert!(
        actual.ndcg_at_5 + 1e-9 >= baseline.ndcg_at_5,
        "actual nDCG {actual:?} fell below baseline {baseline:?}"
    );
    assert!(
        actual.recall_at_5 > baseline.recall_at_5
            || actual.mrr > baseline.mrr
            || actual.ndcg_at_5 > baseline.ndcg_at_5,
        "evaluation fixture no longer distinguishes actual retrieval from baseline: actual={actual:?}, baseline={baseline:?}"
    );
    assert!(
        actual.recall_at_5 >= MIN_RECALL_AT_5,
        "Recall@5 {} below threshold {MIN_RECALL_AT_5}",
        actual.recall_at_5
    );
    assert!(
        actual.mrr >= MIN_MRR,
        "MRR {} below threshold {MIN_MRR}",
        actual.mrr
    );
    assert!(
        actual.ndcg_at_5 >= MIN_NDCG_AT_5,
        "nDCG@5 {} below threshold {MIN_NDCG_AT_5}",
        actual.ndcg_at_5
    );
}

#[tokio::test]
async fn search_enforces_paper_isolation_and_memory_scopes() {
    let (_temp, storage) = test_storage().await;
    storage
        .agent_upsert_conversation(&conversation("conv-alpha", "paper-alpha"))
        .await
        .unwrap();
    storage
        .agent_upsert_conversation(&conversation("conv-beta", "paper-beta"))
        .await
        .unwrap();

    let paper_alpha = seed_paper_memory(
        &storage,
        "paper-alpha",
        1,
        AgentMemoryKind::Fact,
        "BRCA1 shared kinase mechanism in alpha paper.",
        &["BRCA1"],
    )
    .await;
    let paper_beta = seed_paper_memory(
        &storage,
        "paper-beta",
        1,
        AgentMemoryKind::Fact,
        "BRCA1 shared kinase mechanism in beta paper.",
        &["BRCA1"],
    )
    .await;
    let conv_alpha = seed_conversation_memory(
        &storage,
        "conv-alpha",
        "paper-alpha",
        "BRCA1 shared kinase decision for alpha conversation.",
        &["BRCA1"],
    )
    .await;
    let conv_beta = seed_conversation_memory(
        &storage,
        "conv-beta",
        "paper-beta",
        "BRCA1 shared kinase decision for beta conversation.",
        &["BRCA1"],
    )
    .await;
    let user = storage
        .agent_upsert_memory(&memory_input(
            AgentMemoryScope::User,
            "global",
            AgentMemoryKind::Preference,
            "BRCA1 shared kinase global response preference.",
            &["BRCA1"],
        ))
        .await
        .unwrap()
        .id;

    let paper_alpha_hits = storage
        .agent_search_memories(&AgentMemorySearchQuery {
            query: "BRCA1 shared kinase".to_owned(),
            scopes: vec![AgentMemoryScope::Paper],
            paper_id: Some("paper-alpha".to_owned()),
            limit: 20,
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(
        paper_alpha_hits
            .iter()
            .map(|hit| hit.memory.id.clone())
            .collect::<Vec<_>>(),
        vec![paper_alpha.clone()]
    );

    let paper_beta_hits = storage
        .agent_search_memories(&AgentMemorySearchQuery {
            query: "BRCA1 shared kinase".to_owned(),
            scopes: vec![AgentMemoryScope::Paper],
            paper_id: Some("paper-beta".to_owned()),
            limit: 20,
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(
        paper_beta_hits
            .iter()
            .map(|hit| hit.memory.id.clone())
            .collect::<Vec<_>>(),
        vec![paper_beta.clone()]
    );

    let paper_alpha_context = storage
        .agent_search_memories(&AgentMemorySearchQuery {
            query: "BRCA1 shared kinase".to_owned(),
            paper_id: Some("paper-alpha".to_owned()),
            limit: 20,
            ..Default::default()
        })
        .await
        .unwrap();
    let paper_alpha_context_ids = paper_alpha_context
        .iter()
        .map(|hit| hit.memory.id.clone())
        .collect::<Vec<_>>();
    assert!(paper_alpha_context_ids.contains(&paper_alpha));
    assert!(paper_alpha_context_ids.contains(&conv_alpha));
    assert!(paper_alpha_context_ids.contains(&user));
    assert!(!paper_alpha_context_ids.contains(&paper_beta));
    assert!(!paper_alpha_context_ids.contains(&conv_beta));

    let conversation_hits = storage
        .agent_search_memories(&AgentMemorySearchQuery {
            query: "BRCA1 shared kinase".to_owned(),
            scopes: vec![AgentMemoryScope::Conversation],
            scope_id: Some("conv-alpha".to_owned()),
            limit: 20,
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(
        conversation_hits
            .iter()
            .map(|hit| hit.memory.id.clone())
            .collect::<Vec<_>>(),
        vec![conv_alpha]
    );

    let user_hits = storage
        .agent_search_memories(&AgentMemorySearchQuery {
            query: "BRCA1 shared kinase".to_owned(),
            scopes: vec![AgentMemoryScope::User],
            limit: 20,
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(
        user_hits
            .iter()
            .map(|hit| hit.memory.id.clone())
            .collect::<Vec<_>>(),
        vec![user]
    );
}
