"""可解释的本地内容推荐算法（Python 标准库实现，无网络依赖）。"""

from __future__ import annotations

import math
import re
import unicodedata
from collections import Counter
from typing import Any, Iterable


RATING_LABELS = {
    1: "不感兴趣",
    2: "较少关注",
    3: "一般",
    4: "感兴趣",
    5: "非常感兴趣",
}

STOP_EN = {
    "a", "an", "the", "and", "or", "but", "if", "then", "else", "of", "to", "in", "on", "at", "by",
    "for", "from", "with", "without", "into", "onto", "through", "across", "between", "within", "over",
    "under", "about", "against", "during", "before", "after", "above", "below", "up", "down", "out",
    "off", "again", "further", "once", "here", "there", "when", "where", "why", "how", "all", "any",
    "both", "each", "few", "more", "most", "other", "some", "such", "no", "nor", "not", "only", "own",
    "same", "so", "than", "too", "very", "can", "could", "may", "might", "must", "shall", "should",
    "will", "would", "is", "are", "was", "were", "be", "been", "being", "am", "do", "does", "did",
    "doing", "have", "has", "had", "having", "it", "its", "itself", "this", "that", "these", "those",
    "we", "us", "our", "ours", "you", "your", "they", "them", "their", "he", "she", "him", "her",
    "who", "whom", "which", "what", "also", "via", "using", "used", "use", "based", "toward", "towards",
    "new", "novel", "recent", "high", "low", "large", "small", "well", "much", "many", "very", "only",
    "method", "methods", "approach", "approaches", "framework", "frameworks", "tool", "tools", "data",
    "analysis", "analyses", "result", "results", "study", "studies", "work", "works", "paper", "papers",
    "model", "models", "modeling", "modelling", "task", "tasks", "performance", "enable", "enables",
    "enabled", "show", "shows", "demonstrate", "demonstrates", "provide", "provides", "allow", "allows",
    "existing", "current", "widely", "commonly", "typically", "often", "different", "various",
    "multiple", "first", "second", "two", "three", "one", "due", "while",
}

STOP_ZH_CHARS = set("的了着过吗呢吧啊与和及或而则是在为于以为由从到使被把将就也都还又很更最")
STOP_ZH_BIGRAMS = {
    "以及", "并且", "或者", "基于", "通过", "用于", "进行", "提供", "实现", "采用", "利用", "其中",
    "包括", "相关", "能够", "可以", "这个", "这些", "一种", "具有", "对于", "由于", "为了", "从而",
    "进而", "同时", "此外", "不同", "我们", "他们", "它们", "一个", "本文", "提出", "开发", "建立",
    "构建", "结合", "针对", "面向", "涵盖", "支持", "方法", "算法", "工具", "数据", "结果", "研究",
    "模型", "任务", "性能", "提升", "提高", "准确", "能力", "过程", "问题", "挑战", "优势", "表现",
    "表明", "显示", "发现", "使用", "无需", "所有", "任何", "主要", "其他", "多种", "多个", "每种",
    "每个", "直接", "有效", "新的", "现有", "传统", "已有", "目前", "工作", "文章", "系统", "方案",
    "策略", "流程", "平台", "技术", "应用", "场景", "方面", "水平", "程度", "范围", "部分", "情况",
}

_CJK_RUN = re.compile(r"[\u3400-\u9fff]+")
_EN_WORD = re.compile(r"[a-z][a-z0-9]*(?:-[a-z0-9]+)*")


def normalize(value: Any) -> str:
    return unicodedata.normalize("NFKC", str(value or "")).lower()


def _stem_en(word: str) -> str:
    w = word
    if len(w) > 4 and w.endswith("ies"):
        return w[:-3] + "y"
    if len(w) > 5 and w.endswith("ing"):
        w = w[:-3]
    elif len(w) > 4 and w.endswith("ed"):
        w = w[:-2]
    elif len(w) > 4 and w.endswith("es"):
        w = w[:-2]
    elif len(w) > 3 and w.endswith("s") and not w.endswith("ss"):
        w = w[:-1]
    return w


