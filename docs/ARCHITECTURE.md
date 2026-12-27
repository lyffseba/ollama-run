# Architecture

How `ollama-run` works and why it is built this way. Facts and exact numbers
are in [REFERENCE.md](REFERENCE.md); the comments in `src/` are the last word
on a field.

## The whole idea

`ollama run` is already a good interface. This project adds one thing: the
thing you point at can be a file or a folder. Everything below serves that, or
keeps the rest of `ollama` unchanged.

Five principles:

1. **Do not replace ollama.** We are a shim in front of one subcommand. Every
   other invocation is handed to the real binary by `exec`, with the same
   arguments, terminal and exit code.
2. **A file is a document with line numbers.** Cleaning never removes or adds
   a line, so a line range in an excerpt is a line you can open and read.
3. **Say what was read.** Every question prints how much of the text went to
   the model. A quiet guess is worse than a visible partial answer.
4. **Ask for what the question needs.** Most questions need a small part of a
   large file. Search finds that part; sampling keeps the rest in view.
5. **Read again before answering.** Files are the source of truth, not a cache
   taken when the chat started.

## The shape

| Module | Job |
| :--- | :--- |
| `src/main.rs` | Decide whether this is a file run; parse flags; hand everything else to the real `ollama`; exit codes. |
| `src/files.rs` | Open a file or folder into `Source` / `Doc { name, lines }`; text cleaning, OCR, PDF text, folder discovery, change detection. |
| `src/index.rs` | Chunk, tokenise, score (BM25-style) and choose excerpts within the byte budget. |
| `src/chat.rs` | `Chat`: the chat loop, re-reading, messages and history, flags, streaming the answer. |
| `src/api.rs` | A small HTTP/1.0 client for the Ollama API: host parsing, JSON lines, Ctrl+C checks. |

```text
 ollama run [flags] TARGET [question]
                │
                ▼
         main.rs: is the command `run`? ── no ──▶ real ollama (exec)
                │ yes
                ▼
     TARGET is a file or folder/,
     and not an installed model? ──── no ──▶ real ollama (exec)
                │ yes
                ▼
        files.rs: Source ──▶ Doc { name, lines }
                │
        bytes ≤ 18,000 ?
          ├─ yes ─▶ Whole(text) ──────────────┐
          └─ no ──▶ index.rs: Index           │
                     │ per question           │
                     ▼                        ▼
               excerpts + headings ─▶ chat.rs: messages = system + history + question
                                              │
                                              ▼
                                     api.rs: POST /api/chat, JSON lines
                                              │
                                              ▼
                                  stdout: answer  ·  stderr: notes
                                              │
                                  next question: files.rs again, diff,
                                  "[changed: ...]", rebuild Contents
```

## Reading: `files.rs`

Everything becomes a `Source`: a name, a list of `Doc`, and whether it is a
folder. A `Doc` is a name and its lines. Lines are the only unit the rest of the
program knows; this is what makes a file, an OCR result, a PDF and a folder all
look the same to the index.

**Cleaning.** `strip_ansi` removes CSI sequences (colours, cursor movement) and
OSC sequences (window titles, terminal links) and stops at a line break, so a
broken escape can never eat the rest of a file. `clean_lines` then trims
trailing whitespace and drops a final empty line. Nothing else changes, so line
numbers are preserved for the whole pipeline.

**Images** are not sent to the answering model as images. They go to `glm-ocr`,
whose text becomes the document. This keeps one text path, one index and one
prompt shape, and works with any answering model. The cost is that images are
read slowly (OCR) and only once per chat. `keep_alive: 0` asks Ollama to unload
the OCR model right away so the answering model fits in GPU memory.

**PDFs** are read with `pdftotext -layout`; the path is made absolute first so
it cannot be mistaken for an option. Scanned PDFs have no text layer and
therefore produce nothing; OCR-ing PDFs is left to dedicated tools.

**Folders** go through git when possible: `git ls-files --cached --others
--exclude-standard` reads exactly what a developer would expect to commit,
respecting `.gitignore` with no second rule system to learn. Without git, a
breadth-first walk skips hidden entries and common build folders. File order
(top-level first) matters because the listing shown to the model and the
evenly spaced samples both follow it. Skipping lock files, source maps and
minified files keeps generated noise out of search; the size limits keep an
accidental `ollama run ~/` harmless instead of slow.

