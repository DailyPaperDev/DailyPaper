"""可解释的本地多信号论文推荐（Python 标准库实现，无网络依赖）。

推荐管线参考内容社区的多路召回与重排思路，在本地纯逻辑中融合：
1. 内容主题相似（TF-IDF 余弦相似度 + 标签偏好）；
2. 期刊偏好；
3. 用户自定义关键词/描述匹配（仅在用户启用 AI 时才使用 AI 扩展词）；
4. 新鲜度；
5. 探索发现与多样性重排（避免重复期刊/主题造成信息茧房）；
6. 正向/负向评分反馈抑制。

每个候选都会返回面向用户的维度百分比与自然语言理由，不暴露内部特征权重。
"""

from __future__ import annotations

import datetime as dt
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

MAX_PROFILE_KEYWORDS = 20
MAX_KEYWORD_LENGTH = 40
MAX_DESCRIPTION_LENGTH = 1000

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

_CJK_RUN = re.compile(r"[㐀-鿿]+")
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
    _add_text_features(raw, " ".join(str(tag) for tag in tags), 2.5)
    for tag in tags:
        raw[f"tag:{normalize(tag)}"] += 4.8
    # AI-generated insights are display-only: skip them so on-demand generation
    # never changes recommendation scores, feature counts or list order.
    if not paper.get("methodGeneratedAt"):
        _add_text_features(raw, paper.get("method", ""), 1.65)
    if not paper.get("contributionGeneratedAt"):
        _add_text_features(raw, paper.get("contribution", ""), 1.2)
    _add_text_features(raw, paper.get("abstract", ""), 0.95)
    raw[f"journal:{normalize(paper.get('journal', ''))}"] += 0.55
    return raw


def clean_profile_keywords(values: Any) -> list[str]:
    """Normalize keyword input for matching (lenient for legacy/raw JSON)."""
    result: list[str] = []
    seen: set[str] = set()
    if not isinstance(values, (list, tuple)):
        return result
    for raw in values:
        if not isinstance(raw, str):
            continue
        text = " ".join(raw.split()).strip()
        if not text:
            continue
        key = normalize(text)
        if key in seen:
            continue
        seen.add(key)
        result.append(text[:MAX_KEYWORD_LENGTH])
        if len(result) >= MAX_PROFILE_KEYWORDS:
            break
    return result


def _profile_view(profile: dict[str, Any] | None) -> dict[str, Any]:
    source = profile if isinstance(profile, dict) else {}
    keywords = clean_profile_keywords(source.get("keywords"))
    description = str(source.get("description") or "").strip()
    ai_enabled = bool(source.get("aiEnabled"))
    ai_keywords = clean_profile_keywords(source.get("aiKeywords")) if ai_enabled else []
    return {
        "keywords": keywords,
        "description": description,
        "aiEnabled": ai_enabled,
        "aiKeywords": ai_keywords,
        "hasIntent": bool(keywords or description or ai_keywords),
    }


def _display_name(paper: dict[str, Any] | None, limit: int = 28) -> str:
    if not paper:
        return "已评论文"
    text = str(paper.get("shortTitle") or paper.get("title") or "已评论文").strip()
    if len(text) > limit:
        return text[:limit - 1].rstrip() + "…"
    return text


def _parse_date(value: Any) -> dt.date | None:
    text = str(value or "").strip()
    if not text:
        return None
    try:
        return dt.date.fromisoformat(text[:10])
    except ValueError:
        if re.fullmatch(r"\d{4}", text):
            return dt.date(int(text), 1, 1)
        return None


def _clean_ratings(ratings: dict[str, Any] | None, known_ids: Iterable[str]) -> dict[str, int]:
    known = set(known_ids)
    clean: dict[str, int] = {}
    for paper_id, raw_rating in (ratings or {}).items():
        if paper_id not in known or isinstance(raw_rating, bool):
            continue
        try:
            rating = int(raw_rating)
        except (TypeError, ValueError):
            continue
        if rating != raw_rating and str(rating) != str(raw_rating):
            continue
        if 1 <= rating <= 5:
            clean[paper_id] = rating
    return clean