def _add_text_features(target: Counter[str], text: str, weight: float) -> None:
    value = normalize(text)
    for run in _CJK_RUN.findall(value):
        for i in range(len(run) - 1):
            bigram = run[i:i + 2]
            if bigram in STOP_ZH_BIGRAMS or any(ch in STOP_ZH_CHARS for ch in bigram):
                continue
            target[f"zh:{bigram}"] += weight
    latin = _CJK_RUN.sub(" ", value)
    for match in _EN_WORD.finditer(latin):
        word = match.group(0)
        parts = word.split("-")
        if len(parts) > 1 and len(word) >= 4:
            target[f"en:{word}"] += weight
        for part in parts:
            if len(part) < 2 or part in STOP_EN:
                continue
            stem = _stem_en(part)
            if len(stem) >= 2 and stem not in STOP_EN:
                target[f"en:{stem}"] += weight


def _raw_features(paper: dict[str, Any]) -> Counter[str]:
    raw: Counter[str] = Counter()
    tags = paper.get("tags") or []
    _add_text_features(raw, paper.get("title", ""), 3.1)
    _add_text_features(raw, " ".join(tags), 2.5)
    for tag in tags:
        raw[f"tag:{normalize(tag)}"] += 4.8
    # AI-generated insights are display-only: skip them so on-demand generation
    # never changes recommendation scores, feature counts or list order.
    if not paper.get("methodGeneratedAt"):
        _add_text_features(raw, paper.get("method", ""), 1.65)
    if not paper.get("contributionGeneratedAt"):
        _add_text_features(raw, paper.get("contribution", ""), 1.2)
    raw[f"journal:{normalize(paper.get('journal', ''))}"] += 0.55
    return raw