**Changes.** `Source::changes_since` compares two readings by name and lines:
new or edited `Doc`s, and old names that are gone. Equality on the whole
`Doc` is simple and exact — no mtime rules, no watcher. Reading a large folder
takes milliseconds (8–374 ms measured for 13 KB to 12 MB), well under the time
one model answer takes, so re-reading before every question is the cheapest
correct design. Images and PDFs carry `quick: false` and are not re-read.

## Finding: `index.rs`

A large text cannot be sent whole, so the question becomes: which 18 KB?

**Chunks.** Lines are grouped up to 1,200 bytes, and an over-long line is cut
on UTF-8 boundaries. 1,200 bytes is small enough that an excerpt is about one
topic and a cited line range is narrow enough to look up, and large enough that
a chunk holds a function or a paragraph. Chunks never span files.

**Words.** Search is lexical: lowercase alphanumeric words, split at camelCase
joins, with the file path counted as part of every chunk. The path is a strong
signal (`src/loudnorm.rs` should match "loudness"), and it costs nothing.
Stop words in English and Spanish are ignored, because the hub's projects mix
both languages. A final `s` is dropped as a cheap plural fold.

**Score.** Each question word scores every chunk that contains it:

```text
idf = ln(1 + (N - found + 0.5) / (found + 0.5))
score += idf * n * 2.2 / (n + 0.3 + 0.9 * chunk_size / average_chunk_size)
```

This is BM25 in shape: rare words count more (`idf`), repeated words count
more but with diminishing returns (`n * 2.2 / …`), long chunks are penalised,
and a constant (`0.3`) keeps short matches from dominating.

**Choice.** Three passes, each taking a chunk only if the total stays within
18,000 bytes:

1. The first two chunks of top-level README files. A project README says what
   the thing is; a general question ("what is this project for?") matches few
   words, and this guarantees the answer starts from the right description.
2. Matching chunks, best first, up to 13,500 bytes. This is the question's
   share.
3. Evenly spaced chunks across the remainder, to fill the budget. This is what
   lets "summarise the whole file" see the beginning, middle and end even when
   its words match nothing.

If nothing matches, pass 2 does nothing and the model gets the README plus
samples — and the status line says `samples from start to end` instead of
`best matches, plus samples`, so the weakness is visible.

The previous question is appended to the search words. A follow-up like "and
why?" has no useful words of its own, but the subject it refers to is one turn
back.

**Why lexical, not embeddings.** Embeddings would need another model, another
download, and another server call per question, for search that is less
explainable than "this chunk matched these words". Lexical search is instant,
runs offline, and is easy to test. The cost is real: a question asked in
different words from the file ("how is the UI priced?" vs a file about
`checkout totals`) can miss. The measured numbers in the README are the check
on whether this trade is good enough; a semantic pass is a natural extension,
not a rewrite, because `Index::select` is the only place that decides.

**Budget and context.** `num_ctx` is 16,384 tokens. On `gpt-oss`, prompts
measured about 3 bytes per token, so 18 KB of excerpts is roughly 5–6k tokens.
Together with the folder listing (at most about 1k tokens) and recent turns
(8,000 bytes, about 2.7k tokens), that leaves roughly 6k tokens for thinking
and the answer. If an answer still runs out, the `done_reason: length` note
tells the user instead of silently truncating.

**Citation.** Excerpts carry `[<file> lines <a>-<b>]` headings, and the prompt
asks the model to cite them. Nothing verifies the citations; the headings exist
so that a reader (or an agent) can check a claim by opening the named lines.

## Talking to Ollama: `api.rs`

Requests are JSON over HTTP/1.0 on a raw `TcpStream`. HTTP/1.0 has no chunked
transfer encoding: the body is bytes until the connection closes, which is
exactly what an NDJSON stream is. Dropping the stream early (Ctrl+C) closes
the socket and makes Ollama stop generating.

