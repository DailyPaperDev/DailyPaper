/**
 * Journal Impact Factors from the 2026 Journal Citation Reports release.
 *
 * "2026 IF" is the 2025 Journal Impact Factor (JIF data year 2025, JCR release
 * year 2026), matching the name used in the Chinese UI. The list covers every
 * journal tracked by config/collector.json. Values were verified on 2026-12-28
 * against AILatest Journal's public skill search (metrics.if_year=2025,
 * jcr.release_year=2026) and the Agents365-ai/journal-if data table for
 * journals not returned by AILatest; overlapping values matched exactly.
 *
 * eLife has no verified 2025 JIF in JCR 2026 (ESCI), so its value is null and
 * the UI shows N/A instead of the stale 2023 value. Journals added to the
 * collector presets after this verification pass use source "unverified" with
 * a null value until their metrics are checked; no values are fabricated.
 * Unknown journals such as bioRxiv/preprints are absent from the map.
 */
export type JournalImpactFactorSource = "ailatest" | "journal-if" | "unverified";

export interface JournalImpactFactorEntry {
  readonly value: number | null;
  readonly source: JournalImpactFactorSource;
  readonly note?: string;
}

export const JOURNAL_IMPACT_FACTOR_META = {
  jifYear: 2025,
  releaseYear: 2026,
  verifiedOn: "2026-12-28",
} as const;

export const JOURNAL_IMPACT_FACTOR_SOURCES: Readonly<Record<JournalImpactFactorSource, string>> = {
  ailatest: "AILatest Journal public skill search (api.ailatest.org/skill/search)",
  "journal-if": "Agents365-ai/journal-if journals_if.csv (JCR 2026 release)",
  unverified: "Not yet verified against the 2026 JCR release",
};