class RecommendationModel:
    """基于带权 TF-IDF 向量与中心化评分权重的可解释内容推荐。"""

    def __init__(self, papers: Iterable[dict[str, Any]]) -> None:
        self.papers = list(papers)
        self.by_id = {paper["id"]: paper for paper in self.papers}
        self.ids = [paper["id"] for paper in self.papers]
        raw_by_id: dict[str, Counter[str]] = {}
        df: Counter[str] = Counter()
        for paper in self.papers:
            raw = _raw_features(paper)
            raw_by_id[paper["id"]] = raw
            for key in raw:
                df[key] += 1
        doc_count = len(self.papers)
        self.vectors: dict[str, dict[str, float]] = {}
        self.idf: dict[str, float] = {}
        for paper_id, raw in raw_by_id.items():
            vector: dict[str, float] = {}
            norm_squared = 0.0
            for key, raw_value in raw.items():
                tf = 1.0 + math.log(1.0 + raw_value)
                n_docs = df[key]
                idf = math.log((doc_count + 1.0) / (n_docs + 1.0)) + 1.0
                weight = tf * idf
                vector[key] = weight
                norm_squared += weight * weight
            norm = math.sqrt(norm_squared) or 1.0
            self.vectors[paper_id] = {key: weight / norm for key, weight in vector.items()}
            self.idf = {key: math.log((doc_count + 1.0) / (count + 1.0)) + 1.0 for key, count in df.items()}
        self.feature_count = len(df)

    def similarity(self, id_a: str, id_b: str) -> float:
        if id_a not in self.vectors or id_b not in self.vectors:
            return 0.0
        if id_a == id_b:
            return 1.0
        a, b = self.vectors[id_a], self.vectors[id_b]
        small, large = (a, b) if len(a) <= len(b) else (b, a)
        dot = 0.0
        for key, weight in small.items():
            other = large.get(key)
            if other is not None:
                dot += weight * other
        return max(0.0, min(1.0, dot))

    def recommend(self, ratings: dict[str, Any]) -> dict[str, Any]:
        clean: dict[str, int] = {}
        for paper_id, raw_rating in (ratings or {}).items():
            if paper_id not in self.vectors:
                continue
            try:
                rating = int(raw_rating)
            except (TypeError, ValueError):
                continue
            if isinstance(raw_rating, bool) or rating != raw_rating and str(rating) != str(raw_rating):
                continue
            if 1 <= rating <= 5:
                clean[paper_id] = rating

        active = [
            {"id": paper_id, "rating": rating, "weight": (rating - 3) / 2.0}
            for paper_id, rating in clean.items()
            if rating != 3
        ]
        has_signal = bool(active)
        scores: dict[str, dict[str, Any]] = {}
        for paper_id in self.ids:
            contributions = []
            for pref in active:
                if pref["id"] == paper_id:
                    continue
                sim = self.similarity(paper_id, pref["id"])
                contributions.append({
                    "paperId": pref["id"],
                    "rating": pref["rating"],
                    "weight": pref["weight"],
                    "similarity": sim,
                    "impact": pref["weight"] * sim,
                })
            abs_weight = sum(abs(item["weight"]) for item in contributions)
            raw_score = sum(item["impact"] for item in contributions)
            score = raw_score / abs_weight if abs_weight else 0.0
            match = max(0, min(100, round(50 + 50 * math.tanh(score * 14))))
            tone = "neutral"
            if has_signal and abs_weight:
                if score > 0.001:
                    tone = "positive"
                elif score < -0.001:
                    tone = "negative"
            positives = [item for item in contributions if item["impact"] > 0]
            negatives = [item for item in contributions if item["impact"] < 0]
            top_positive = max(positives, key=lambda item: item["impact"]) if positives else None
            top_negative = min(negatives, key=lambda item: item["impact"]) if negatives else None
            scores[paper_id] = {
                "id": paper_id,
                "score": score,
                "match": int(match),
                "tone": tone,
                "signal": abs_weight > 0,
                "topPositive": top_positive,
                "topNegative": top_negative,
            }

        rated_items = [{"id": paper_id, "rating": rating, "weight": (rating - 3) / 2.0}
                       for paper_id, rating in clean.items()]
        stats = {
            "total": len(self.papers),
            "rated": len(rated_items),
            "positive": sum(1 for item in rated_items if item["rating"] >= 4),
            "negative": sum(1 for item in rated_items if item["rating"] <= 2),
            "neutral": sum(1 for item in rated_items if item["rating"] == 3),
        }
        tag_weights: Counter[str] = Counter()
        for item in active:
            paper = self.by_id[item["id"]]
            for tag in paper.get("tags") or []:
                tag_weights[tag] += item["weight"]
        positive_tags = [tag for tag, weight in tag_weights.most_common() if weight > 0.01][:6]
        negative_tags = [tag for tag, weight in sorted(tag_weights.items(), key=lambda kv: kv[1]) if weight < -0.01][:4]
        return {
            "cleanRatings": clean,
            "hasSignal": has_signal,
            "scores": scores,
            "stats": stats,
            "positiveTags": positive_tags,
            "negativeTags": negative_tags,
            "featureCount": self.feature_count,
        }

    def collection_hints(self, ratings: dict[str, Any]) -> dict[str, Any]:
        """把数据库评分汇总为下一次采集可直接使用的偏好词表。"""
        result = self.recommend(ratings)
        active_tags: Counter[str] = Counter()
        journal_weights: Counter[str] = Counter()
        positive_papers = []
        negative_papers = []
        for paper_id, rating in result["cleanRatings"].items():
            weight = (rating - 3) / 2.0
            paper = self.by_id[paper_id]
            if weight > 0:
                positive_papers.append({
                    "id": paper_id,
                    "shortTitle": paper.get("shortTitle") or paper.get("title", "")[:40],
                    "rating": rating,
                    "tags": list(paper.get("tags") or []),
                })
            elif weight < 0:
                negative_papers.append({
                    "id": paper_id,
                    "shortTitle": paper.get("shortTitle") or paper.get("title", "")[:40],
                    "rating": rating,
                    "tags": list(paper.get("tags") or []),
                })
            if weight:
                for tag in paper.get("tags") or []:
                    active_tags[tag] += weight
                journal_weights[paper.get("journal", "")] += weight
        positive_terms = [
            {"term": tag, "weight": round(weight, 4), "kind": "tag"}
            for tag, weight in active_tags.most_common() if weight > 0.01
        ][:12]
        negative_terms = [
            {"term": tag, "weight": round(weight, 4), "kind": "tag"}
            for tag, weight in sorted(active_tags.items(), key=lambda kv: kv[1]) if weight < -0.01
        ][:8]
        favored_journals = [
            {"journal": journal, "weight": round(weight, 4)}
            for journal, weight in journal_weights.most_common() if weight > 0.01
        ]
        return {
            "hasSignal": result["hasSignal"],
            "stats": result["stats"],
            "positiveKeywords": [item["term"] for item in positive_terms],
            "negativeKeywords": [item["term"] for item in negative_terms],
            "keywordWeights": positive_terms + negative_terms,
            "favoredJournals": favored_journals,
            "positivePapers": positive_papers,
            "negativePapers": negative_papers,
            "ratingLabels": {str(key): value for key, value in RATING_LABELS.items()},
            "usage": (
                "在逐刊基础检索之外，用 positiveKeywords 组合扩展检索并优先核实相关候选；"
                "negativeKeywords 仅用于降低排序或避免重复推荐，不应直接排除期刊或作者。"
            ),
        }


def create_model(papers: Iterable[dict[str, Any]]) -> RecommendationModel:
    return RecommendationModel(papers)
