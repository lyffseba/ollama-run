# Changelog

All notable changes to this project are recorded here.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- [docs/PLATFORM.md](docs/PLATFORM.md): platform direction — model catalog,
  interchangeable backends (Ollama, llama.cpp, MLX, TypeSafe/Jev), a local
  broker with GPU leases, typed `decide` capability, and extension modules.

## [0.1.0] - 2026-12-27

First public release.

### Added

- `ollama run <file>` and `ollama run <folder>/` chat with a file or a folder.
- Text and code keep their line numbers; images are read through `glm-ocr`;
  PDFs through `pdftotext`; folders go through git when possible, so
  `.gitignore` decides what is left out.
- Files up to 18 KB are sent whole. Larger ones are chunked and excerpts are
  chosen with a BM25-style score: the top of the README, the matches for the
  question, and samples from start to end.
- The chat re-reads files before every question and reports changed files.
- Streaming answers, Ctrl+C that returns to the prompt, `--think`,
  `--hidethinking`, `--format json` or a JSON schema, `--keepalive`, `--verbose`,
  and questions piped on stdin.
- Every other `ollama` command, and every installed model name, passes through
  to the real `ollama`.
- Offline tests: 11 Rust unit tests and 13 Python command tests against a fake
  Ollama server, including a pseudo-terminal test of the chat.
- Documentation: README, how-to guides, reference, architecture, contributing,
  security, code of conduct, issue forms and CI.
