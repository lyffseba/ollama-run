//! Finding the parts of a large file or folder that matter for a question.

use std::collections::{BTreeSet, HashMap};

use crate::files::Doc;

/// How much the model reads per question: about 6,000 tokens.
pub const EXCERPT_BYTES: usize = 18_000;
const CHUNK_BYTES: usize = 1_200;

/// Words that say nothing about where to look, in English and Spanish.
const STOPWORDS: &str = "a about all an and any are be been by can did do does file folder for from \
    give had has have how i in is it its list me my of on or project show summarize summary tell \
    that the there this to was were what when where which who why will with you your \
    archivo carpeta como cómo con cual cuál cuando cuándo de del donde dónde el en es esta está este \
    esto hay la las lo los para por proyecto que qué quien quién resume resumen se son su un una y";

/// Consecutive lines of one file. Line numbers start at 1.
struct Chunk {
    file: String,
    first: usize,
    last: usize,
    text: String,
}

/// BM25 search over chunks of text.
pub struct Index {
    chunks: Vec<Chunk>,
    counts: Vec<HashMap<String, f64>>,
    sizes: Vec<f64>,
    average: f64,
    seen_in: HashMap<String, f64>,
    /// The opening of the README, which explains the rest.
    readme: Vec<usize>,
}

pub struct Selection {
    pub text: String,
    pub bytes: usize,
    /// False when no word of the question was found.
    pub matched: bool,
}

impl Index {
    pub fn new(docs: &[Doc]) -> Self {
        let chunks: Vec<Chunk> = docs.iter().flat_map(split_chunks).collect();
        let mut counts = Vec::with_capacity(chunks.len());
        let mut seen_in: HashMap<String, f64> = HashMap::new();
        for chunk in &chunks {
            let mut count: HashMap<String, f64> = HashMap::new();
            // The words of the path count too: `src/scoring.py` is about scoring.
            for word in words(&chunk.file).into_iter().chain(words(&chunk.text)) {
                *count.entry(stem(word)).or_default() += 1.0;
            }
            for word in count.keys() {
                *seen_in.entry(word.clone()).or_default() += 1.0;
            }
            counts.push(count);
        }
        let sizes: Vec<f64> = counts.iter().map(|count| count.values().sum()).collect();
        let average = (sizes.iter().sum::<f64>() / sizes.len() as f64).max(1.0);
        let is_readme = |chunk: &Chunk| chunk.file.to_lowercase().starts_with("readme");
        let readme = (0..chunks.len())
            .filter(|&i| is_readme(&chunks[i]))
            .take(2)
            .collect();
        Self {
            chunks,
            counts,
            sizes,
            average,
            seen_in,
            readme,
        }
    }

    /// The excerpts to read for a question.
    pub fn select(&self, question: &str) -> Selection {
        let ranked = self.rank(question);
        let chosen = self.choose(&ranked);
        Selection {
            text: self.excerpts(&chosen),
            bytes: self.bytes(&chosen),
            matched: !ranked.is_empty(),
        }
    }

    /// Chunks that share words with the question, best first.
    fn rank(&self, question: &str) -> Vec<usize> {
        let stopwords: BTreeSet<&str> = STOPWORDS.split_whitespace().collect();
        let terms: BTreeSet<String> = words(question)
            .into_iter()
            .filter(|word| !stopwords.contains(word.as_str()))
            .map(stem)
            .collect();
        let mut scores = vec![0.0; self.chunks.len()];
        for term in &terms {
            let found = self.seen_in.get(term).copied().unwrap_or_default();
            let weight = (1.0 + (self.chunks.len() as f64 - found + 0.5) / (found + 0.5)).ln();
            for (i, count) in self.counts.iter().enumerate() {
                if let Some(n) = count.get(term) {
                    scores[i] += weight * n * 2.2 / (n + 0.3 + 0.9 * self.sizes[i] / self.average);
                }
            }
        }
        let mut ranked: Vec<usize> = (0..scores.len()).filter(|&i| scores[i] > 0.0).collect();
        ranked.sort_by(|&a, &b| scores[b].total_cmp(&scores[a]));
        ranked
    }

    /// The README, the best matches, then samples from start to end.
    fn choose(&self, ranked: &[usize]) -> BTreeSet<usize> {
        let mut chosen = BTreeSet::new();
        self.add(&mut chosen, self.readme.iter().copied(), EXCERPT_BYTES);
        self.add(&mut chosen, ranked.iter().copied(), EXCERPT_BYTES * 3 / 4);
        let samples = ((EXCERPT_BYTES - self.bytes(&chosen)) / CHUNK_BYTES).max(2);
        let end = self.chunks.len() - 1;
        self.add(
            &mut chosen,
            (0..samples).map(|i| i * end / (samples - 1)),
            EXCERPT_BYTES,
        );
        chosen
    }

    fn add(
        &self,
        chosen: &mut BTreeSet<usize>,
        candidates: impl Iterator<Item = usize>,
        limit: usize,
    ) {
        for i in candidates {
            if !chosen.contains(&i) && self.bytes(chosen) + self.chunks[i].text.len() <= limit {
                chosen.insert(i);
            }
        }
    }

    fn bytes(&self, chosen: &BTreeSet<usize>) -> usize {
        chosen.iter().map(|&i| self.chunks[i].text.len()).sum()
    }