export const JOURNAL_IMPACT_FACTORS: Readonly<Record<string, JournalImpactFactorEntry>> = {
  "Nature": { value: 56.1, source: "ailatest" },
  "Science": { value: 47.3, source: "journal-if" },
  "Cell": { value: 45.1, source: "journal-if" },
  "Proceedings of the National Academy of Sciences": { value: 9.5, source: "journal-if" },
  "Nature Methods": { value: 28.2, source: "ailatest" },
  "Nature Biotechnology": { value: 44.5, source: "ailatest" },
  "Nature Genetics": { value: 25.5, source: "ailatest" },
  "Nature Communications": { value: 18.1, source: "ailatest" },
  "Science Advances": { value: 13.9, source: "journal-if" },
  "Genome Biology": { value: 9.2, source: "journal-if" },
  "Nucleic Acids Research": { value: 15.0, source: "journal-if" },
  "Bioinformatics": { value: 5.5, source: "ailatest" },
  "Nature Structural & Molecular Biology": { value: 10.1, source: "ailatest" },
  "Nature Cell Biology": { value: 22.7, source: "ailatest" },
  "Nature Chemical Biology": { value: 15.8, source: "ailatest" },
  "Nature Microbiology": { value: 18.7, source: "ailatest" },
  "Nature Ecology & Evolution": { value: 17.1, source: "ailatest" },
  "Nature Medicine": { value: 52.3, source: "ailatest" },
  "Nature Metabolism": { value: 27.5, source: "ailatest" },
  "Nature Aging": { value: 25.0, source: "ailatest" },
  "Nature Neuroscience": { value: 20.3, source: "ailatest" },
  "Nature Immunology": { value: 26.5, source: "ailatest" },
  "Nature Plants": { value: 15.0, source: "ailatest" },
  "Nature Computational Science": { value: 20.3, source: "ailatest" },
  "Nature Machine Intelligence": { value: 29.8, source: "ailatest" },
  "Nature Protocols": { value: 18.4, source: "ailatest" },
  "Nature Reviews Genetics": { value: 51.4, source: "ailatest" },
  "Nature Reviews Molecular Cell Biology": { value: 118.0, source: "ailatest" },
  "Nature Reviews Microbiology": { value: 104.6, source: "ailatest" },
  "Nature Reviews Bioengineering": { value: 42.7, source: "ailatest" },
  "Nature Reviews Methods Primers": { value: 54.2, source: "ailatest" },
  "Cell Genomics": { value: 8.4, source: "journal-if" },
  "Cell Systems": { value: 7.5, source: "journal-if" },
  "Cell Reports Methods": { value: 5.8, source: "ailatest" },
  "Cell Reports": { value: 7.7, source: "ailatest" },
  "Cell Stem Cell": { value: 23.3, source: "journal-if" },
  "Molecular Cell": { value: 16.0, source: "journal-if" },
  "Cell Metabolism": { value: 37.0, source: "journal-if" },
  "Cell Host & Microbe": { value: 23.2, source: "journal-if" },
  "Current Biology": { value: 7.7, source: "journal-if" },
  "Immunity": { value: 30.6, source: "journal-if" },
  "Neuron": { value: 16.9, source: "journal-if" },
  "Developmental Cell": { value: 9.2, source: "journal-if" },
  "Cancer Cell": { value: 54.5, source: "journal-if" },
  "Cell Discovery": { value: 16.9, source: "journal-if" },
  "Cell Research": { value: 31.1, source: "journal-if" },
  "Protein & Cell": { value: 18.2, source: "journal-if" },
  "iScience": { value: 4.5, source: "ailatest" },
  "Science Translational Medicine": { value: 15.6, source: "journal-if" },
  "Science Immunology": { value: 16.4, source: "journal-if" },
  "Science Signaling": { value: 7.0, source: "journal-if" },
  "Genome Research": { value: 6.3, source: "journal-if" },
  "Genome Medicine": { value: 10.8, source: "journal-if" },
  "Bioinformatics Advances": { value: 2.6, source: "ailatest" },
  "Briefings in Bioinformatics": { value: 7.3, source: "ailatest" },
  "PLOS Computational Biology": { value: 3.6, source: "journal-if" },
  "BMC Bioinformatics": { value: 4.4, source: "ailatest" },
  "Molecular Biology and Evolution": { value: 6.4, source: "ailatest" },
  "GigaScience": { value: 5.0, source: "ailatest" },
  "DNA Research": { value: 2.8, source: "ailatest" },
  "NAR Genomics and Bioinformatics": { value: 3.0, source: "ailatest" },
  "Computational and Structural Biotechnology Journal": { value: 4.8, source: "ailatest" },
  "Genomics, Proteomics & Bioinformatics": { value: 7.2, source: "ailatest" },
  "Systematic Biology": { value: 6.2, source: "ailatest" },
  "eLife": { value: null, source: "ailatest", note: "JCR 2026 N/A (ESCI; no verified 2025 JIF)" },
  "The EMBO Journal": { value: 8.7, source: "journal-if" },
  "EMBO Reports": { value: 6.4, source: "journal-if" },
  "Genes & Development": { value: 7.4, source: "journal-if" },
  "Microbiome": { value: 14.9, source: "journal-if" },
  "The ISME Journal": { value: 10.2, source: "journal-if" },
  "Plant Cell": { value: 13.5, source: "journal-if" },
  "Molecular Plant": { value: 32.7, source: "journal-if" },
  "Trends in Genetics": { value: 12.9, source: "journal-if" },
  "Trends in Cell Biology": { value: 25.3, source: "journal-if" },
  "Annual Review of Biochemistry": { value: 24.9, source: "journal-if" },
  "Annual Review of Genetics": { value: 9.1, source: "journal-if" },
  "Annual Review of Genomics and Human Genetics": { value: 8.3, source: "ailatest" },
  "Plant Phenomics": { value: 8.2, source: "ailatest" },
  "Artificial Intelligence in Agriculture": { value: 16.1, source: "ailatest" },
  "Computers and Electronics in Agriculture": { value: 10.3, source: "ailatest" },
  "Remote Sensing": { value: 4.3, source: "ailatest" },
  "Information Processing in Agriculture": { value: 8.9, source: "ailatest" },
  "The Plant Phenome Journal": { value: 4.3, source: "ailatest" },
  "Plant Methods": { value: 5.2, source: "ailatest" },
  "Journal of Experimental Botany": { value: 6.7, source: "ailatest" },
  "Frontiers in Plant Science": { value: 5.9, source: "ailatest" },
  "Biosystems Engineering": { value: 7.8, source: "ailatest" },
  "Precision Agriculture": { value: 7.6, source: "ailatest" },
  "Smart Agricultural Technology": { value: 7.1, source: "ailatest" },
  "Sensors": { value: 4.0, source: "ailatest" },
  "Journal of Field Robotics": { value: 5.1, source: "ailatest" },
  "Robotics and Autonomous Systems": { value: 6.0, source: "ailatest" },
  "Robotics": { value: 3.6, source: "ailatest" },
  "IEEE Robotics and Automation Letters": { value: 5.3, source: "ailatest" },
  "ISPRS Journal of Photogrammetry and Remote Sensing": { value: 12.9, source: "ailatest" },
  "IEEE Transactions on Robotics": { value: 11.1, source: "ailatest" },
  "The International Journal of Robotics Research": { value: 7.7, source: "ailatest" },
  "Physical Review Letters": { value: null, source: "unverified" },
  "Physical Review B": { value: null, source: "unverified" },
  "Physical Review D": { value: null, source: "unverified" },
  "Physical Review E": { value: null, source: "unverified" },
  "Physical Review X": { value: null, source: "unverified" },
  "Reviews of Modern Physics": { value: null, source: "unverified" },
  "Nature Physics": { value: null, source: "unverified" },
  "Reports on Progress in Physics": { value: null, source: "unverified" },
  "Applied Physics Letters": { value: null, source: "unverified" },
  "Journal of Applied Physics": { value: null, source: "unverified" },
  "Optics Express": { value: null, source: "unverified" },
  "Optica": { value: null, source: "unverified" },
  "New Journal of Physics": { value: null, source: "unverified" },
  "Classical and Quantum Gravity": { value: null, source: "unverified" },
  "The Astrophysical Journal": { value: null, source: "unverified" },
  "Astronomy & Astrophysics": { value: null, source: "unverified" },
  "Monthly Notices of the Royal Astronomical Society": { value: null, source: "unverified" },
  "Journal of High Energy Physics": { value: null, source: "unverified" },
  "Physics Reports": { value: null, source: "unverified" },
  "Journal of Fluid Mechanics": { value: null, source: "unverified" },
  "Physics of Fluids": { value: null, source: "unverified" },
  "Plasma Physics and Controlled Fusion": { value: null, source: "unverified" },
  "Physics of Plasmas": { value: null, source: "unverified" },
  "Journal of the Mechanics and Physics of Solids": { value: null, source: "unverified" },
  "Annals of Mathematics": { value: null, source: "unverified" },
  "Journal of the American Mathematical Society": { value: null, source: "unverified" },
  "Inventiones Mathematicae": { value: null, source: "unverified" },
  "Duke Mathematical Journal": { value: null, source: "unverified" },
  "Journal of Differential Geometry": { value: null, source: "unverified" },
  "Communications in Mathematical Physics": { value: null, source: "unverified" },
  "Advances in Mathematics": { value: null, source: "unverified" },
  "Journal of Algebra": { value: null, source: "unverified" },
  "Journal of Number Theory": { value: null, source: "unverified" },
  "SIAM Journal on Applied Mathematics": { value: null, source: "unverified" },
  "SIAM Journal on Numerical Analysis": { value: null, source: "unverified" },
  "Annals of Probability": { value: null, source: "unverified" },
  "Annals of Statistics": { value: null, source: "unverified" },
  "Journal of the Royal Statistical Society Series B": { value: null, source: "unverified" },
  "Biometrika": { value: null, source: "unverified" },
  "Journal of Machine Learning Research": { value: null, source: "unverified" },
  "IEEE Transactions on Pattern Analysis and Machine Intelligence": { value: null, source: "unverified" },
  "Artificial Intelligence": { value: null, source: "unverified" },
  "Journal of Artificial Intelligence Research": { value: null, source: "unverified" },
  "ACM Transactions on Graphics": { value: null, source: "unverified" },
  "International Journal of Computer Vision": { value: null, source: "unverified" },
  "IEEE Transactions on Neural Networks and Learning Systems": { value: null, source: "unverified" },
  "Pattern Recognition": { value: null, source: "unverified" },
  "IEEE Transactions on Information Theory": { value: null, source: "unverified" },
  "ACM Computing Surveys": { value: null, source: "unverified" },
  "IEEE Transactions on Software Engineering": { value: null, source: "unverified" },
  "Science Robotics": { value: null, source: "unverified" },
  "Journal of the American Chemical Society": { value: null, source: "unverified" },
  "Angewandte Chemie International Edition": { value: null, source: "unverified" },
  "Chemical Science": { value: null, source: "unverified" },
  "Chemical Reviews": { value: null, source: "unverified" },
  "The Journal of Physical Chemistry Letters": { value: null, source: "unverified" },
  "The Journal of Chemical Physics": { value: null, source: "unverified" },
  "Physical Chemistry Chemical Physics": { value: null, source: "unverified" },
  "Accounts of Chemical Research": { value: null, source: "unverified" },
  "ACS Catalysis": { value: null, source: "unverified" },
  "Nature Catalysis": { value: null, source: "unverified" },
  "Chemistry of Materials": { value: null, source: "unverified" },
  "Proceedings of the IEEE": { value: null, source: "unverified" },
  "IEEE Transactions on Automatic Control": { value: null, source: "unverified" },
  "IEEE Transactions on Signal Processing": { value: null, source: "unverified" },
  "Automatica": { value: null, source: "unverified" },
  "Nature Biomedical Engineering": { value: null, source: "unverified" },
  "Nature Electronics": { value: null, source: "unverified" },
  "Nature Photonics": { value: null, source: "unverified" },
  "Nature Nanotechnology": { value: null, source: "unverified" },
  "Nature Materials": { value: null, source: "unverified" },
  "Nature Chemistry": { value: null, source: "unverified" },
  "Nature Energy": { value: null, source: "unverified" },
  "Nature Sustainability": { value: null, source: "unverified" },
  "Advanced Materials": { value: null, source: "unverified" },
  "American Economic Review": { value: null, source: "unverified" },
  "Quarterly Journal of Economics": { value: null, source: "unverified" },
  "Journal of Political Economy": { value: null, source: "unverified" },
  "Econometrica": { value: null, source: "unverified" },
  "The Journal of Finance": { value: null, source: "unverified" },
  "Review of Financial Studies": { value: null, source: "unverified" },
  "Journal of Financial Economics": { value: null, source: "unverified" },
  "Management Science": { value: null, source: "unverified" },
  "Journal of Animal Ecology": { value: null, source: "unverified" },
  "Animal Behaviour": { value: null, source: "unverified" },
  "Molecular Ecology": { value: null, source: "unverified" },
  "Ecology Letters": { value: null, source: "unverified" },
  "Plant Physiology": { value: null, source: "unverified" },
  "New Phytologist": { value: null, source: "unverified" },
  "Annual Review of Plant Biology": { value: null, source: "unverified" },
  "mBio": { value: null, source: "unverified" },
  "Biophysical Journal": { value: null, source: "unverified" },
  "Journal of Neuroscience": { value: null, source: "unverified" },
  "Development": { value: null, source: "unverified" },
  "Genetics": { value: null, source: "unverified" },
  "PLOS Biology": { value: null, source: "unverified" },
};

function normalizedJournalKey(name: string): string {
  return name
    .normalize("NFKC")
    .trim()
    .toLowerCase()
    .replace(/^the\s+/, "")
    .replace(/[^a-z0-9]+/g, " ")
    .trim();
}

const JOURNAL_IMPACT_FACTOR_LOOKUP: ReadonlyMap<string, JournalImpactFactorEntry> = new Map(
  Object.entries(JOURNAL_IMPACT_FACTORS).map(([name, entry]) => [normalizedJournalKey(name), entry]),
);

/** Look up the 2026 IF for a canonical journal name; unknown/preprint venues return null. */
export function journalImpactFactorFor(journal: string): JournalImpactFactorEntry | null {
  const key = normalizedJournalKey(journal || "");
  return key ? JOURNAL_IMPACT_FACTOR_LOOKUP.get(key) ?? null : null;
}

/** Format a JIF value (one decimal, or N/A when the journal has no verified JIF). */
export function formatJournalImpactFactor(entry: JournalImpactFactorEntry | null): string {
  if (!entry) return "";
  return entry.value === null ? "N/A" : entry.value.toFixed(1);
}
