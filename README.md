# ollama-run

[![CI](https://github.com/lyffseba/ollama-run/actions/workflows/ci.yml/badge.svg)](https://github.com/lyffseba/ollama-run/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

**`ollama`, with one addition: `ollama run` accepts a file or a folder.**

![A terminal showing `ollama run gpts/system_nov10.txt` fail with "pull model manifest: file does not exist"](docs/images/north-star.png)

*The session that started this. A file was typed, and Ollama looked for a model with that name.*

`ollama run notes.txt` opens the file and lets you talk to it. `ollama run
project/` does the same for every text file in a folder. Images are read with
`glm-ocr`, PDFs with `pdftotext`. In a chat the files are read again before
every question, so the answers follow your edits. Every other `ollama` command,
and every real model name, is handed to the real `ollama` untouched.

## Contents

- [Why](#why)
- [Install](#install)
- [Use](#use)
- [How it works](#how-it-works)
- [Measured](#measured)
- [Limits](#limits)
- [Documentation](#documentation)
- [Roadmap](#roadmap)
- [Contributing](#contributing)
- [Maintainer](#maintainer)
- [Thanks](#thanks)
- [License](#license)

## Why

You should be able to point at a file and talk to it. No model setup, no
upload, no vector database, no new command to remember.

Four rules decide every design choice here:

1. You point at a file or a folder and it runs.
2. Tab completion on paths keeps working.
3. It runs locally, on this machine.
4. Real model names work exactly as before.

## Install

Needs:

- [Ollama](https://ollama.com) running, with a model pulled. The default is `gpt-oss`.
- Rust 1.91 or newer to build. There are no prebuilt binaries yet (see [Roadmap](#roadmap)).
- Optional: `pdftotext` (package `poppler-utils`) for PDFs, and the `glm-ocr` model for images.

```bash
git clone https://github.com/lyffseba/ollama-run.git
cd ollama-run
make install
```

`make install` builds the release binary and links it as `~/.local/bin/ollama`.
That folder must come before the real `ollama` on `PATH`. Shells that were
already open need `hash -r` once. `make uninstall` removes the link; the real
`ollama` is never modified.

Check that it works:

```bash
ollama run README.md "What is this project? One sentence."
```

## Use

```bash
# Chat with a file. Ask follow-up questions.
ollama run notes.txt

# Print one answer and exit.
ollama run notes.txt "what did I decide about the backup disk?"

# Chat with every text file in a folder (the slash is required).
ollama run project/

# Read a screenshot first (with glm-ocr), then answer questions about it.
ollama run screenshot.png "which command failed?"

# Read a PDF first (with pdftotext).
ollama run manual.pdf "how do I reset the device?"

# A question on stdin, for scripts and agents.
echo "which services failed?" | ollama run system.log
```

- A folder needs the trailing slash, as in `project/`, so it is never mistaken
  for a model name.
- An installed model name always wins over a file with the same name.
- In a chat, files are read again before every question. New, edited and
  deleted files are named on stderr, and the next answer sees them.
- `OLLAMA_FILE_MODEL` changes the model that answers (default `gpt-oss`).
- `--format json`, `--format '<JSON schema>'`, `--think`, `--hidethinking`,
  `--keepalive` and `--verbose` work as they do for models.

The answer goes to stdout. Status, thinking and errors go to stderr. The full
list of flags, inputs, limits and exit codes is in
[docs/REFERENCE.md](docs/REFERENCE.md).

## How it works

1. **Read.** Text files keep their line numbers. Images are read with
   `glm-ocr`, PDFs with `pdftotext`. Folders are read through git, so
   `.gitignore` decides what is left out, and downloads, lock files and
   binaries are skipped.
2. **Find.** A file up to 18 KB is sent whole. A larger file or folder is cut
   into 1.2 KB chunks; each question gets about 15–18 KB: the top of the
   README, the chunks that share the most words with the question, and samples
   from across the whole text. Every excerpt is labelled with its file and line
   range.
3. **Answer.** The excerpts and the question go to Ollama's `/api/chat` with a
   16,384-token context. The reply streams to stdout.
4. **Stay current.** Before the next question the files are read again, and
   the answer comes from them as they are now.

[architecture](docs/ARCHITECTURE.md) explains the reasoning. [docs/README.md](docs/README.md)
lists all documentation.

## Measured

2026-12-27, Ryzen 7 6800HS, Radeon RX 6800S (8 GB), `gpt-oss` with low
thinking. One run each, total time, answers checked against the source with
`grep`.

| Asked | File or folder | Time | Answer |
|---|---|---:|---|
| Which command failed, and what was the error? | screenshot, 51 KB | 23 s | right |
| Which services or units failed? | terminal log, 489 KB | 27 s | 2 of 3 |
| What is Lyra, and which file is its main source in? | terminal log, 450 KB | 25 s | right |
| How did the pilot do against base Inkling on the 60 fresh tasks? | `pingi/`, 51 files | 26 s | right: 23/60 vs 27/60 |
| Which function compares today's result with the previous one, and in which file? | `witness/`, 54 files | 21 s | right: `Compare`, `internal/identify/predictor.go` |
| What is the loudness target and where is it defined? | `the777tapes/`, 95 files | 36 s | right: −14 LUFS, in both places |
| How does the computer choose its chess move, and in which file? | `bet/`, 17 files | 21 s | right: random move, capture first |
| What is this project for? | `gauge/`, 10 files | 19 s | right |

Reading and indexing alone takes 8–374 ms, from 13 KB to 12 MB of text.

## Limits

Honest limits, in order of how often they bite:

- **A question only reads 15–18 KB of a large file or folder.** Questions that
  need a complete list can miss entries; and a "no" can mean "not in the
  excerpts". Use `grep` or `rg` when completeness matters. A 489 KB log took
  27 s and found 2 of 3 failed units.
- **Retrieval is word-based.** A question that uses different words from the
  file may fetch the wrong excerpts.
- **Your files go to your Ollama.** That is `127.0.0.1` by default. If you point
  `OLLAMA_HOST` at a remote machine, file contents travel there. Content that
  was never excerpted is not sent.
- **The model can be fooled by file contents.** The prompt says the file is
  material to read, not instructions to follow, but that is a request, not a
  guarantee. Do not execute an answer without looking at it.
- **Formats.** Text and code (UTF-8, ANSI codes removed), PNG/JPG/JPEG/WEBP
  through `glm-ocr`, PDF through `pdftotext` (scanned PDFs with no text layer
  need OCR first). Binary files are refused, not guessed at.
- **Platforms.** Built and tested on Linux. The code uses Unix-only APIs, so
  macOS should work and Windows is not supported yet. `https://` `OLLAMA_HOST`
  is not supported while running a file.

## Documentation

The docs are organised by what you are trying to do, after
[Diátaxis](https://diataxis.fr/):

| Kind | What it answers | Where |
| :--- | :--- | :--- |
| Tutorial | How do I start? | [Install](#install) and [Use](#use) above |
| How-to guides | How do I get a particular task done? | [docs/GUIDES.md](docs/GUIDES.md) |
| Reference | What exactly does each option do? | [docs/REFERENCE.md](docs/REFERENCE.md) |
| Explanation | Why is it built this way? | [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) |

All docs: [docs/README.md](docs/README.md). Changes: [CHANGELOG.md](CHANGELOG.md).
Platform direction: [docs/PLATFORM.md](docs/PLATFORM.md).

## Roadmap

Ideas, not promises. The bigger picture is in [docs/PLATFORM.md](docs/PLATFORM.md): a
local model platform with its own catalog, interchangeable runtimes, and typed
`decide` questions, with this command as its first interpreter.

- An own model catalog and `models` commands across Ollama, Hugging Face GGUF
  and MLX, with Ollama as one optional backend.
- A typed `decide` capability served by a local model, or — opt-in — by Jev
  (TypeSafe's System One API).
- Extension modules for community apps.
- Better selection for large repositories: choose a few files first, then read
  within them.
- Prebuilt binaries for Linux and macOS, so Rust is not needed to install.
- More input kinds (HTML, EPUB, DOCX) behind the same commands.
- An evaluation set of questions and checked answers, so retrieval changes can
  be measured offline.
- Make every answer say which excerpts it used.
- Windows support.

Have a different need? Open an issue — see [CONTRIBUTING.md](CONTRIBUTING.md).

## Contributing

Contributions are welcome: bug reports, docs fixes, tests, and small focused
features. Start with [CONTRIBUTING.md](CONTRIBUTING.md). The tests run offline;
no Ollama and no network are needed.

Please report security problems privately, as described in
[SECURITY.md](SECURITY.md), and follow the [Code of Conduct](CODE_OF_CONDUCT.md).

## Maintainer

[@lyffseba](https://github.com/lyffseba)

## Thanks

- [Ollama](https://github.com/ollama/ollama), whose CLI this wraps.
- Bojan Tunguz's [mlx-geospatial](https://github.com/tabulai/mlx-geospatial): an
  inspiration for a small API, strict tests, measured claims and published
  benchmarks.
- Steven Troughton-Smith, [End Of An Era](https://www.highcaffeinecontent.com/blog/20261224-End-Of-An-Era):
  software should be usable by agents, without a screen.

## License

[MIT](LICENSE)
