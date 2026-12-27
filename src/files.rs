//! Turning a file or a folder into named lines of text.

use std::collections::VecDeque;
use std::ffi::OsStr;
use std::fs;
use std::io::ErrorKind;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::json;

use crate::{Result, api, note, problem};

const OCR_MODEL: &str = "glm-ocr";
const LISTING_BYTES: usize = 3_000;

// Limits for a folder, so that opening a whole disk by accident stays harmless.
const MAX_FILES: usize = 5_000;
const MAX_FILE_BYTES: usize = 5_000_000;
const MAX_TOTAL_BYTES: usize = 50_000_000;

/// Downloads and build output. In a git repository, .gitignore is used instead.
const SKIPPED_FOLDERS: [&str; 6] = [
    "node_modules",
    "target",
    "dist",
    "build",
    "venv",
    "__pycache__",
];

/// One text file. In a folder, the name is the path inside that folder.
#[derive(PartialEq)]
pub struct Doc {
    pub name: String,
    pub lines: Vec<String>,
}

/// What was opened: one file, or the text files of a folder.
pub struct Source {
    pub name: String,
    pub docs: Vec<Doc>,
    pub is_folder: bool,
    /// Files left out because they are binary, generated, empty or too large.
    pub skipped: usize,
    /// Quick enough to read again before every question. Not so for images and PDFs.
    pub quick: bool,
}

impl Source {
    pub fn read(path: &Path) -> Result<Self> {
        if path.is_dir() {
            return read_folder(path);
        }
        let extension = path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        let (text, quick) = match extension.as_str() {
            "png" | "jpg" | "jpeg" | "webp" => (read_image(path)?, false),
            "pdf" => (read_pdf(path)?, false),
            _ => (read_text(path)?, true),
        };
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let Some(doc) = Doc::new(name.clone(), &text) else {
            return Err(problem(format!("no text found in {}", path.display())));
        };
        Ok(Self {
            name,
            docs: vec![doc],
            is_folder: false,
            skipped: 0,
            quick,
        })
    }

    pub fn bytes(&self) -> usize {
        self.docs
            .iter()
            .flat_map(|doc| &doc.lines)
            .map(|line| line.len() + 1)
            .sum()
    }

    pub fn line_count(&self) -> usize {
        self.docs.iter().map(|doc| doc.lines.len()).sum()
    }

    /// Everything, with a heading per file if there is more than one.
    pub fn whole_text(&self) -> String {
        let texts = self.docs.iter().map(|doc| {
            let heading = if self.is_folder {
                format!("[{}]\n", doc.name)
            } else {
                String::new()
            };
            heading + &doc.lines.join("\n")
        });
        texts.collect::<Vec<_>>().join("\n\n")
    }

    /// The file names, cut off when the list gets long.
    pub fn listing(&self) -> String {
        let mut list = String::new();
        for (i, doc) in self.docs.iter().enumerate() {
            if list.len() + doc.name.len() > LISTING_BYTES {
                list += &format!("and {} more files\n", self.docs.len() - i);
                break;
            }
            list += &format!("{}\n", doc.name);
        }
        list
    }

    /// Names of files that are new, different or gone since an earlier reading.
    pub fn changes_since<'a>(&'a self, earlier: &'a Source) -> Vec<&'a str> {
        let different = self.docs.iter().filter(|doc| !earlier.docs.contains(doc));
        let gone = earlier
            .docs
            .iter()
            .filter(|old| !self.docs.iter().any(|doc| doc.name == old.name));
        different.chain(gone).map(|doc| doc.name.as_str()).collect()
    }
}

impl Doc {
    /// None if there is nothing to read.
    pub fn new(name: String, text: &str) -> Option<Self> {
        let lines = clean_lines(text);
        lines
            .iter()
            .any(|line| !line.is_empty())
            .then_some(Self { name, lines })
    }
}

// --- folders -----------------------------------------------------------------

fn read_folder(folder: &Path) -> Result<Source> {
    let full = folder.canonicalize()?;
    let mut paths = git_files(folder);
    if paths.is_empty() {
        paths = walk(folder);
    }
    // Files at the top come first: they say the most about a project.
    paths.sort_by_cached_key(|path| (path.components().count(), path.clone()));
    paths.dedup();

    let mut docs = Vec::new();
    let mut total = 0;
    let mut complete = paths.len() <= MAX_FILES;
    for path in paths.iter().take(MAX_FILES) {
        let file = folder.join(path);
        let size = file.metadata().map_or(0, |info| info.len() as usize);
        if is_generated(path) || size > MAX_FILE_BYTES {
            continue;
        }
        if total + size > MAX_TOTAL_BYTES {
            complete = false;
            break;
        }
        if let Ok(text) = read_text(&file)
            && let Some(doc) = Doc::new(path.to_string_lossy().into_owned(), &text)
        {
            total += size;
            docs.push(doc);
        }
    }
    if docs.is_empty() {
        return Err(problem(format!(
            "no text files found in {}",
            folder.display()
        )));
    }
    if !complete {
        note(&format!(
            "[{} is very large: only its first {} files were read]",
            folder.display(),
            docs.len()
        ));
    }
    Ok(Source {
        name: format!(
            "{}/",
            full.file_name().unwrap_or_default().to_string_lossy()
        ),
        skipped: paths.len() - docs.len(),
        docs,
        is_folder: true,
        quick: true,
    })
}

/// The files of a git repository, without what .gitignore leaves out.
fn git_files(folder: &Path) -> Vec<PathBuf> {
    let list = [
        "ls-files",
        "-z",
        "--cached",
        "--others",
        "--exclude-standard",
    ];
    match Command::new("git")
        .arg("-C")
        .arg(folder)
        .args(list)
        .output()
    {
        Ok(output) if output.status.success() => output
            .stdout
            .split(|&byte| byte == 0)
            .filter(|name| !name.is_empty())
            .map(|name| PathBuf::from(OsStr::from_bytes(name)))
            .collect(),
        _ => Vec::new(),
    }
}