    /// The chosen chunks under headings, with neighbours joined.
    fn excerpts(&self, chosen: &BTreeSet<usize>) -> String {
        let follows = |i: usize| {
            i > 0 && chosen.contains(&(i - 1)) && self.chunks[i].file == self.chunks[i - 1].file
        };
        let mut out = String::new();
        for &i in chosen {
            let chunk = &self.chunks[i];
            if follows(i) {
                out.push('\n');
            } else {
                let end = (i + 1..self.chunks.len())
                    .take_while(|next| chosen.contains(next) && follows(*next))
                    .last()
                    .unwrap_or(i);
                let gap = if out.is_empty() { "" } else { "\n\n" };
                let last = self.chunks[end].last;
                out += &format!("{gap}[{} lines {}-{last}]\n", chunk.file, chunk.first);
            }
            out += &chunk.text;
        }
        out
    }
}

/// Group lines into chunks. A line that is too long, such as minified code, is cut.
fn split_chunks(doc: &Doc) -> Vec<Chunk> {
    let mut chunks: Vec<Chunk> = Vec::new();
    for (i, line) in doc.lines.iter().enumerate() {
        let number = i + 1;
        let mut rest = line.as_str();
        loop {
            let (piece, tail) = rest.split_at(rest.floor_char_boundary(CHUNK_BYTES));
            match chunks.last_mut() {
                Some(chunk) if chunk.text.len() + 1 + piece.len() <= CHUNK_BYTES => {
                    chunk.text.push('\n');
                    chunk.text += piece;
                    chunk.last = number;
                }
                _ => chunks.push(Chunk {
                    file: doc.name.clone(),
                    first: number,
                    last: number,
                    text: piece.to_string(),
                }),
            }
            rest = tail;
            if rest.is_empty() {
                break;
            }
        }
    }
    chunks
}

/// Lowercase words. `readImage` and `read_image` both give "read" and "image".
fn words(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut after_lowercase = false;
    for c in text.chars() {
        let starts_word = c.is_uppercase() && after_lowercase;
        if (starts_word || !c.is_alphanumeric()) && !word.is_empty() {
            words.push(std::mem::take(&mut word));
        }
        if c.is_alphanumeric() {
            word.extend(c.to_lowercase());
        }
        after_lowercase = c.is_lowercase();
    }
    if !word.is_empty() {
        words.push(word);
    }
    words
}

/// Treat "errors" and "error" as the same word.
fn stem(mut word: String) -> String {
    if word.chars().count() > 3 && word.ends_with('s') {
        word.pop();
    }
    word
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(name: &str, lines: Vec<String>) -> Doc {
        Doc {
            name: name.to_string(),
            lines,
        }
    }

    fn numbered(count: usize, text: &str) -> Vec<String> {
        (1..=count).map(|n| format!("{n} {text}")).collect()
    }

    #[test]
    fn line_ranges_match_the_file() {
        let lines = (1..=2_000)
            .map(|n| format!("line {n} {}", "é".repeat(n % 90)))
            .collect();
        let file = doc("notes.txt", lines);
        let chunks = split_chunks(&file);
        for chunk in &chunks {
            assert_eq!(
                chunk.text,
                file.lines[chunk.first - 1..chunk.last].join("\n")
            );
        }
        assert_eq!(chunks.last().unwrap().last, 2_000);
    }

    #[test]
    fn a_long_line_is_cut_without_losing_text() {
        let line: String = ('a'..='z').cycle().take(50_000).collect();
        let chunks = split_chunks(&doc("app.min.js", vec![line.clone()]));
        let joined: String = chunks.into_iter().map(|chunk| chunk.text).collect();
        assert_eq!(joined, line);
    }

    #[test]
    fn a_question_finds_its_line_in_a_large_file() {
        let mut lines = numbered(10_000, "nothing to see");
        lines[7_002] = "the backup disks are named walrus".to_string();
        let selection =
            Index::new(&[doc("big.log", lines)]).select("What does the backup disk do?");
        assert!(selection.matched);
        assert!(selection.text.contains("walrus"));
        assert!(selection.bytes <= EXCERPT_BYTES);
    }

    #[test]
    fn a_general_question_reads_from_start_to_end() {
        let index = Index::new(&[doc("journal.txt", numbered(5_000, "entry"))]);
        let selection = index.select("What does this file summarize?");
        assert!(!selection.matched);
        assert!(selection.text.starts_with("[journal.txt lines 1-"));
        assert!(selection.text.ends_with("5000 entry"));
        assert!(selection.bytes <= EXCERPT_BYTES);
    }

    #[test]
    fn neighbours_share_a_heading_only_within_a_file() {
        let index = Index::new(&[
            doc("a", numbered(1_000, "row")),
            doc("b", numbered(300, "row")),
        ]);
        let b = index
            .chunks
            .iter()
            .position(|chunk| chunk.file == "b")
            .unwrap();
        let text = index.excerpts(&BTreeSet::from([0, 1, b - 1, b]));
        let headings: Vec<&str> = text.lines().filter(|line| line.starts_with('[')).collect();
        let expected = [
            format!("[a lines 1-{}]", index.chunks[1].last),
            format!("[a lines {}-1000]", index.chunks[b - 1].first),
            format!("[b lines 1-{}]", index.chunks[b].last),
        ];
        assert_eq!(headings, expected);
    }

    #[test]
    fn paths_and_joined_names_can_be_searched() {
        let docs = [
            doc("main.py", vec!["x = 1".to_string()]),
            doc("src/scoring.py", vec!["y = 2".to_string()]),
            doc("app.js", vec!["function readImage() {}".to_string()]),
        ];
        let index = Index::new(&docs);
        assert_eq!(index.rank("how does scoring work?"), [1]);
        assert_eq!(index.rank("where are images read?"), [2]);
    }

    #[test]
    fn the_readme_is_always_included() {
        let docs = [
            doc("README.md", vec!["An app about sea animals.".to_string()]),
            doc("data.txt", numbered(5_000, "walrus")),
        ];
        let selection = Index::new(&docs).select("walrus");
        assert!(selection.text.contains("sea animals"));
    }
}
