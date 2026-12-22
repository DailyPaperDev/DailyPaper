//! Scoring and explanation logic for the recommendation model.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::profile::{IntentProfile, normalize};

use super::{
    Contribution, RawValues, RecommendationDimension, RecommendationModel, RecommendationResult,
    RecommendationScore, RecommendationSignals, RecommendationSource, RecommendationStats,
    clean_ratings, display_name,
};

impl RecommendationModel {
    pub fn recommend(
        &self,
        ratings: &BTreeMap<String, i64>,
        profile: &IntentProfile,
    ) -> RecommendationResult {
        let known_ids: BTreeSet<String> = self.ids.iter().cloned().collect();
        let clean = clean_ratings(ratings, &known_ids);
        let active_ids = clean
            .iter()
            .filter(|(_, rating)| **rating != 3)
            .map(|(id, rating)| (id.clone(), *rating, (*rating - 3) as f64 / 2.0))
            .collect::<Vec<_>>();
        let has_rating = !active_ids.is_empty();
        let rated_items = clean
            .iter()
            .map(|(id, rating)| (id.clone(), *rating, (*rating - 3) as f64 / 2.0))
            .collect::<Vec<_>>();
        let stats = RecommendationStats {
            total: self.papers.len(),
            rated: rated_items.len(),
            positive: rated_items
                .iter()
                .filter(|(_, rating, _)| *rating >= 4)
                .count(),
            negative: rated_items
                .iter()
                .filter(|(_, rating, _)| *rating <= 2)
                .count(),
            neutral: rated_items
                .iter()
                .filter(|(_, rating, _)| *rating == 3)
                .count(),
        };
        let mut tag_weights_raw: BTreeMap<String, f64> = BTreeMap::new();
        for (paper_id, _, weight) in &active_ids {
            for tag_key in &self.tag_keys[paper_id] {
                *tag_weights_raw.entry(tag_key.clone()).or_insert(0.0) += weight;
            }
        }
        let mut positive_raw: Vec<(String, f64)> = tag_weights_raw
            .iter()
            .filter(|(_, weight)| **weight > 0.01)
            .map(|(tag, weight)| (tag.clone(), *weight))
            .collect();
        positive_raw.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let positive_raw = positive_raw.into_iter().take(6).collect::<Vec<_>>();
        let mut negative_raw: Vec<(String, f64)> = tag_weights_raw
            .iter()
            .filter(|(_, weight)| **weight < -0.01)
            .map(|(tag, weight)| (tag.clone(), *weight))
            .collect();
        negative_raw.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
        let negative_raw = negative_raw.into_iter().take(4).collect::<Vec<_>>();
        let mut readable_tag: HashMap<String, String> = HashMap::new();
        for paper_id in &self.ids {
            if let Some(tags) = self.tag_names.get(paper_id) {
                for raw_tag in tags {
                    readable_tag
                        .entry(normalize(raw_tag))
                        .or_insert_with(|| raw_tag.clone());
                }
            }
        }
        let positive_tags = positive_raw
            .iter()
            .map(|(tag, _)| {
                readable_tag
                    .get(tag)
                    .cloned()
                    .unwrap_or_else(|| tag.clone())
            })
            .collect::<Vec<_>>();
        let negative_tags = negative_raw
            .iter()
            .map(|(tag, _)| {
                readable_tag
                    .get(tag)
                    .cloned()
                    .unwrap_or_else(|| tag.clone())
            })
            .collect::<Vec<_>>();
        let (intent_info, has_intent) = self.intent_info(profile);
        if !has_rating && !has_intent {
            let mut scores = BTreeMap::new();
            for paper_id in &self.ids {
                scores.insert(
                    paper_id.clone(),
                    RecommendationScore {
                        id: paper_id.clone(),
                        score: 0.0,
                        match_score: 50,
                        tone: "neutral".to_owned(),
                        signal: false,
                        dimensions: Vec::new(),
                        reasons: Vec::new(),
                        reason: String::new(),
                        top_positive: None,
                        top_negative: None,
                    },
                );
            }
            return RecommendationResult {
                clean_ratings: clean,
                has_signal: false,
                scores,
                stats,
                positive_tags,
                negative_tags,
                feature_count: self.feature_count,
                signals: RecommendationSignals::default(),
            };
        }

        let mut tag_norm: BTreeMap<String, f64> = BTreeMap::new();
        let max_abs_tag = tag_weights_raw
            .values()
            .map(|value| value.abs())
            .fold(0.0_f64, f64::max);
        if max_abs_tag > 0.0 {
            for (tag, weight) in &tag_weights_raw {
                tag_norm.insert(tag.clone(), weight / max_abs_tag);
            }
        }
        let mut journal_weight: BTreeMap<String, f64> = BTreeMap::new();
        let mut journal_rated: BTreeMap<String, i64> = BTreeMap::new();
        let mut tag_rated: BTreeMap<String, i64> = BTreeMap::new();
        for paper_id in clean.keys() {
            let paper = self.paper(paper_id);
            *journal_rated.entry(paper.journal.clone()).or_insert(0) += 1;
            for tag_key in &self.tag_keys[paper_id] {
                *tag_rated.entry(tag_key.clone()).or_insert(0) += 1;
            }
        }
        for (paper_id, _, weight) in &active_ids {
            let journal = &self.paper(paper_id).journal;
            *journal_weight.entry(journal.clone()).or_insert(0.0) += weight;
        }

        let mut contributions_by_id: HashMap<String, Vec<Contribution>> = HashMap::new();
        for paper_id in &self.ids {
            let mut contributions = Vec::new();
            for (pref_id, rating, weight) in &active_ids {
                if pref_id == paper_id {
                    continue;
                }
                let similarity = self.similarity(paper_id, pref_id);
                contributions.push(Contribution {
                    paper_id: pref_id.clone(),
                    rating: *rating,
                    weight: *weight,
                    impact: weight * similarity,
                });
            }
            contributions_by_id.insert(paper_id.clone(), contributions);
        }
        let total_papers = self.papers.len().max(1) as f64;
        let mut base_scores: HashMap<String, f64> = HashMap::new();
        let mut raw_values: HashMap<String, RawValues> = HashMap::new();
        for paper_id in &self.ids {
            let paper = self.paper(paper_id);
            let contributions = &contributions_by_id[paper_id];
            let abs_weight: f64 = if has_rating {
                contributions.iter().map(|item| item.weight.abs()).sum()
            } else {
                0.0
            };
            let raw_content: f64 = contributions.iter().map(|item| item.impact).sum();
            let mut content_score = if abs_weight > 0.0 {
                raw_content / abs_weight
            } else {
                0.0
            };
            if !has_rating {
                content_score = 0.0;
            }
            let mut top_positive_index: Option<usize> = None;
            let mut top_negative_index: Option<usize> = None;
            for (index, item) in contributions.iter().enumerate() {
                if item.impact > 0.0 {
                    let replace = top_positive_index
                        .map(|current| item.impact > contributions[current].impact)
                        .unwrap_or(true);
                    if replace {
                        top_positive_index = Some(index);
                    }
                }
                if item.impact < 0.0 {
                    let replace = top_negative_index
                        .map(|current| item.impact < contributions[current].impact)
                        .unwrap_or(true);
                    if replace {
                        top_negative_index = Some(index);
                    }
                }
            }
            let top_positive = top_positive_index.map(|index| RecommendationSource {
                paper_id: contributions[index].paper_id.clone(),
                rating: contributions[index].rating,
                title: None,
                short_title: None,
            });
            let top_negative = top_negative_index.map(|index| RecommendationSource {
                paper_id: contributions[index].paper_id.clone(),
                rating: contributions[index].rating,
                title: None,
                short_title: None,
            });
            let tag_keys = &self.tag_keys[paper_id];
            let tag_score = if !tag_keys.is_empty() && has_rating {
                tag_keys
                    .iter()
                    .map(|tag_key| tag_norm.get(tag_key).copied().unwrap_or(0.0))
                    .sum::<f64>()
                    / tag_keys.len() as f64
            } else {
                0.0
            };
            let topic_score = if has_rating {
                0.72 * content_score + 0.28 * tag_score
            } else {
                0.0
            };
            let journal = &paper.journal;
            let journal_score = if has_rating {
                journal_weight.get(journal).copied().unwrap_or(0.0)
                    / (*journal_rated.get(journal).unwrap_or(&0) as f64 + 1.2)
            } else {
                0.0
            };
            let intent = intent_info[paper_id].clone();
            let intent_strength = if has_intent { intent.strength } else { 0.0 };
            let freshness = self.freshness.get(paper_id).copied().unwrap_or(0.35);
            let journal_share =
                *self.journal_paper_count.get(journal).unwrap_or(&0) as f64 / total_papers;
            let rarity = (1.0 - journal_share).clamp(0.0, 1.0);
            let j_seen = *journal_rated.get(journal).unwrap_or(&0);
            let journal_novelty = 0.75 * (1.0 / (1.0 + 0.9 * j_seen as f64)) + 0.25 * rarity;
            let tag_novelty = if !tag_keys.is_empty() {
                tag_keys
                    .iter()
                    .map(|tag_key| {
                        1.0 / (1.0 + 0.65 * *tag_rated.get(tag_key).unwrap_or(&0) as f64)
                    })
                    .sum::<f64>()
                    / tag_keys.len() as f64
            } else {
                0.5
            };
            let explore = (0.6 * journal_novelty + 0.4 * tag_novelty).clamp(0.0, 1.0);
            let core = if has_rating && has_intent {
                0.46 * topic_score + 0.16 * journal_score + 0.36 * intent_strength
            } else if has_rating {
                0.68 * topic_score + 0.22 * journal_score
            } else {
                0.88 * intent_strength
            };
            let base = core + 0.06 * (freshness - 0.5) + 0.05 * (explore - 0.5);
            base_scores.insert(paper_id.clone(), base);
            raw_values.insert(
                paper_id.clone(),
                RawValues {
                    topic: topic_score,
                    journal: journal.clone(),
                    journal_score,
                    intent: intent_strength,
                    intent_info: intent,
                    freshness,
                    explore,
                    core,
                    top_positive,
                    top_negative,
                    journal_rated: j_seen,
                },
            );
        }

        let mut ranked_ids = self.ids.clone();
        ranked_ids.sort_by(|left, right| {
            base_scores[right]
                .total_cmp(&base_scores[left])
                .then_with(|| self.order[left].cmp(&self.order[right]))
        });
        let top_pool: Vec<String> = ranked_ids
            .into_iter()
            .take(60.min(self.ids.len()))
            .collect();
        let mut adjusted = base_scores.clone();
        for (index, paper_id) in top_pool.iter().enumerate() {
            let start = index.saturating_sub(12);
            let peers = &top_pool[start..index];
            if peers.is_empty() {
                continue;
            }
            let current_journal = &self.paper(paper_id).journal;
            let same_journal = peers
                .iter()
                .filter(|peer_id| &self.paper(peer_id).journal == current_journal)
                .count() as f64
                / peers.len() as f64;
            let current_tags = &self.tag_keys[paper_id];
            let tag_overlap = if !current_tags.is_empty() {
                let mut total = 0.0;
                for peer_id in peers {
                    let peer_tags = &self.tag_keys[peer_id];
                    let union = current_tags.union(peer_tags).count();
                    let intersection = current_tags.intersection(peer_tags).count();
                    total += if union > 0 {
                        intersection as f64 / union as f64
                    } else {
                        0.0
                    };
                }
                total / peers.len() as f64
            } else {
                0.0
            };
            adjusted.insert(
                paper_id.clone(),
                base_scores[paper_id] - (0.055 * same_journal + 0.025 * tag_overlap),
            );
        }

        let has_signal = has_rating || has_intent;
        let mut scores = BTreeMap::new();
        for paper_id in &self.ids {
            let values = &raw_values[paper_id];
            let final_score = adjusted[paper_id];
            let tone = if values.core > 0.03 {
                "positive"
            } else if values.core < -0.03 {
                "negative"
            } else {
                "neutral"
            };
            let signal = has_rating || values.intent > 0.0;
            let match_score = ((50.0 + 50.0 * (final_score * 2.2).tanh())
                .round()
                .clamp(0.0, 100.0)) as i64;
            let (dimensions, reasons) =
                self.explain(paper_id, values, profile, tone, has_rating, has_intent);
            scores.insert(
                paper_id.clone(),
                RecommendationScore {
                    id: paper_id.clone(),
                    score: final_score,
                    match_score,
                    tone: tone.to_owned(),
                    signal,
                    dimensions,
                    reason: reasons.join("；"),
                    reasons,
                    top_positive: values.top_positive.clone(),
                    top_negative: values.top_negative.clone(),
                },
            );
        }
        RecommendationResult {
            clean_ratings: clean,
            has_signal,
            scores,
            stats,
            positive_tags,
            negative_tags,
            feature_count: self.feature_count,
            signals: RecommendationSignals {
                ratings: has_rating,
                intent: has_intent,
                ai: profile.ai_enabled && !profile.ai_keywords.is_empty(),
            },
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn explain(
        &self,
        paper_id: &str,
        values: &RawValues,
        profile: &IntentProfile,
        tone: &str,
        has_rating: bool,
        has_intent: bool,
    ) -> (Vec<RecommendationDimension>, Vec<String>) {
        let journal = &values.journal;
        let intent = &values.intent_info;
        let intent_strength = values.intent;
        let topic = values.topic;
        let journal_score = values.journal_score;
        let freshness = values.freshness;
        let explore = values.explore;
        let mut dimensions = Vec::new();

        if has_intent && (!profile.keywords.is_empty() || !profile.ai_keywords.is_empty()) {
            let note = if !intent.explicit_hits.is_empty() {
                format!(
                    "命中：{}",
                    intent
                        .explicit_hits
                        .iter()
                        .take(3)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join("、")
                )
            } else if !intent.ai_hits.is_empty() {
                format!(
                    "AI 扩展：{}",
                    intent
                        .ai_hits
                        .iter()
                        .take(3)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join("、")
                )
            } else {
                "未命中已填写的关键词".to_owned()
            };
            let keyword_strength = intent.keyword_strength;
            dimensions.push(RecommendationDimension {
                key: "keyword".to_owned(),
                label: intent.label.clone(),
                percent: (keyword_strength * 100.0).round() as i64,
                tone: if keyword_strength > 0.08 {
                    "positive"
                } else {
                    "neutral"
                }
                .to_owned(),
                note: Some(note),
            });
        }
        if has_intent && !profile.description.is_empty() {
            let desc_strength = intent.description_strength;
            let desc_hit = intent.description_ratio >= 0.12;
            dimensions.push(RecommendationDimension {
                key: "description".to_owned(),
                label: "描述匹配".to_owned(),
                percent: (desc_strength * 100.0).round() as i64,
                tone: if desc_hit { "positive" } else { "neutral" }.to_owned(),
                note: Some(if desc_hit {
                    "与你的描述方向相符".to_owned()
                } else {
                    "尚未命中描述关键词".to_owned()
                }),
            });
        }
        if has_rating {
            let (topic_tone, topic_label, topic_note) = if topic > 0.025 {
                let source = values.top_positive.as_ref().and_then(|source| {
                    self.by_id
                        .get(&source.paper_id)
                        .map(|index| &self.papers[*index])
                });
                let note = if let Some(source) = source {
                    format!("与《{}》方向相近", display_name(Some(source), 28))
                } else {
                    "与你的正向评分主题接近".to_owned()
                };
                ("positive", "主题相近", note)
            } else if topic < -0.025 {
                let source = values.top_negative.as_ref().and_then(|source| {
                    self.by_id
                        .get(&source.paper_id)
                        .map(|index| &self.papers[*index])
                });
                let note = if let Some(source) = source {
                    format!("与低分论文《{}》方向接近", display_name(Some(source), 28))
                } else {
                    "与你的低分论文方向接近".to_owned()
                };
                ("negative", "方向偏离", note)
            } else {
                ("neutral", "主题相近", "暂无明确主题倾向".to_owned())
            };
            dimensions.push(RecommendationDimension {
                key: "topic".to_owned(),
                label: topic_label.to_owned(),
                percent: (topic.abs().min(1.0) * 100.0).round() as i64,
                tone: topic_tone.to_owned(),
                note: Some(topic_note),
            });
            let (dim_tone, dim_label, journal_note) = if journal_score > 0.025 {
                (
                    "positive",
                    "期刊偏好",
                    format!("你更认可《{journal}》的论文"),
                )
            } else if journal_score < -0.025 {
                (
                    "negative",
                    "期刊偏低",
                    format!("你对《{journal}》的论文评分较低"),
                )
            } else {
                ("neutral", "期刊偏好", format!("《{journal}》尚无明确偏好"))
            };
            dimensions.push(RecommendationDimension {
                key: "journal".to_owned(),
                label: dim_label.to_owned(),
                percent: (journal_score.abs().min(1.0) * 100.0).round() as i64,
                tone: dim_tone.to_owned(),
                note: Some(journal_note),
            });
        }
        dimensions.push(RecommendationDimension {
            key: "freshness".to_owned(),
            label: "新鲜度".to_owned(),
            percent: (freshness * 100.0).round() as i64,
            tone: if freshness >= 0.7 {
                "positive"
            } else {
                "neutral"
            }
            .to_owned(),
            note: Some(if freshness >= 0.7 {
                "近期发表".to_owned()
            } else {
                "发表时间较早".to_owned()
            }),
        });
        let explore_note = if values.journal_rated == 0 {
            format!("你较少阅读《{journal}》")
        } else if explore >= 0.62 {
            "换一个角度拓展阅读范围".to_owned()
        } else {
            "保持阅读多样性".to_owned()
        };
        dimensions.push(RecommendationDimension {
            key: "explore".to_owned(),
            label: "探索发现".to_owned(),
            percent: (explore * 100.0).round() as i64,
            tone: "explore".to_owned(),
            note: Some(explore_note),
        });
        let mut candidates: Vec<(f64, String)> = Vec::new();
        if !intent.explicit_hits.is_empty() {
            candidates.push((
                0.74 + 0.2 * intent_strength,
                format!(
                    "命中关键词：{}",
                    intent
                        .explicit_hits
                        .iter()
                        .take(3)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join("、")
                ),
            ));
        }
        if !intent.ai_hits.is_empty() {
            candidates.push((
                0.66 + 0.16 * intent_strength,
                format!(
                    "AI 扩展匹配：{}",
                    intent
                        .ai_hits
                        .iter()
                        .take(3)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join("、")
                ),
            ));
        }
        if intent.description_ratio >= 0.14 {
            candidates.push((
                0.58 + 0.2 * intent.description_ratio.min(1.0),
                "符合你的描述方向".to_owned(),
            ));
        }
        if has_rating {
            if let Some(top) = &values.top_positive
                && topic > 0.02
            {
                let source = self
                    .by_id
                    .get(&top.paper_id)
                    .map(|index| &self.papers[*index]);
                candidates.push((
                    0.86 * topic.min(1.0) + 0.3,
                    format!("与《{}》方向相近", display_name(source, 28)),
                ));
            }
            if let Some(top) = &values.top_negative
                && topic < -0.02
            {
                let source = self
                    .by_id
                    .get(&top.paper_id)
                    .map(|index| &self.papers[*index]);
                candidates.push((
                    0.86 * topic.abs().min(1.0) + 0.3,
                    format!("与《{}》方向相近，但你给了低分", display_name(source, 28)),
                ));
            }
            if journal_score > 0.025 {
                candidates.push((
                    0.44 + 0.2 * journal_score.min(1.0),
                    format!("偏好期刊《{journal}》"),
                ));
            } else if journal_score < -0.025 {
                candidates.push((
                    0.44 + 0.2 * journal_score.abs().min(1.0),
                    format!("较少认可期刊《{journal}》"),
                ));
            }
        }
        if tone != "negative" && explore >= 0.62 {
            if values.journal_rated == 0 {
                candidates.push((0.34 + 0.2 * explore, format!("探索较少阅读的《{journal}》")));
            } else {
                candidates.push((0.3 + 0.15 * explore, "拓展新的研究方向".to_owned()));
            }
        }
        if freshness >= 0.78 {
            candidates.push((0.25 + 0.15 * freshness, "较新发表".to_owned()));
        }
        candidates.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        let mut reasons: Vec<String> = Vec::new();
        for (_, text) in candidates {
            if !reasons.contains(&text) {
                reasons.push(text);
            }
            if reasons.len() >= 2 {
                break;
            }
        }
        if reasons.is_empty() {
            if tone == "negative" {
                reasons.push("与低分论文方向接近".to_owned());
            } else if tone == "positive" {
                reasons.push("综合偏好推荐".to_owned());
            }
        }
        let _ = paper_id;
        (dimensions, reasons)
    }
}
