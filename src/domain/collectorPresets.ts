import type { LocalizedLabel } from "./collectorCategories";
import { localizedLabel } from "./collectorCategories";

export interface CollectorPreset {
  readonly id: string;
  readonly field: CollectorPresetFieldId;
  readonly name: LocalizedLabel;
  readonly journals: readonly string[];
  readonly arxiv?: readonly string[];
  readonly biorxiv?: readonly string[];
}

export type CollectorPresetFieldId =
  | "life-sciences"
  | "physics"
  | "mathematics"
  | "computer-ai"
  | "chemistry"
  | "engineering"
  | "economics-finance";

export interface CollectorPresetField {
  readonly id: CollectorPresetFieldId;
  readonly name: LocalizedLabel;
  readonly presets: readonly CollectorPreset[];
}

export interface CollectorPresetAvailability {
  readonly journals: readonly string[];
  readonly arxiv: readonly string[];
  readonly biorxiv: readonly string[];
}

export interface CollectorPresetSelection {
  readonly journals: readonly string[];
  readonly arxiv: readonly string[];
  readonly biorxiv: readonly string[];
}

export type CollectorPresetScope = "all" | "journals" | "categories";

const PRESET_FIELDS: readonly CollectorPresetField[] = [
  {
    id: "life-sciences",
    name: { zh: "生命科学", en: "Life Sciences" },
    presets: [
      {
        id: "molecular-cell",
        field: "life-sciences",
        name: { zh: "分子与细胞生物学", en: "Molecular & Cell Biology" },
        journals: [
          "Nature", "Science", "Cell", "Molecular Cell", "Nature Cell Biology",
          "Nature Structural & Molecular Biology", "Current Biology", "Developmental Cell",
          "The EMBO Journal", "EMBO Reports", "Genes & Development", "eLife", "Cell Research",
          "Protein & Cell", "Cell Reports", "iScience", "Development", "PLOS Biology",
          "Biophysical Journal",
        ],
        arxiv: ["q-bio.BM", "q-bio.CB", "q-bio.SC", "q-bio.MN"],
        biorxiv: ["Molecular Biology", "Cell Biology", "Biochemistry", "Biophysics", "Developmental Biology"],
      },
      {
        id: "genetics-genomics",
        field: "life-sciences",
        name: { zh: "遗传与基因组学", en: "Genetics & Genomics" },
        journals: [
          "Nature Genetics", "Genome Biology", "Genome Research", "Nucleic Acids Research",
          "Cell Genomics", "Genes & Development", "Molecular Biology and Evolution", "GigaScience",
          "DNA Research", "NAR Genomics and Bioinformatics", "Genomics, Proteomics & Bioinformatics",
          "Trends in Genetics", "Annual Review of Genetics", "Annual Review of Genomics and Human Genetics",
          "eLife", "Plant Cell", "Molecular Plant", "Genetics",
        ],
        arxiv: ["q-bio.GN", "q-bio.PE", "q-bio.QM"],
        biorxiv: ["Genetics", "Genomics", "Bioinformatics", "Evolutionary Biology", "Molecular Biology"],
      },
      {
        id: "bioinformatics",
        field: "life-sciences",
        name: { zh: "生物信息与计算生物学", en: "Bioinformatics & Computational Biology" },
        journals: [
          "Nature Methods", "Nature Biotechnology", "Nature Computational Science",
          "Nature Machine Intelligence", "Bioinformatics", "Genome Biology", "Genome Research",
          "Nucleic Acids Research", "Bioinformatics Advances", "Briefings in Bioinformatics",
          "PLOS Computational Biology", "BMC Bioinformatics", "Cell Systems", "Cell Reports Methods",
          "GigaScience", "NAR Genomics and Bioinformatics",
          "Computational and Structural Biotechnology Journal", "Genomics, Proteomics & Bioinformatics",
        ],
        arxiv: ["q-bio.GN", "q-bio.QM", "q-bio.BM", "cs.LG", "stat.ML"],
        biorxiv: ["Bioinformatics", "Genomics", "Systems Biology", "Synthetic Biology"],
      },
      {
        id: "microbiology",
        field: "life-sciences",
        name: { zh: "微生物学", en: "Microbiology" },
        journals: [
          "Nature Microbiology", "Nature Reviews Microbiology", "Microbiome", "The ISME Journal",
          "Cell Host & Microbe", "mBio", "Immunity", "Nature Communications", "Science Advances",
          "Proceedings of the National Academy of Sciences", "eLife",
        ],
        arxiv: ["q-bio.QM", "q-bio.GN", "q-bio.MN"],
        biorxiv: ["Microbiology", "Immunology", "Bioinformatics", "Molecular Biology", "Genetics"],
      },
      {
        id: "plant-science",
        field: "life-sciences",
        name: { zh: "植物科学", en: "Plant Science" },
        journals: [
          "Nature Plants", "Plant Cell", "Molecular Plant", "Plant Phenomics",
          "The Plant Phenome Journal", "Plant Methods", "Journal of Experimental Botany",
          "Frontiers in Plant Science", "Plant Physiology", "New Phytologist",
          "Annual Review of Plant Biology", "Nature Communications", "eLife",
        ],
        arxiv: ["q-bio.GN", "q-bio.PE", "q-bio.QM"],
        biorxiv: ["Plant Biology", "Genomics", "Genetics", "Molecular Biology", "Evolutionary Biology", "Ecology"],
      },
      {
        id: "zoology-ecology",
        field: "life-sciences",
        name: { zh: "动物与生态学", en: "Zoology & Ecology" },
        journals: [
          "Nature Ecology & Evolution", "Current Biology", "Journal of Animal Ecology", "Animal Behaviour",
          "Molecular Ecology", "Ecology Letters", "Systematic Biology", "Molecular Biology and Evolution",
          "Nature", "Science", "Proceedings of the National Academy of Sciences", "eLife",
        ],
        arxiv: ["q-bio.PE", "q-bio.NC", "q-bio.OT"],
        biorxiv: ["Zoology", "Animal Behavior and Cognition", "Ecology", "Evolutionary Biology", "Developmental Biology", "Physiology"],
      },
      {
        id: "neuroscience",
        field: "life-sciences",
        name: { zh: "神经科学", en: "Neuroscience" },
        journals: [
          "Nature Neuroscience", "Neuron", "Journal of Neuroscience", "Current Biology", "Cell Reports",
          "Nature Communications", "Science Advances", "Proceedings of the National Academy of Sciences", "eLife",
        ],
        arxiv: ["q-bio.NC", "q-bio.QM", "cs.LG"],
        biorxiv: ["Neuroscience", "Animal Behavior and Cognition", "Physiology", "Molecular Biology", "Cell Biology"],
      },
      {
        id: "cancer-immunology",
        field: "life-sciences",
        name: { zh: "肿瘤与免疫学", en: "Cancer & Immunology" },
        journals: [
          "Cancer Cell", "Nature Medicine", "Nature Immunology", "Immunity", "Science Immunology",
          "Cell", "Nature", "Nature Communications", "Cell Discovery", "Cell Research", "iScience",
          "Science Translational Medicine", "eLife",
        ],
        arxiv: ["q-bio.CB", "q-bio.GN", "q-bio.QM"],
        biorxiv: ["Cancer Biology", "Immunology", "Cell Biology", "Molecular Biology", "Genetics", "Genomics", "Pathology"],
      },
    ],
  },
  {
    id: "physics",
    name: { zh: "物理学", en: "Physics" },
    presets: [
      {
        id: "mechanics",
        field: "physics",
        name: { zh: "力学", en: "Mechanics" },
        journals: [
          "Journal of Fluid Mechanics", "Physics of Fluids", "Journal of the Mechanics and Physics of Solids",
          "Physical Review E", "Physical Review Letters", "New Journal of Physics", "Nature Physics",
          "Physics Reports", "Applied Physics Letters", "Journal of Applied Physics", "Proceedings of the National Academy of Sciences",
        ],
        arxiv: ["physics.class-ph", "physics.flu-dyn", "nlin.CD", "nlin.AO", "physics.comp-ph"],
      },
      {
        id: "electromagnetism-optics",
        field: "physics",
        name: { zh: "电磁学与光学", en: "Electromagnetism & Optics" },
        journals: [
          "Physical Review Letters", "Physical Review X", "Optica", "Optics Express", "Nature Photonics",
          "Applied Physics Letters", "New Journal of Physics", "Physical Review E", "Nature Communications", "Science Advances",
        ],
        arxiv: ["physics.class-ph", "physics.optics", "quant-ph", "eess.SP", "physics.app-ph"],
      },
      {
        id: "condensed-matter",
        field: "physics",
        name: { zh: "凝聚态物理", en: "Condensed Matter Physics" },
        journals: [
          "Physical Review Letters", "Physical Review B", "Physical Review X", "Reviews of Modern Physics",
          "Nature Physics", "Nature Materials", "Nature Nanotechnology", "Advanced Materials",
          "Nature Communications", "Science",
        ],
        arxiv: [
          "cond-mat.dis-nn", "cond-mat.mes-hall", "cond-mat.mtrl-sci", "cond-mat.other",
          "cond-mat.quant-gas", "cond-mat.soft", "cond-mat.stat-mech", "cond-mat.str-el", "cond-mat.supr-con",
        ],
      },
      {
        id: "astrophysics",
        field: "physics",
        name: { zh: "天体物理与宇宙学", en: "Astrophysics & Cosmology" },
        journals: [
          "The Astrophysical Journal", "Astronomy & Astrophysics", "Monthly Notices of the Royal Astronomical Society",
          "Physical Review D", "Physical Review Letters", "Nature", "Science", "Nature Physics",
          "Classical and Quantum Gravity", "Reviews of Modern Physics",
        ],
        arxiv: [
          "astro-ph.CO", "astro-ph.EP", "astro-ph.GA", "astro-ph.HE", "astro-ph.IM", "astro-ph.SR",
          "gr-qc", "hep-th", "hep-ph",
        ],
      },
      {
        id: "quantum-hep",
        field: "physics",
        name: { zh: "量子与高能物理", en: "Quantum & High Energy Physics" },
        journals: [
          "Physical Review Letters", "Physical Review D", "Physical Review X", "Reviews of Modern Physics",
          "Journal of High Energy Physics", "Physics Reports", "Nature Physics", "Classical and Quantum Gravity",
          "Nature Communications",
        ],
        arxiv: ["quant-ph", "hep-th", "hep-ph", "hep-ex", "hep-lat", "gr-qc", "nucl-th", "nucl-ex", "physics.ins-det"],
      },
      {
        id: "plasma-applied",
        field: "physics",
        name: { zh: "等离子体与应用物理", en: "Plasma & Applied Physics" },
        journals: [
          "Plasma Physics and Controlled Fusion", "Physics of Plasmas", "Applied Physics Letters",
          "Journal of Applied Physics", "Reviews of Modern Physics", "Physics Reports", "Physical Review E",
          "Physical Review X", "Nature Physics", "Nature Energy",
        ],
        arxiv: [
          "physics.plasm-ph", "physics.acc-ph", "physics.app-ph", "physics.comp-ph", "physics.ins-det",
          "physics.space-ph", "physics.med-ph", "physics.atom-ph", "physics.chem-ph", "physics.bio-ph",
        ],
      },
    ],
  },
  {
    id: "mathematics",
    name: { zh: "数学", en: "Mathematics" },
    presets: [
      {
        id: "algebra-geometry",
        field: "mathematics",
        name: { zh: "代数与几何", en: "Algebra & Geometry" },
        journals: [
          "Annals of Mathematics", "Journal of the American Mathematical Society", "Inventiones Mathematicae",
          "Duke Mathematical Journal", "Journal of Differential Geometry", "Advances in Mathematics",
          "Journal of Algebra", "Communications in Mathematical Physics", "Journal of Number Theory",
          "Nature Communications", "Science Advances", "Proceedings of the National Academy of Sciences",
        ],
        arxiv: [
          "math.AG", "math.AT", "math.AC", "math.CT", "math.DG", "math.GR", "math.GT", "math.KT",
          "math.MG", "math.NT", "math.OA", "math.QA", "math.RA", "math.RT", "math.SG",
        ],
      },
      {
        id: "analysis-pde",
        field: "mathematics",
        name: { zh: "分析与偏微分方程", en: "Analysis & PDE" },
        journals: [
          "Annals of Mathematics", "Advances in Mathematics", "Journal of Differential Geometry",
          "Communications in Mathematical Physics", "SIAM Journal on Applied Mathematics",
          "SIAM Journal on Numerical Analysis", "Duke Mathematical Journal", "Inventiones Mathematicae",
          "Nature Communications",
        ],
        arxiv: ["math.AP", "math.CA", "math.CV", "math.DG", "math.DS", "math.FA", "math.SP", "math.NA", "math.MP", "math-ph"],
      },
      {
        id: "probability-statistics",
        field: "mathematics",
        name: { zh: "概率与统计", en: "Probability & Statistics" },
        journals: [
          "Annals of Probability", "Annals of Statistics", "Journal of the Royal Statistical Society Series B",
          "Biometrika", "Nature Methods", "Nature Computational Science", "Proceedings of the National Academy of Sciences",
          "Science Advances",
        ],
        arxiv: ["math.PR", "math.ST", "stat.AP", "stat.CO", "stat.ME", "stat.ML", "stat.OT", "stat.TH"],
      },
      {
        id: "applied-math-combinatorics",
        field: "mathematics",
        name: { zh: "应用数学与组合", en: "Applied Mathematics & Combinatorics" },
        journals: [
          "SIAM Journal on Applied Mathematics", "SIAM Journal on Numerical Analysis", "Annals of Statistics",
          "Proceedings of the National Academy of Sciences", "Nature Computational Science", "eLife",
          "Bioinformatics", "Genomics, Proteomics & Bioinformatics",
        ],
        arxiv: ["math.CO", "math.DS", "math.OC", "math.NA", "math.LO", "math.GM", "math.HO", "cs.DM", "cs.DS"],
      },
    ],
  },
  {
    id: "computer-ai",
    name: { zh: "计算机与人工智能", en: "Computer Science & AI" },
    presets: [
      {
        id: "machine-learning",
        field: "computer-ai",
        name: { zh: "机器学习与人工智能", en: "Machine Learning & AI" },
        journals: [
          "Nature Machine Intelligence", "Nature Computational Science", "Journal of Machine Learning Research",
          "IEEE Transactions on Pattern Analysis and Machine Intelligence", "Artificial Intelligence",
          "Journal of Artificial Intelligence Research", "IEEE Transactions on Neural Networks and Learning Systems",
          "Pattern Recognition", "Nature Communications", "Science Advances", "Bioinformatics",
        ],
        arxiv: ["cs.LG", "cs.AI", "stat.ML", "cs.NE", "cs.CV", "cs.CL", "cs.RO"],
      },
      {
        id: "computer-vision",
        field: "computer-ai",
        name: { zh: "计算机视觉与图形学", en: "Computer Vision & Graphics" },
        journals: [
          "IEEE Transactions on Pattern Analysis and Machine Intelligence", "International Journal of Computer Vision",
          "ACM Transactions on Graphics", "Pattern Recognition", "Nature Machine Intelligence",
          "Nature Communications", "Science Robotics",
        ],
        arxiv: ["cs.CV", "cs.GR", "cs.MM", "eess.IV", "cs.RO"],
      },
      {
        id: "nlp-speech",
        field: "computer-ai",
        name: { zh: "自然语言处理与语音", en: "NLP & Speech" },
        journals: [
          "Nature Machine Intelligence", "Journal of Machine Learning Research",
          "IEEE Transactions on Pattern Analysis and Machine Intelligence", "Artificial Intelligence",
          "Journal of Artificial Intelligence Research", "Nature Communications",
        ],
        arxiv: ["cs.CL", "cs.SD", "eess.AS", "cs.AI", "cs.LG"],
      },
      {
        id: "systems-software",
        field: "computer-ai",
        name: { zh: "系统、网络与软件", en: "Systems, Networks & Software" },
        journals: [
          "IEEE Transactions on Information Theory", "ACM Computing Surveys", "IEEE Transactions on Software Engineering",
          "Nature Communications", "Science Advances", "Proceedings of the National Academy of Sciences",
        ],
        arxiv: ["cs.DC", "cs.NI", "cs.OS", "cs.SE", "cs.PL", "cs.CR", "cs.DB", "cs.AR", "cs.PF", "cs.SY"],
      },
      {
        id: "robotics-control",
        field: "computer-ai",
        name: { zh: "机器人与控制", en: "Robotics & Control" },
        journals: [
          "Science Robotics", "IEEE Transactions on Robotics", "The International Journal of Robotics Research",
          "IEEE Robotics and Automation Letters", "Journal of Field Robotics", "Robotics and Autonomous Systems",
          "IEEE Transactions on Automatic Control", "Automatica", "IEEE Transactions on Signal Processing",
          "Nature Machine Intelligence", "Sensors",
        ],
        arxiv: ["cs.RO", "cs.SY", "eess.SY", "eess.SP", "cs.CV", "cs.AI"],
      },
    ],
  },
  {
    id: "chemistry",
    name: { zh: "化学", en: "Chemistry" },
    presets: [
      {
        id: "organic-bio-chem",
        field: "chemistry",
        name: { zh: "有机与生物化学", en: "Organic & Biological Chemistry" },
        journals: [
          "Journal of the American Chemical Society", "Angewandte Chemie International Edition", "Chemical Science",
          "Accounts of Chemical Research", "Nature Chemical Biology", "Nature Chemistry", "Chemical Reviews",
          "ACS Catalysis", "Nature Catalysis", "Nature Communications", "eLife",
        ],
        arxiv: ["q-bio.BM", "q-bio.MN", "physics.chem-ph"],
        biorxiv: ["Biochemistry", "Molecular Biology", "Synthetic Biology", "Biophysics"],
      },
      {
        id: "physical-chem",
        field: "chemistry",
        name: { zh: "物理化学", en: "Physical Chemistry" },
        journals: [
          "The Journal of Chemical Physics", "The Journal of Physical Chemistry Letters",
          "Physical Chemistry Chemical Physics", "Chemical Reviews", "Chemical Science",
          "Journal of the American Chemical Society", "Nature Chemistry", "Nature Catalysis",
          "Chemistry of Materials", "Reviews of Modern Physics",
        ],
        arxiv: ["physics.chem-ph", "physics.atm-clus", "physics.atom-ph", "cond-mat.mtrl-sci", "quant-ph", "physics.comp-ph"],
        biorxiv: ["Biophysics", "Biochemistry"],
      },
      {
        id: "materials-nano",
        field: "chemistry",
        name: { zh: "材料与纳米化学", en: "Materials & Nano Chemistry" },
        journals: [
          "Nature Materials", "Nature Nanotechnology", "Advanced Materials", "Chemistry of Materials",
          "ACS Catalysis", "Nature Catalysis", "Nature Chemistry", "Nature Energy", "Nature Sustainability",
          "Science", "Nature", "Physical Review B", "Applied Physics Letters",
        ],
        arxiv: ["cond-mat.mtrl-sci", "cond-mat.mes-hall", "cond-mat.soft", "physics.app-ph", "physics.chem-ph"],
        biorxiv: ["Bioengineering", "Biophysics", "Synthetic Biology"],
      },
    ],
  },
  {
    id: "engineering",
    name: { zh: "工程与技术", en: "Engineering & Technology" },
    presets: [
      {
        id: "electrical-signal",
        field: "engineering",
        name: { zh: "电气、信号与自动化", en: "Electrical, Signal & Automation" },
        journals: [
          "Proceedings of the IEEE", "IEEE Transactions on Automatic Control", "IEEE Transactions on Signal Processing",
          "Automatica", "Nature Electronics", "Nature Photonics", "Optics Express", "Optica",
          "Applied Physics Letters", "Nature Communications", "Sensors", "Remote Sensing",
        ],
        arxiv: ["eess.SP", "eess.SY", "eess.IV", "eess.AS", "physics.optics", "cs.SY"],
      },
      {
        id: "biomedical-engineering",
        field: "engineering",
        name: { zh: "生物医学工程", en: "Biomedical Engineering" },
        journals: [
          "Nature Biomedical Engineering", "Nature Biotechnology", "Nature Methods", "Nature Nanotechnology",
          "Nature Materials", "Advanced Materials", "Science Robotics", "Nature Communications",
          "Proceedings of the National Academy of Sciences", "Biophysical Journal",
        ],
        arxiv: ["physics.med-ph", "physics.bio-ph", "eess.IV", "q-bio.QM", "q-bio.TO", "cond-mat.soft"],
        biorxiv: ["Bioengineering", "Biophysics", "Synthetic Biology", "Bioinformatics", "Physiology"],
      },
      {
        id: "energy-sustainability",
        field: "engineering",
        name: { zh: "能源与可持续技术", en: "Energy & Sustainability" },
        journals: [
          "Nature Energy", "Nature Sustainability", "Nature Materials", "Nature Nanotechnology",
          "Nature Chemistry", "Nature Catalysis", "Advanced Materials", "Physical Review X",
          "Nature Physics", "Science", "Nature", "Proceedings of the National Academy of Sciences",
        ],
        arxiv: ["physics.app-ph", "cond-mat.mtrl-sci", "physics.chem-ph", "physics.plasm-ph", "physics.geo-ph", "physics.ao-ph"],
        biorxiv: ["Bioengineering", "Ecology", "Plant Biology"],
      },
    ],
  },
  {
    id: "economics-finance",
    name: { zh: "经济与金融", en: "Economics & Finance" },
    presets: [
      {
        id: "economics",
        field: "economics-finance",
        name: { zh: "经济学", en: "Economics" },
        journals: [
          "American Economic Review", "Quarterly Journal of Economics", "Journal of Political Economy",
          "Econometrica", "Management Science", "Nature", "Science",
          "Proceedings of the National Academy of Sciences",
        ],
        arxiv: ["econ.EM", "econ.GN", "econ.TH", "q-fin.EC", "stat.AP", "stat.ME"],
      },
      {
        id: "finance",
        field: "economics-finance",
        name: { zh: "金融学", en: "Finance" },
        journals: [
          "The Journal of Finance", "Review of Financial Studies", "Journal of Financial Economics",
          "Management Science", "Econometrica", "American Economic Review",
        ],
        arxiv: ["q-fin.CP", "q-fin.GN", "q-fin.MF", "q-fin.PM", "q-fin.PR", "q-fin.RM", "q-fin.ST", "q-fin.TR", "q-fin.EC"],
      },
    ],
  },
];

