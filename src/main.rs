//! ollama, with one addition: `ollama run` accepts a file or a folder.
//!
//!     ollama run notes.txt               chat with the file
//!     ollama run notes.txt "question"    print one answer and exit
//!     ollama run project/                 chat with every text file in the folder
//!     ollama run screenshot.png          images are read with glm-ocr first
//!     ollama run report.pdf              PDFs are read with pdftotext first
//!
//! Everything else goes to the real ollama untouched.

mod api;
mod chat;
mod files;
mod index;

use std::collections::BTreeMap;
use std::env;
use std::ffi::OsString;
use std::io::{self, IsTerminal, Read};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, ExitCode};

/// Flags of `ollama run` that take the next argument as their value.
const VALUE_FLAGS: [&str; 7] = [
    "--ask",
    "--choice",
    "--dimensions",
    "--format",
    "--keepalive",
    "--level",
    "--voice",
];
/// Flags that also work with a file or folder.
const FILE_FLAGS: [&str; 6] = [
    "--format",
    "--hidethinking",
    "--keepalive",
    "--nowordwrap",
    "--think",
    "--verbose",
];

/// Why the program stopped early.
pub enum Stop {
    Error(String),
    Interrupted,
    PipeClosed,
}

pub type Result<T> = std::result::Result<T, Stop>;
pub type Flags = BTreeMap<String, String>;

pub fn problem(message: impl Into<String>) -> Stop {
    Stop::Error(message.into())
}

impl From<io::Error> for Stop {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::BrokenPipe => Stop::PipeClosed,
            _ => problem(error.to_string()),
        }
    }
}

/// Print to stderr, so that stdout carries nothing but the answer.
pub fn note(text: &str) {
    eprintln!("{text}");
}

fn main() -> ExitCode {
    let args: Vec<OsString> = env::args_os().skip(1).collect();
    match start(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(Stop::Error(message)) => {
            note(&format!("Error: {message}"));
            ExitCode::FAILURE
        }
        Err(Stop::Interrupted) => ExitCode::from(130),
        Err(Stop::PipeClosed) => ExitCode::FAILURE,
    }
}

fn start(args: &[OsString]) -> Result<()> {
    let text: Vec<String> = args
        .iter()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    if text.first().is_some_and(|arg| arg == "run") {
        let (words, flags) = parse_run(&text[1..]);
        let wants_help = flags.contains_key("-h") || flags.contains_key("--help");
        if let Some((target, question)) = words.split_first()
            && !wants_help
        {
            let path = Path::new(target);
            // A folder needs a slash, as in `notes/`, so it is never mistaken for a model.
            let is_folder =
                path.is_dir() && (target.contains('/') || target == "." || target == "..");
            if (path.is_file() || is_folder) && !api::is_installed(target) {
                return run_path(path, &question.join(" "), flags);
            }
        }
    }
    Err(exec_real(args))
}

/// Split the arguments of `ollama run` into words and flags.
fn parse_run(args: &[String]) -> (Vec<String>, Flags) {
    let mut words = Vec::new();
    let mut flags = Flags::new();
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        if arg == "--" {
            words.extend(rest.by_ref().cloned());
        } else if arg.starts_with('-') && arg != "-" {
            let (name, value) = match arg.split_once('=') {
                Some((name, value)) => (name, value.to_string()),
                None if VALUE_FLAGS.contains(&arg.as_str()) => {
                    (arg.as_str(), rest.next().cloned().unwrap_or_default())
                }
                None => (arg.as_str(), "true".to_string()),
            };
            flags.insert(name.to_string(), value);
        } else {
            words.push(arg.clone());
        }
    }
    (words, flags)
}

fn run_path(path: &Path, question: &str, flags: Flags) -> Result<()> {
    if let Some(flag) = flags
        .keys()
        .find(|flag| !FILE_FLAGS.contains(&flag.as_str()))
    {
        return Err(problem(format!(
            "{flag} does not work with a file or folder"
        )));
    }
    let mut question = question.to_string();
    if !io::stdin().is_terminal() {
        let mut piped = Vec::new();
        io::stdin().read_to_end(&mut piped)?;
        question = format!("{}\n{question}", String::from_utf8_lossy(&piped))
            .trim()
            .to_string();
        if question.is_empty() {
            return Err(problem("no question given"));
        }
    }
    let mut chat = chat::Chat::new(path, flags)?;
    if question.is_empty() {
        chat.repl()
    } else {
        chat.ask(&question)
    }
}

/// Become the real ollama: the first one on PATH that is not this program.
/// Returns only if that fails.
fn exec_real(args: &[OsString]) -> Stop {
    let me = env::current_exe().and_then(|path| path.canonicalize()).ok();
    for folder in env::split_paths(&env::var_os("PATH").unwrap_or_default()) {
        let candidate = folder.join("ollama");
        let runs = candidate
            .metadata()
            .is_ok_and(|info| info.is_file() && info.permissions().mode() & 0o111 != 0);
        if runs && candidate.canonicalize().ok() != me {
            let error = Command::new(&candidate).args(args).exec();
            return problem(format!("cannot start {}: {error}", candidate.display()));
        }
    }
    problem("the real ollama is not on PATH")
}