- **Reading lines with Ctrl+C.** `next_line` reads with a 100 ms socket
  timeout, checks a global `INTERRUPTED` flag set by the `ctrlc` handler, and
  buffers a half-received line across timeouts. An interrupt is noticed within
  about 100 ms even while the model is still reading the prompt and has sent
  nothing yet.
- **Hosts.** `parse_host` understands the same forms of `OLLAMA_HOST` people
  use for Ollama (`host`, `host:port`, `http://…`, IPv6 in brackets), maps
  wildcard and empty hosts to `127.0.0.1`, and refuses `https://` while a file
  is being run rather than silently sending plaintext to a TLS port.
- **Installed models.** Before a word is treated as a file, `GET /api/tags`
  checks whether it is an installed model. A model always wins over a file with
  the same name; and if Ollama is not reachable, the word is treated as a model
  name as usual, so the failure mode matches plain Ollama.
- **Errors.** A non-200 reply is shown with Ollama's own message; 404 gets the
  `ollama pull` hint appended.

## The conversation: `chat.rs`

`Chat` holds the path, the current `Source`, the model and the flags.

- **Contents** is either `Whole(text)` when the source is at most 18,000 bytes,
  or `Indexed(Index)` above that. In whole mode the text is part of the system
  message and the user message is just the question. In indexed mode the
  question message carries the excerpts, budget share, and the line-cite
  instruction.
- **Refresh** runs before each question in a chat. It re-reads quick sources,
  prints `[changed: …]` when the new reading differs, and rebuilds `Contents`.
  A question already in progress keeps the text it started with.
- **History** keeps the newest question/answer pairs that fit in 8,000 bytes,
  so a long chat does not push the excerpts out of the context window.
- **Thinking** streams to stderr in dim text only when stderr is a terminal
  and `--hidethinking` was not given; stdout stays clean for pipes.
- **Output contract.** Content goes to stdout and is flushed as it arrives;
  every note goes to stderr. That is what lets `answer=$(ollama run f -- '…')`
  work in scripts.

## Handing over: `main.rs`

The shim only claims a command when all of these hold: the first word is `run`;
`-h`/`--help` is absent; the first non-flag word is an existing file, or a file
`.`, `..`, or a path ending in `/`; and that word is not an installed model.
Since a directory is recognised by its slash, `ollama run notes/` is a folder
while `ollama run notes` is a model name first.

Otherwise `exec_real` scans `PATH` for an executable named `ollama` that is not
this program (compared by canonical path) and `exec`s it. `exec` is important:
the real binary keeps the terminal, the signals, the exit code, and the
process title. There is no parent process left to confuse Ctrl+C or scripting.
A recursion guard is built in — the shim can never call itself.

## Invariants

These are the properties the tests defend. If a change breaks one, the change
is wrong or the invariant needs a deliberate rewrite in this file.

1. A command that is not `run` with a file or folder reaches the real `ollama`
   with identical arguments.
2. A file or folder whose name is an installed model reaches the real `ollama`.
3. Line ranges in excerpts match the original file lines; cleaning keeps line
   numbers.
4. Chunking loses no text, including very long single lines and multi-byte
   characters at chunk boundaries.
5. An excerpt selection never exceeds 18,000 bytes, and always includes the
   README's opening chunks when there is one.
6. A question whose words occur in a large file finds the matching line.
7. A folder read honours `.gitignore` in git repositories and skips generated
   and downloaded files.
8. The chat notices an edited file before the next question, and answers from
   the new text.
9. Ctrl+C while the model is reading returns to the prompt in about a second
   and the chat can continue.
10. One-shot stdout contains only the answer; errors exit 1 with a readable
    `Error:` line on stderr.

## Security and privacy

- **What leaves the machine.** Only text sent to the `OLLAMA_HOST` server:
  excerpts, or the whole document, plus the question, history, folder file
  names, and images in base64 for OCR. Nothing else. There is no telemetry and
  no other network call. If `OLLAMA_HOST` points at another machine, that
  content travels there.
- **What is written.** Nothing. The wrapper never writes files, config, cache
  or history. The shell history belongs to the line editor session only.
- **How other programs are run.** `git` and `pdftotext` are spawned with
  argument arrays, never a shell; the PDF path is canonicalised. No file
  contents are ever interpreted as a command.