export const COLLECTOR_PRESET_FIELDS = PRESET_FIELDS;

export const COLLECTOR_PRESETS: readonly CollectorPreset[] = PRESET_FIELDS.flatMap((field) => field.presets);

export function presetName(preset: CollectorPreset, locale: string): string {
  return localizedLabel(preset.name, locale);
}

export function presetFieldName(field: CollectorPresetField, locale: string): string {
  return localizedLabel(field.name, locale);
}

function uniqueKnown(values: readonly string[] | undefined, available: readonly string[]): string[] {
  if (!values?.length) return [];
  const availableSet = new Set(available);
  const result: string[] = [];
  for (const value of values) {
    if (availableSet.has(value) && !result.includes(value)) result.push(value);
  }
  return result;
}

export function resolvePresetSelection(
  preset: CollectorPreset,
  availability: CollectorPresetAvailability,
): CollectorPresetSelection {
  return {
    journals: uniqueKnown(preset.journals, availability.journals),
    arxiv: uniqueKnown(preset.arxiv, availability.arxiv),
    biorxiv: uniqueKnown(preset.biorxiv, availability.biorxiv),
  };
}

export function resolvePresetSelections(
  presets: readonly CollectorPreset[],
  availability: CollectorPresetAvailability,
): CollectorPresetSelection {
  const journals: string[] = [];
  const arxiv: string[] = [];
  const biorxiv: string[] = [];
  const appendUnique = (target: string[], values: readonly string[]) => {
    for (const value of values) {
      if (!target.includes(value)) target.push(value);
    }
  };
  for (const preset of presets) {
    const resolved = resolvePresetSelection(preset, availability);
    appendUnique(journals, resolved.journals);
    appendUnique(arxiv, resolved.arxiv);
    appendUnique(biorxiv, resolved.biorxiv);
  }
  return { journals, arxiv, biorxiv };
}

