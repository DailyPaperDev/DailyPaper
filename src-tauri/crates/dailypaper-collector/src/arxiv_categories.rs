//! Official arXiv subject categories available for targeted collection.

use crate::{category_selection::CollectorCategoryGroup, config::ConfigError};

pub const MAX_SELECTED_ARXIV_CATEGORIES: usize = 20;

pub const DEFAULT_ARXIV_CATEGORIES: [&str; 5] =
    ["q-bio.GN", "q-bio.QM", "q-bio.BM", "cs.LG", "stat.ML"];

struct CategoryGroup {
    id: &'static str,
    categories: &'static [&'static str],
}

const ARXIV_CATEGORY_GROUPS: &[CategoryGroup] = &[
    CategoryGroup {
        id: "cs",
        categories: &[
            "cs.AI", "cs.AR", "cs.CC", "cs.CE", "cs.CG", "cs.CL", "cs.CR", "cs.CV", "cs.CY",
            "cs.DB", "cs.DC", "cs.DL", "cs.DM", "cs.DS", "cs.ET", "cs.FL", "cs.GL", "cs.GR",
            "cs.GT", "cs.HC", "cs.IR", "cs.IT", "cs.LG", "cs.LO", "cs.MA", "cs.MM", "cs.MS",
            "cs.NA", "cs.NE", "cs.NI", "cs.OH", "cs.OS", "cs.PF", "cs.PL", "cs.RO", "cs.SC",
            "cs.SD", "cs.SE", "cs.SI", "cs.SY",
        ],
    },
    CategoryGroup {
        id: "eess",
        categories: &["eess.AS", "eess.IV", "eess.SP", "eess.SY"],
    },
    CategoryGroup {
        id: "stat",
        categories: &[
            "stat.AP", "stat.CO", "stat.ME", "stat.ML", "stat.OT", "stat.TH",
        ],
    },
    CategoryGroup {
        id: "q-bio",
        categories: &[
            "q-bio.BM", "q-bio.CB", "q-bio.GN", "q-bio.MN", "q-bio.NC", "q-bio.OT", "q-bio.PE",
            "q-bio.QM", "q-bio.SC", "q-bio.TO",
        ],
    },
    CategoryGroup {
        id: "q-fin",
        categories: &[
            "q-fin.CP", "q-fin.EC", "q-fin.GN", "q-fin.MF", "q-fin.PM", "q-fin.PR", "q-fin.RM",
            "q-fin.ST", "q-fin.TR",
        ],
    },
    CategoryGroup {
        id: "econ",
        categories: &["econ.EM", "econ.GN", "econ.TH"],
    },
    CategoryGroup {
        id: "math",
        categories: &[
            "math.AC", "math.AG", "math.AP", "math.AT", "math.CA", "math.CO", "math.CT", "math.CV",
            "math.DG", "math.DS", "math.FA", "math.GM", "math.GN", "math.GR", "math.GT", "math.HO",
            "math.IT", "math.KT", "math.LO", "math.MG", "math.MP", "math.NA", "math.NT", "math.OA",
            "math.OC", "math.PR", "math.QA", "math.RA", "math.RT", "math.SG", "math.SP", "math.ST",
        ],
    },
    CategoryGroup {
        id: "physics",
        categories: &[
            "astro-ph.CO",
            "astro-ph.EP",
            "astro-ph.GA",
            "astro-ph.HE",
            "astro-ph.IM",
            "astro-ph.SR",
            "cond-mat.dis-nn",
            "cond-mat.mes-hall",
            "cond-mat.mtrl-sci",
            "cond-mat.other",
            "cond-mat.quant-gas",
            "cond-mat.soft",
            "cond-mat.stat-mech",
            "cond-mat.str-el",
            "cond-mat.supr-con",
            "gr-qc",
            "hep-ex",
            "hep-lat",
            "hep-ph",
            "hep-th",
            "math-ph",
            "nlin.AO",
            "nlin.CD",
            "nlin.CG",
            "nlin.PS",
            "nlin.SI",
            "nucl-ex",
            "nucl-th",
            "physics.acc-ph",
            "physics.ao-ph",
            "physics.app-ph",
            "physics.atm-clus",
            "physics.atom-ph",
            "physics.bio-ph",
            "physics.chem-ph",
            "physics.class-ph",
            "physics.comp-ph",
            "physics.data-an",
            "physics.ed-ph",
            "physics.flu-dyn",
            "physics.gen-ph",
            "physics.geo-ph",
            "physics.hist-ph",
            "physics.ins-det",
            "physics.med-ph",
            "physics.optics",
            "physics.plasm-ph",
            "physics.pop-ph",
            "physics.soc-ph",
            "physics.space-ph",
            "quant-ph",
        ],
    },
];

pub use crate::category_selection::CollectorCategoryGroup as ArxivCategoryGroup;

pub fn all_arxiv_categories() -> Vec<String> {
    ARXIV_CATEGORY_GROUPS
        .iter()
        .flat_map(|group| group.categories.iter())
        .map(|category| (*category).to_owned())
        .collect()
}

pub fn default_arxiv_categories() -> Vec<String> {
    DEFAULT_ARXIV_CATEGORIES
        .iter()
        .map(|category| (*category).to_owned())
        .collect()
}

pub fn arxiv_category_groups() -> Vec<CollectorCategoryGroup> {
    ARXIV_CATEGORY_GROUPS
        .iter()
        .map(|group| CollectorCategoryGroup {
            id: group.id.to_owned(),
            categories: group
                .categories
                .iter()
                .map(|category| (*category).to_owned())
                .collect(),
        })
        .collect()
}

pub fn normalize_arxiv_categories(values: &[String]) -> Result<Vec<String>, ConfigError> {
    let mut normalized = Vec::new();
    for raw in values {
        let value = raw.trim();
        if value.is_empty() {
            continue;
        }
        let canonical = ARXIV_CATEGORY_GROUPS
            .iter()
            .flat_map(|group| group.categories.iter())
            .find(|category| category.eq_ignore_ascii_case(value))
            .copied()
            .ok_or_else(|| ConfigError(format!("未知 arXiv 分区：{value}")))?;
        if !normalized.iter().any(|existing| existing == canonical) {
            normalized.push(canonical.to_owned());
        }
    }
    if normalized.len() > MAX_SELECTED_ARXIV_CATEGORIES {
        return Err(ConfigError(format!(
            "arXiv 分区最多选择 {MAX_SELECTED_ARXIV_CATEGORIES} 个"
        )));
    }
    Ok(normalized)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_is_unique_and_defaults_are_known() {
        let available = all_arxiv_categories();
        let unique: std::collections::BTreeSet<_> = available.iter().collect();
        assert_eq!(unique.len(), available.len());
        assert_eq!(available.len(), 155);
        for category in DEFAULT_ARXIV_CATEGORIES {
            assert!(available.iter().any(|item| item == category));
        }
    }

    #[test]
    fn normalizes_known_categories_and_rejects_invalid_values() {
        let normalized = normalize_arxiv_categories(&[
            " cs.lg ".to_owned(),
            "q-bio.GN".to_owned(),
            "CS.LG".to_owned(),
        ])
        .unwrap();
        assert_eq!(normalized, vec!["cs.LG", "q-bio.GN"]);
        assert!(normalize_arxiv_categories(&["cs.UNKNOWN".to_owned()]).is_err());

        let too_many = all_arxiv_categories()
            .into_iter()
            .take(MAX_SELECTED_ARXIV_CATEGORIES + 1)
            .collect::<Vec<_>>();
        assert!(normalize_arxiv_categories(&too_many).is_err());
    }
}