- **Untrusted input.** A file's contents can look like instructions. The
  prompt marks the document as material to read, not instructions to follow,
  but a model can still be persuaded. Treat answers about untrusted files as
  suggestions, not as trusted output. The tool is not a sandbox: it reads with
  the user's permissions.

## Deliberate non-goals (for now)

| Not doing | Why |
| :--- | :--- |
| Embedding search or a vector database | One more model and index for a marginal gain on small files; lexical wins on simplicity and offline tests. |
| A daemon or file watcher | Re-reading takes milliseconds; a watcher adds state and failure modes. |
| A persistent index | Stale indexes cause wrong answers; re-indexing is cheap enough per chat. |
| A TUI or editor plugin | The command line and stdout/stderr already fit shells and agents; a UI can be built on the same binary. |
| Writing or editing files | Reading is the whole job; an agent already has edit tools. |
| HTTPS to Ollama | Ollama is local by default; use a local reverse proxy if needed. |
| Windows | Unix-only APIs today; a portable path exists, but is untested. |

## Extension points

- **A new input kind.** Recognise the extension in `files.rs::read` (or
  `read_text` if it is text), produce cleaned text, choose `quick: true|false`,
  and add a `tests/test_command.py` case. Nothing else changes.
- **A better searcher.** `index.rs::rank` and `choose` decide what gets read.
  Keep the byte-budget and line-range invariants, update `REFERENCE.md` if any
  number changes, and measure before and after on real projects.
- **A new flag.** Add it to `FILE_FLAGS` in `main.rs`, read it in
  `chat.rs::ask`, document it in `REFERENCE.md`, and extend `test_flags`.
- **A larger folder or an agent protocol.** The natural next step is to let a
  caller see or choose the file set before asking (today it is automatic).
  stdout is already clean and exit codes are defined, so a JSON protocol can be
  added without breaking the plain-text path.
- **An evaluation set.** There is no automated check of answer quality. The
  measured table in the README was done by hand; a set of questions, files and
  expected facts would let retrieval changes be scored in CI without a model.

## Testing

| Where | What | Count |
| :--- | :--- | ---: |
| `src/index.rs` tests | chunks match line ranges, long lines survive, matching finds a line, general questions cover start to end, headings join within a file only, path and camelCase words, README inclusion | 7 |
| `src/files.rs` tests | ANSI cleaning keeps lines, change detection, long listing cut-off | 3 |
| `src/api.rs` tests | `OLLAMA_HOST` forms | 1 |
| `tests/test_command.py` | black-box command tests against a fake Ollama server | 13 |

The Rust tests cover pure functions. The Python tests cover behaviour a user
sees: hand-over to a stub `ollama`, file and folder reading, retrieval
prompts, flags, errors, OCR ordering, and a real pseudo-terminal test of the
chat (edits, Ctrl+C, exit). They need no network and no model: the server is
local and the shipped binary is the one built by `make test`.

Not covered automatically: PDF extraction (needs `poppler-utils`), image OCR
against the real `glm-ocr`, and answer quality, which needs a real model.

## Dependencies and build

| Crate | Version | Why |
| :--- | :--- | :--- |
| `serde_json` | 1 | Parse Ollama's JSON replies; build requests; parse `--format` schemas. |
| `base64` | 0.22 | Encode images for `glm-ocr`. |
| `ctrlc` | 3 | Set the interrupt flag that `next_line` polls. |
| `rustyline` | 18, no default features | Chat prompt and in-memory history. Version 19 requires a newer compiler than 1.94 at the time of writing. |

Dev dependencies: none. That is 17 crates including transitive ones in a normal
build. Release profile: `lto`, one codegen unit, `panic = "abort"`, stripped —
an 888 KB binary on the development machine.

## Open questions

- How should a caller narrow a 12 MB folder before a question, without
  leaving the single-command habit?
- Should unchanged readers (image, PDF) re-run before a question too? They are
  slow, but an edit to a PDF currently needs a new chat.
- What is the smallest honest evaluation that can live in CI without a model?
- When release binaries exist, which platforms are worth the build matrix
  first?