function sameSelection(left: readonly string[], right: readonly string[]): boolean {
  if (left.length !== right.length) return false;
  const values = new Set(left);
  return right.every((item) => values.has(item));
}

export function activePresetId(
  selected: CollectorPresetSelection,
  availability: CollectorPresetAvailability,
  scope: CollectorPresetScope = "all",
): string | null {
  for (const preset of COLLECTOR_PRESETS) {
    const resolved = resolvePresetSelection(preset, availability);
    if (scope !== "categories" && resolved.journals.length === 0) continue;
    if (scope === "journals" && !sameSelection(resolved.journals, selected.journals)) continue;
    if (scope === "all" && !sameSelection(resolved.journals, selected.journals)) continue;
    if (scope === "categories") {
      const hasCategories = resolved.arxiv.length > 0 || resolved.biorxiv.length > 0;
      if (!hasCategories) continue;
    }
    if (scope !== "journals") {
      if (resolved.arxiv.length > 0 && !sameSelection(resolved.arxiv, selected.arxiv)) continue;
      if (resolved.biorxiv.length > 0 && !sameSelection(resolved.biorxiv, selected.biorxiv)) continue;
    }
    return preset.id;
  }
  return null;
}

export function fieldForPreset(presetId: string | null): CollectorPresetFieldId | null {
  if (!presetId) return null;
  return COLLECTOR_PRESETS.find((preset) => preset.id === presetId)?.field ?? null;
}