class RecommendationModel:
    """多信号、可解释、可复现的本地内容推荐模型。"""

    def __init__(self, papers: Iterable[dict[str, Any]]) -> None:
        self.papers = list(papers)
        self.by_id = {paper["id"]: paper for paper in self.papers}
        self.ids = [paper["id"] for paper in self.papers]
        self.order = {paper_id: index for index, paper_id in enumerate(self.ids)}
        raw_by_id: dict[str, Counter[str]] = {}
        df: Counter[str] = Counter()
        for paper in self.papers:
            raw = _raw_features(paper)
            raw_by_id[paper["id"]] = raw
            for key in raw:
                df[key] += 1
        doc_count = len(self.papers)
        self.vectors: dict[str, dict[str, float]] = {}
        self.paper_features: dict[str, set[str]] = {}
        self.search_texts: dict[str, str] = {}
        self.tag_keys: dict[str, set[str]] = {}
        self.tag_names: dict[str, list[str]] = {}
        self.journal_paper_count: Counter[str] = Counter()
        self.idf: dict[str, float] = {
            key: math.log((doc_count + 1.0) / (count + 1.0)) + 1.0
            for key, count in df.items()
        }
        for paper in self.papers:
            raw = raw_by_id[paper["id"]]
            vector: dict[str, float] = {}
            norm_squared = 0.0
            for key, raw_value in raw.items():
                tf = 1.0 + math.log(1.0 + raw_value)
                weight = tf * self.idf[key]
                vector[key] = weight
                norm_squared += weight * weight
            norm = math.sqrt(norm_squared) or 1.0
            self.vectors[paper["id"]] = {key: weight / norm for key, weight in vector.items()}
            self.paper_features[paper["id"]] = set(raw)
            tags = [str(tag) for tag in (paper.get("tags") or []) if str(tag).strip()]
            self.tag_names[paper["id"]] = tags
            self.tag_keys[paper["id"]] = {normalize(tag) for tag in tags}
            self.journal_paper_count[str(paper.get("journal") or "")] += 1
            self.search_texts[paper["id"]] = normalize(" ".join([
                str(paper.get("title") or ""),
                " ".join(tags),
                str(paper.get("abstract") or ""),
                "" if paper.get("methodGeneratedAt") else str(paper.get("method") or ""),
                "" if paper.get("contributionGeneratedAt") else str(paper.get("contribution") or ""),
                str(paper.get("journal") or ""),
            ]))
        self.feature_count = len(df)
        self.freshness = self._build_freshness()

    def _build_freshness(self) -> dict[str, float]:
        dates: dict[str, dt.date | None] = {}
        valid: list[dt.date] = []
        for paper in self.papers:
            candidate = (
                _parse_date(paper.get("published"))
                or _parse_date(paper.get("collectedDate"))
                or _parse_date(paper.get("runDate"))
            )
            dates[paper["id"]] = candidate
            if candidate is not None:
                valid.append(candidate)
        latest = max(valid) if valid else None
        result: dict[str, float] = {}
        for paper_id, candidate in dates.items():
            if candidate is None or latest is None:
                result[paper_id] = 0.35
                continue
            age_days = max(0, (latest - candidate).days)
            result[paper_id] = max(0.05, min(1.0, math.exp(-age_days / 365.0)))
        return result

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

    def _intent_info(self, profile: dict[str, Any]) -> tuple[dict[str, dict[str, Any]], bool]:
        keywords = profile["keywords"]
        ai_keywords = profile["aiKeywords"]
        description = profile["description"]
        has_intent = bool(keywords or ai_keywords or description)
        desc_keys: set[str] = set()
        if description:
            desc_raw: Counter[str] = Counter()
            _add_text_features(desc_raw, description, 1.0)
            desc_keys = set(desc_raw)
        info: dict[str, dict[str, Any]] = {}
        for paper_id in self.ids:
            search = self.search_texts[paper_id]
            explicit_hits = [kw for kw in keywords if normalize(kw) in search]
            ai_hits = [kw for kw in ai_keywords if normalize(kw) in search]
            features = self.paper_features[paper_id]
            matched_desc = len(desc_keys & features) if desc_keys else 0
            desc_ratio = (matched_desc / len(desc_keys)) if desc_keys else 0.0
            desc_strength = min(1.0, desc_ratio * 1.2)
            components: list[tuple[float, float]] = []
            keyword_components: list[tuple[float, float]] = []
            if keywords:
                explicit_ratio = min(1.0, len(explicit_hits) / max(1, min(len(keywords), 2)))
                components.append((0.58, explicit_ratio))
                keyword_components.append((0.58, explicit_ratio))
            if ai_keywords:
                ai_ratio = min(1.0, len(ai_hits) / max(1, min(len(ai_keywords), 2))) * 0.9
                components.append((0.27, ai_ratio))
                keyword_components.append((0.27, ai_ratio))
            if description:
                components.append((0.15, desc_strength))
            if components:
                total_weight = sum(weight for weight, _ in components)
                strength = sum(weight * value for weight, value in components) / total_weight
            else:
                strength = 0.0
            if keyword_components:
                keyword_weight = sum(weight for weight, _ in keyword_components)
                keyword_strength = sum(weight * value for weight, value in keyword_components) / keyword_weight
            else:
                keyword_strength = 0.0
            label = "关键词匹配"
            if not keywords and ai_keywords:
                label = "AI 方向匹配"
            info[paper_id] = {
                "strength": max(0.0, min(1.0, strength)),
                "keywordStrength": max(0.0, min(1.0, keyword_strength)),
                "descriptionStrength": max(0.0, min(1.0, desc_strength)),
                "explicitHits": explicit_hits,
                "aiHits": ai_hits,
                "descriptionRatio": desc_ratio,
                "hasIntent": has_intent,
                "label": label,
            }
        return info, has_intent

    def recommend(self, ratings: dict[str, Any], profile: dict[str, Any] | None = None) -> dict[str, Any]:
        clean = _clean_ratings(ratings, self.ids)
        profile_view = _profile_view(profile)
        active = [
            {"id": paper_id, "rating": rating, "weight": (rating - 3) / 2.0}
            for paper_id, rating in clean.items()
            if rating != 3
        ]
        has_rating = bool(active)

        rated_items = [
            {"id": paper_id, "rating": rating, "weight": (rating - 3) / 2.0}
            for paper_id, rating in clean.items()
        ]
        stats = {
            "total": len(self.papers),
            "rated": len(rated_items),
            "positive": sum(1 for item in rated_items if item["rating"] >= 4),
            "negative": sum(1 for item in rated_items if item["rating"] <= 2),
            "neutral": sum(1 for item in rated_items if item["rating"] == 3),
        }
        tag_weights_raw: Counter[str] = Counter()
        for item in active:
            for tag_key in self.tag_keys[item["id"]]:
                tag_weights_raw[tag_key] += item["weight"]
        positive_tags = [tag for tag, weight in tag_weights_raw.most_common() if weight > 0.01][:6]
        negative_tags = [
            tag for tag, weight in sorted(tag_weights_raw.items(), key=lambda kv: kv[1]) if weight < -0.01
        ][:4]
        # Map normalized tag keys back to readable tag names.
        readable_tag: dict[str, str] = {}
        for paper_id in self.ids:
            for raw_tag in self.tag_names[paper_id]:
                readable_tag.setdefault(normalize(raw_tag), raw_tag)
        positive_tags = [readable_tag.get(tag, tag) for tag in positive_tags]
        negative_tags = [readable_tag.get(tag, tag) for tag in negative_tags]

        intent_info, has_intent = self._intent_info(profile_view)
        if not has_rating and not has_intent:
            scores = {
                paper_id: {
                    "id": paper_id,
                    "score": 0.0,
                    "match": 50,
                    "tone": "neutral",
                    "signal": False,
                    "dimensions": [],
                    "reasons": [],
                    "reason": "",
                    "topPositive": None,
                    "topNegative": None,
                }
                for paper_id in self.ids
            }
            return {
                "cleanRatings": clean,
                "hasSignal": False,
                "scores": scores,
                "stats": stats,
                "positiveTags": positive_tags,
                "negativeTags": negative_tags,
                "featureCount": self.feature_count,
                "signals": {"ratings": False, "intent": False, "ai": False},
            }

        # ---------- Rating-driven signals ----------
        tag_norm: dict[str, float] = {}
        max_abs_tag = max((abs(value) for value in tag_weights_raw.values()), default=0.0)
        if max_abs_tag:
            tag_norm = {tag: weight / max_abs_tag for tag, weight in tag_weights_raw.items()}
        journal_weight: Counter[str] = Counter()
        journal_rated: Counter[str] = Counter()
        tag_rated: Counter[str] = Counter()
        for paper_id in clean:
            paper = self.by_id[paper_id]
            journal = str(paper.get("journal") or "")
            journal_rated[journal] += 1
            for tag_key in self.tag_keys[paper_id]:
                tag_rated[tag_key] += 1
        for item in active:
            journal = str(self.by_id[item["id"]].get("journal") or "")
            journal_weight[journal] += item["weight"]

        contributions_by_id: dict[str, list[dict[str, Any]]] = {}
        abs_weight_total = sum(abs(item["weight"]) for item in active)
        for paper_id in self.ids:
            contributions: list[dict[str, Any]] = []
            if active:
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
            contributions_by_id[paper_id] = contributions

        total_papers = max(1, len(self.papers))
        base_scores: dict[str, float] = {}
        raw_values: dict[str, dict[str, Any]] = {}
        for paper_id in self.ids:
            paper = self.by_id[paper_id]
            contributions = contributions_by_id[paper_id]
            abs_weight = sum(abs(item["weight"]) for item in contributions) if has_rating else 0.0
            raw_content = sum(item["impact"] for item in contributions) if contributions else 0.0
            content_score = raw_content / abs_weight if abs_weight else 0.0
            if not has_rating:
                content_score = 0.0
            positives = [item for item in contributions if item["impact"] > 0]
            negatives = [item for item in contributions if item["impact"] < 0]
            top_positive = max(positives, key=lambda item: item["impact"]) if positives else None
            top_negative = min(negatives, key=lambda item: item["impact"]) if negatives else None
            top_positive_public = (
                {"paperId": top_positive["paperId"], "rating": top_positive["rating"]}
                if top_positive else None
            )
            top_negative_public = (
                {"paperId": top_negative["paperId"], "rating": top_negative["rating"]}
                if top_negative else None
            )

            tag_keys = self.tag_keys[paper_id]
            tag_score = (
                sum(tag_norm.get(tag_key, 0.0) for tag_key in tag_keys) / len(tag_keys)
                if tag_keys and has_rating else 0.0
            )
            topic_score = 0.72 * content_score + 0.28 * tag_score if has_rating else 0.0
            journal = str(paper.get("journal") or "")
            journal_score = (
                journal_weight.get(journal, 0.0) / (journal_rated.get(journal, 0) + 1.2)
                if has_rating else 0.0
            )

            intent = intent_info[paper_id]
            intent_strength = intent["strength"] if has_intent else 0.0
            freshness = self.freshness.get(paper_id, 0.35)

            # Exploration: under-represented journals/tags in reading history + corpus rarity.
            journal_share = self.journal_paper_count.get(journal, 0) / total_papers
            rarity = max(0.0, min(1.0, 1.0 - journal_share))
            j_seen = journal_rated.get(journal, 0)
            journal_novelty = 0.75 * (1.0 / (1.0 + 0.9 * j_seen)) + 0.25 * rarity
            if tag_keys:
                tag_novelty = sum(1.0 / (1.0 + 0.65 * tag_rated.get(tag_key, 0)) for tag_key in tag_keys) / len(tag_keys)
            else:
                tag_novelty = 0.5
            explore = max(0.0, min(1.0, 0.6 * journal_novelty + 0.4 * tag_novelty))

            if has_rating and has_intent:
                core = 0.46 * topic_score + 0.16 * journal_score + 0.36 * intent_strength
            elif has_rating:
                core = 0.68 * topic_score + 0.22 * journal_score
            else:
                core = 0.88 * intent_strength
            base = core + 0.06 * (freshness - 0.5) + 0.05 * (explore - 0.5)
            base_scores[paper_id] = base
            raw_values[paper_id] = {
                "topic": topic_score,
                "journal": journal,
                "journalScore": journal_score,
                "content": content_score,
                "tag": tag_score,
                "intent": intent_strength,
                "intentInfo": intent,
                "freshness": freshness,
                "explore": explore,
                "core": core,
                "topPositive": top_positive_public,
                "topNegative": top_negative_public,
                "journalRated": j_seen,
                "journalShare": journal_share,
            }

        # ---------- Diversity reranking for the top candidate pool ----------
        ranked_ids = sorted(self.ids, key=lambda pid: (-base_scores[pid], self.order[pid]))
        top_pool = ranked_ids[:min(60, len(ranked_ids))]
        adjusted = dict(base_scores)
        for index, paper_id in enumerate(top_pool):
            peers = top_pool[max(0, index - 12):index]
            if not peers:
                continue
            current_journal = str(self.by_id[paper_id].get("journal") or "")
            same_journal = sum(
                1 for peer_id in peers
                if str(self.by_id[peer_id].get("journal") or "") == current_journal
            ) / len(peers)
            current_tags = self.tag_keys[paper_id]
            if current_tags:
                overlaps = []
                for peer_id in peers:
                    peer_tags = self.tag_keys[peer_id]
                    union = current_tags | peer_tags
                    overlaps.append(len(current_tags & peer_tags) / len(union) if union else 0.0)
                tag_overlap = sum(overlaps) / len(overlaps)
            else:
                tag_overlap = 0.0
            adjusted[paper_id] = base_scores[paper_id] - (0.055 * same_journal + 0.025 * tag_overlap)

        has_signal = has_rating or has_intent
        scores: dict[str, dict[str, Any]] = {}
        for paper_id in self.ids:
            paper = self.by_id[paper_id]
            values = raw_values[paper_id]
            final_score = adjusted[paper_id]
            core = values["core"]
            if core > 0.03:
                tone = "positive"
            elif core < -0.03:
                tone = "negative"
            else:
                tone = "neutral"
            intent = values["intentInfo"]
            signal = has_rating or values["intent"] > 0.0
            match = int(max(0, min(100, round(50 + 50 * math.tanh(final_score * 2.2)))))
            dimensions, reasons = self._explain(
                paper_id, values, profile_view, tone, has_rating, has_intent,
            )
            scores[paper_id] = {
                "id": paper_id,
                "score": final_score,
                "match": match,
                "tone": tone,
                "signal": signal,
                "dimensions": dimensions,
                "reasons": reasons,
                "reason": "；".join(reasons),
                "topPositive": values["topPositive"],
                "topNegative": values["topNegative"],
            }

        return {
            "cleanRatings": clean,
            "hasSignal": has_signal,
            "scores": scores,
            "stats": stats,
            "positiveTags": positive_tags,
            "negativeTags": negative_tags,
            "featureCount": self.feature_count,
            "signals": {
                "ratings": has_rating,
                "intent": has_intent,
                "ai": bool(profile_view["aiEnabled"] and profile_view["aiKeywords"]),
            },
        }

    def _explain(
        self,
        paper_id: str,
        values: dict[str, Any],
        profile: dict[str, Any],
        tone: str,
        has_rating: bool,
        has_intent: bool,
    ) -> tuple[list[dict[str, Any]], list[str]]:
        paper = self.by_id[paper_id]
        journal = values["journal"]
        intent = values["intentInfo"]
        intent_strength = values["intent"]
        topic = values["topic"]
        journal_score = values["journalScore"]
        freshness = values["freshness"]
        explore = values["explore"]
        dimensions: list[dict[str, Any]] = []

        if has_intent and (profile["keywords"] or profile["aiKeywords"]):
            if intent["explicitHits"]:
                note = "命中：" + "、".join(intent["explicitHits"][:3])
            elif intent["aiHits"]:
                note = "AI 扩展：" + "、".join(intent["aiHits"][:3])
            else:
                note = "未命中已填写的关键词"
            keyword_strength = intent["keywordStrength"]
            dimensions.append({
                "key": "keyword",
                "label": intent["label"],
                "percent": round(keyword_strength * 100),
                "tone": "positive" if keyword_strength > 0.08 else "neutral",
                "note": note,
            })
        if has_intent and profile["description"]:
            desc_strength = intent["descriptionStrength"]
            desc_hit = intent["descriptionRatio"] >= 0.12
            dimensions.append({
                "key": "description",
                "label": "描述匹配",
                "percent": round(desc_strength * 100),
                "tone": "positive" if desc_hit else "neutral",
                "note": "与你的描述方向相符" if desc_hit else "尚未命中描述关键词",
            })

        if has_rating:
            if topic > 0.025:
                topic_tone, topic_label = "positive", "主题相近"
                if values["topPositive"]:
                    source = self.by_id.get(values["topPositive"]["paperId"])
                    topic_note = f"与《{_display_name(source)}》方向相近"
                else:
                    topic_note = "与你的正向评分主题接近"
            elif topic < -0.025:
                topic_tone, topic_label = "negative", "方向偏离"
                if values["topNegative"]:
                    source = self.by_id.get(values["topNegative"]["paperId"])
                    topic_note = f"与低分论文《{_display_name(source)}》方向接近"
                else:
                    topic_note = "与你的低分论文方向接近"
            else:
                topic_tone, topic_label, topic_note = "neutral", "主题相近", "暂无明确主题倾向"
            dimensions.append({
                "key": "topic",
                "label": topic_label,
                "percent": round(min(1.0, abs(topic)) * 100),
                "tone": topic_tone,
                "note": topic_note,
            })

            if journal_score > 0.025:
                dim_tone, dim_label = "positive", "期刊偏好"
                journal_note = f"你更认可《{journal}》的论文"
            elif journal_score < -0.025:
                dim_tone, dim_label = "negative", "期刊偏低"
                journal_note = f"你对《{journal}》的论文评分较低"
            else:
                dim_tone, dim_label = "neutral", "期刊偏好"
                journal_note = f"《{journal}》尚无明确偏好"
            dimensions.append({
                "key": "journal",
                "label": dim_label,
                "percent": round(min(1.0, abs(journal_score)) * 100),
                "tone": dim_tone,
                "note": journal_note,
            })

        fresh_percent = round(freshness * 100)
        dimensions.append({
            "key": "freshness",
            "label": "新鲜度",
            "percent": fresh_percent,
            "tone": "positive" if freshness >= 0.7 else "neutral",
            "note": "近期发表" if freshness >= 0.7 else "发表时间较早",
        })

        if values["journalRated"] == 0:
            explore_note = f"你较少阅读《{journal}》"
        elif explore >= 0.62:
            explore_note = "换一个角度拓展阅读范围"
        else:
            explore_note = "保持阅读多样性"
        dimensions.append({
            "key": "explore",
            "label": "探索发现",
            "percent": round(explore * 100),
            "tone": "explore",
            "note": explore_note,
        })

        candidates: list[tuple[float, str]] = []
        if intent["explicitHits"]:
            candidates.append((
                0.74 + 0.2 * intent_strength,
                "命中关键词：" + "、".join(intent["explicitHits"][:3]),
            ))
        if intent["aiHits"]:
            candidates.append((
                0.66 + 0.16 * intent_strength,
                "AI 扩展匹配：" + "、".join(intent["aiHits"][:3]),
            ))
        if intent["descriptionRatio"] >= 0.14:
            candidates.append((0.58 + 0.2 * min(1.0, intent["descriptionRatio"]), "符合你的描述方向"))

        if has_rating:
            if values["topPositive"] and topic > 0.02:
                source = self.by_id.get(values["topPositive"]["paperId"])
                candidates.append((
                    0.86 * min(1.0, topic) + 0.3,
                    f"与《{_display_name(source)}》方向相近",
                ))
            if values["topNegative"] and topic < -0.02:
                source = self.by_id.get(values["topNegative"]["paperId"])
                candidates.append((
                    0.86 * min(1.0, abs(topic)) + 0.3,
                    f"与《{_display_name(source)}》方向相近，但你给了低分",
                ))
            if journal_score > 0.025:
                candidates.append((0.44 + 0.2 * min(1.0, journal_score), f"偏好期刊《{journal}》"))
            elif journal_score < -0.025:
                candidates.append((0.44 + 0.2 * min(1.0, abs(journal_score)), f"较少认可期刊《{journal}》"))

        if tone != "negative" and explore >= 0.62:
            if values["journalRated"] == 0:
                candidates.append((0.34 + 0.2 * explore, f"探索较少阅读的《{journal}》"))
            else:
                candidates.append((0.3 + 0.15 * explore, "拓展新的研究方向"))
        if freshness >= 0.78:
            candidates.append((0.25 + 0.15 * freshness, "较新发表"))

        candidates.sort(key=lambda item: -item[0])
        reasons: list[str] = []
        for _, text in candidates:
            if text not in reasons:
                reasons.append(text)
            if len(reasons) >= 2:
                break
        if not reasons:
            if tone == "negative":
                reasons.append("与低分论文方向接近")
            elif tone == "positive":
                reasons.append("综合偏好推荐")
        return dimensions, reasons

    def collection_hints(self, ratings: dict[str, Any], profile: dict[str, Any] | None = None) -> dict[str, Any]:
        """把数据库评分与自定义偏好汇总为下一次采集可直接使用的偏好词表。"""
        result = self.recommend(ratings, profile)
        profile_view = _profile_view(profile)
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
            "customKeywords": profile_view["keywords"],
            "customDescription": profile_view["description"],
            "aiKeywords": profile_view["aiKeywords"],
            "ratingLabels": {str(key): value for key, value in RATING_LABELS.items()},
            "usage": (
                "在逐刊基础检索之外，用 positiveKeywords 组合扩展检索并优先核实相关候选；"
                "negativeKeywords 仅用于降低排序或避免重复推荐，不应直接排除期刊或作者。"
            ),
        }


def create_model(papers: Iterable[dict[str, Any]]) -> RecommendationModel:
    return RecommendationModel(papers)