/// The files below a folder, nearest first, without hidden ones and build output.
fn walk(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut waiting = VecDeque::from([PathBuf::new()]);
    while let Some(inner) = waiting.pop_front() {
        let Ok(entries) = fs::read_dir(folder.join(&inner)) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let text = name.to_string_lossy();
            // This does not follow links, so there are no loops.
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if text.starts_with('.') || (kind.is_dir() && SKIPPED_FOLDERS.contains(&text.as_ref()))
            {
                continue;
            }
            if kind.is_dir() {
                waiting.push_back(inner.join(&name));
            } else if kind.is_file() {
                found.push(inner.join(&name));
            }
        }
        if found.len() > MAX_FILES {
            break;
        }
    }
    found
}

fn is_generated(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    matches!(name.as_ref(), "package-lock.json" | "pnpm-lock.yaml")
        || [".lock", ".map", ".min.js", ".min.css"]
            .iter()
            .any(|ending| name.ends_with(ending))
}

// --- single files ------------------------------------------------------------

fn read_bytes(path: &Path) -> Result<Vec<u8>> {
    fs::read(path).map_err(|error| problem(format!("cannot read {}: {error}", path.display())))
}

fn read_text(path: &Path) -> Result<String> {
    let bytes = read_bytes(path)?;
    if bytes.iter().take(8192).any(|&byte| byte == 0) {
        return Err(problem(format!(
            "{} is a binary file. Text, code, images, PDFs and folders work.",
            path.display()
        )));
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn read_image(path: &Path) -> Result<String> {
    note(&format!("[reading {} with {OCR_MODEL}]", path.display()));
    let body = json!({
        "model": OCR_MODEL,
        "stream": false,
        "keep_alive": 0, // free the GPU for the model that answers
        "options": {"num_ctx": api::NUM_CTX},
        "messages": [{
            "role": "user",
            "content": "Text Recognition:",
            "images": [STANDARD.encode(read_bytes(path)?)],
        }],
    });
    let reply = api::read_json(api::call("/api/chat", Some(&body))?)?;
    Ok(reply["message"]["content"]
        .as_str()
        .unwrap_or_default()
        .to_string())
}

fn read_pdf(path: &Path) -> Result<String> {
    // An absolute path cannot be mistaken for an option.
    let output = Command::new("pdftotext")
        .arg("-layout")
        .arg(path.canonicalize()?)
        .arg("-")
        .output();
    let output = output.map_err(|error| match error.kind() {
        ErrorKind::NotFound => problem("reading a PDF needs pdftotext (package poppler-utils)"),
        _ => problem(format!("cannot start pdftotext: {error}")),
    })?;
    if !output.status.success() {
        let reason = String::from_utf8_lossy(&output.stderr);
        return Err(problem(format!(
            "pdftotext could not read {}: {}",
            path.display(),
            reason.trim()
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

// --- cleaning ----------------------------------------------------------------

/// Drop terminal codes and trailing padding. Line numbers stay the same.
fn clean_lines(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = strip_ansi(text)
        .split('\n')
        .map(|line| line.trim_end().to_string())
        .collect();
    if lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    lines
}

/// Remove terminal colours, cursor moves, titles and links.
fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\x1b' {
            out.push(c);
            continue;
        }
        // A broken code never swallows more than the rest of its line.
        match chars.next_if(|&c| c == '[' || c == ']') {
            // ESC [ ... ends with a character from @ to ~.
            Some('[') => {
                while let Some(c) = chars.next_if(|&c| c != '\n') {
                    if ('@'..='~').contains(&c) {
                        break;
                    }
                }
            }
            // ESC ] ... ends with BEL or ESC \.
            Some(_) => {
                while let Some(c) = chars.next_if(|&c| c != '\n') {
                    if c == '\x1b' {
                        chars.next_if_eq(&'\\');
                    }
                    if c == '\x07' || c == '\x1b' {
                        break;
                    }
                }
            }
            None => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(files: &[(&str, &str)]) -> Source {
        let docs = files
            .iter()
            .filter_map(|(name, text)| Doc::new(name.to_string(), text))
            .collect();
        Source {
            name: "folder/".to_string(),
            docs,
            is_folder: true,
            skipped: 0,
            quick: true,
        }
    }

    #[test]
    fn cleaning_keeps_line_numbers() {
        let text = "\x1b[31mred\x1b[0m   \n\n  kept  \n\x1b]0;title\x07after\n\x1b]broken\nlast\n";
        assert_eq!(
            clean_lines(text),
            ["red", "", "  kept", "after", "", "last"]
        );
    }

    #[test]
    fn changes_are_new_different_and_missing_files() {
        let before = folder(&[("same", "1"), ("edited", "1"), ("deleted", "1")]);
        let after = folder(&[("same", "1"), ("edited", "2"), ("new", "1")]);
        assert_eq!(after.changes_since(&before), ["edited", "new", "deleted"]);
        assert!(before.changes_since(&before).is_empty());
    }

    #[test]
    fn a_long_listing_says_how_much_is_missing() {
        let names: Vec<String> = (0..500).map(|n| format!("some/file_{n:03}.txt")).collect();
        let files: Vec<(&str, &str)> = names.iter().map(|name| (name.as_str(), "text")).collect();
        let listing = folder(&files).listing();
        let shown = listing.lines().count() - 1;
        assert!(listing.len() < LISTING_BYTES + 100);
        assert!(listing.ends_with(&format!("and {} more files\n", 500 - shown)));
    }
}
