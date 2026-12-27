# Platform direction

Status: design, 2026-12-27. [ARCHITECTURE.md](ARCHITECTURE.md) describes what
exists today. This page describes what the project is becoming and the shape of
its local deployment.

## What this is

Software at the beginning: you get it, and you can do everything with it.
Flipper Zero: a small open core that other people extend, not a locked box.

Today the repository is `ollama-run`: one addition to Ollama's CLI that makes a
file or folder runnable. That was the proof. The name is a placeholder — Ollama
is a backend, not the product.

One local install should own three things:

1. **The model catalog.** Find, download and manage local models from several
   sources, the way Ollama does for its library.
2. **The runtimes.** Run each model on the best backend this machine has, and
   treat Ollama as one option among several.
3. **The interpreter.** Run any file, folder, image or PDF through a model:
   answer a question, or make a typed decision. This is the "way of doing
   things": a file is something you run; the model is its interpreter.

## The mental model: a file is an expression

Think of the platform as a small mathematical model, not as an app.

- **A file is a value.** Its cleaned lines are the value, and the content is
  its identity. Editing the file makes a new value; that is why change detection
  is exact, and why anything cached by content stays correct.
- **A model is a function.** `answer(state, question) → text`,
  `decide(state, question) → typed value + probability`,
  `read.image(image) → text`. The same inputs with a pinned model digest and
  temperature zero should give the same result as far as the backend allows;
  a backend that cannot promise that says so, and records the model and
  settings that were actually used.
- **Uncertainty is a value, not a hedge.** `decide` returns probabilities and
  confidence. Callers branch on thresholds in code, not on wording in prose.
- **Expressions compose.** The output of one call is JSON on stdout and can be
  the state of the next. The shell already has the composition operator (`|`);
  keeping stdout clean and stderr for notes is what makes pipelines of model
  calls possible at all.
- **An interpreter evaluates.** The platform chooses the function (capability),
  the implementation (backend and model), and the inputs (excerpts within
  budget), then shows its work: sources, line ranges, tokens, timing.

A model in mathematics is a map with a domain, a codomain and rules. Here the
domain is a file plus a question; the codomain is a value with its error bars;
the rules are the invariants in [ARCHITECTURE.md](ARCHITECTURE.md#invariants).

## Three kinds of capability

Everything the platform does for a caller fits one of these. Backends advertise
which ones they can serve.

| Capability | Input | Output | Served today | Planned |
| :--- | :--- | :--- | :--- | :--- |
| `answer` | text (or excerpts) + question | free text | Ollama (`gpt-oss`) | any local chat model |
| `read.image` | image | text | Ollama (`glm-ocr`) | local OCR or vision model |
| `decide` | state + typed question | typed value + probabilities | — | local model, or Jev |

`decide` is Jev's shape: a question like "does this review ask for a refund?"
(boolean, `0–1`), "which category?" (choice from a list), "score this rubric"
(number), or "where is the button?" (box on an image). The output is data the
caller can branch on, not prose. Any file the interpreter can read can be the
`state`.

### Jev and System One, as of 2026-12-27

What we checked, in TypeSafe's [blog](https://typesafe.ai/blog/introducing-system-one-models-and-jev),
[docs](https://docs.typesafe.ai/) and the `typesafe-ai` GitHub organisation:

- Jev is TypeSafe's flagship **System One model**: it returns typed answers
  with calibrated probabilities (types `Choice`, `Score`, `Noul`, `Box`) rather
  than generated text. Model IDs like `jev-1.16.0` are listed, with paid API
  pricing and a `POST /v1/systemone` API, plus Python and TypeScript SDKs.
- The docs describe an API key from the TypeSafe console and a hosted endpoint,
  `api.typesafe.ai`. We found **no published weights, download or local
  runtime** in the docs or in the organisation's repositories. So Jev is
  modelled here as a **remote decision backend**, never as a downloadable local
  model. If that changes, it becomes a local backend with the same interface.
- Their [system-one-adapter](https://github.com/typesafe-ai/system-one-adapter-python)
  runs the same request shape on ordinary LLM providers. That is the pattern the
  platform copies: `decide` is one interface with interchangeable providers —
  a local chat model first, Jev or another API only when the user turns it on.

Nothing is sent to a remote backend unless the user configured that backend and
allowed it for the call. Local first is the default.

## Architecture

```text
┌─────────────────────────────────────────────────────────────────┐
│ Interfaces: <name> CLI · optional `ollama` shim · MCP/HTTP later│
├─────────────────────────────────────────────────────────────────┤
│ Interpreter: readers → retrieval → prompts / typed questions    │
│              answer · decide · read.image                       │
├─────────────────────────────────────────────────────────────────┤
│ Capability router: local first; asks a backend that can serve   │
│ the capability and fits the hardware; remote only if allowed    │
├───────────────┬─────────────┬─────────────┬─────────────────────┤
│ Ollama        │ llama.cpp   │ MLX         │ TypeSafe (Jev)      │
│ local, HTTP   │ local GGUF  │ Apple GPU   │ remote, opt-in      │
├───────────────┴─────────────┴─────────────┴─────────────────────┤
│ Catalog: manifests from several sources                         │
│ Store: content-addressed files, verified, resumable             │
│ Lease manager: one GPU lease, keep-alive, idle unload           │
│ Hardware probe: RAM · VRAM · backend · disk                     │
└─────────────────────────────────────────────────────────────────┘
```

Everything above the backends is the project's own. Everything below them is
plumbing that can use work already proven in the field.

## Interpreter: files are programs

The current pipeline stays: readers produce named lines, an index picks the
excerpts a question needs, the prompt cites file and line ranges, the answer
streams to stdout while notes go to stderr. Three additions make it a platform:

- **More than one capability.** `answer` stays the default. `decide` takes a
  small declaration of typed questions (in a file or a flag) and returns
  structured JSON with probabilities. `read.image` stops being a special case
  inside the pipeline and becomes a capability the router can choose.
- **Any backend for any capability.** `answer` can come from Ollama today, from
  llama.cpp or MLX later, or from a remote API if allowed. `decide` can come
  from a local chat model with a strict output schema, or from Jev.
- **The output contract is the API.** Answers on stdout, notes on stderr,
  defined exit codes, JSON when asked. Scripts and agents already use it; a
  future library, MCP server or editor integration sits on the same contract.

The invariants in [ARCHITECTURE.md](ARCHITECTURE.md#invariants) still hold:
a line range is true, an excerpt is within budget, nothing is sent anywhere
that was not configured.

## Model catalog and store

The catalog is the platform's own index. Entries come from adapters, so adding a
source does not change the interpreter.

| Source | What it contributes | How |
| :--- | :--- | :--- |
| Ollama registry | every Ollama library model, as today | through the local Ollama API first |
| Hugging Face | GGUF files for llama.cpp, MLX builds for Apple GPUs | manifests and direct downloads later |
| Local files | a GGUF or MLX folder already on disk | `models add` later |
| Remote APIs (Jev, others) | capability entries with no download | API key + config, opt-in |

A catalog entry is data, not code. Sketch:

| Field | Example | Why |
| :--- | :--- | :--- |
| `id` | `llama3.2:3b-q4_k_m` | stable way to name it |
| `capabilities` | `answer`, `decide` | what it can be asked to do |
| `runtime` | `ollama`, `llama.cpp`, `mlx`, `remote` | who can load it |
| `source` | registry + revision + file | where it comes from |
| `sha256`, `size` | digest per file | verify, resume, never run a corrupt file |
| `quantization` | `Q4_K_M`, `4bit` | fit decisions |
| `context`, `license` | `131072`, `Apache-2.0` | honest limits; show before install |

`models list`, `models pull`, `models inspect`, `models rm` are the commands.
The first implementation borrows Ollama's catalog and download pipeline through
its API — those models are already in Ollama's store and should not be copied
or downloaded twice. An own content-addressed store (blobs named by sha256,
atomic rename, resumable range downloads) begins when the first non-Ollama
backend arrives.

## Best local deployment

"Best" here means: no surprises, no wasted GPU memory, no duplicate models,
no hidden network.

**Backends are processes or endpoints, not libraries compiled into the CLI.**
A crashing or unloading model must never take the caller with it; a backend can
be written in C++, Swift or anything else.

| Backend | Runs | Why |
| :--- | :--- | :--- |
| Ollama | its own models and imports | proven, zero effort, already installed | 
| llama.cpp server | GGUF files from the store | one dependency for every GGUF model without Ollama; direct control of flags |
| MLX server | MLX models | the fastest path on Apple silicon |
| TypeSafe | Jev, remote | typed decisions, only when configured and allowed |

**A local broker owns model life and the GPU.** Long term the platform has one
local service on a Unix socket (`0600`), and the CLI is a client. It is what
lets many callers (a shell, an agent, an editor) share one loaded model instead
of each process loading its own copy. It also makes "one lease at a time"
possible across backends: Ollama may hold a model on the same GPU a llama.cpp
child wants. The lease manager keeps the lease alive for a chat, unloads idle
models after a keep-alive (Ollama's `keep_alive: 0`, or stopping the child),
and never lets two backends fight for the VRAM.

**Hardware decides the plan, not the user.**

1. Probe RAM, VRAM, compute backend and free disk.
2. Rank catalog variants that fit: backend preference, quantization quality,
   expected speed from measured bytes per token. A model that does not fit
   cleanly runs smaller or on CPU, and the status line says so.
3. Remember measured speed per model and machine, so the next choice is better.
4. Unload quietly when the lease ends; never leave a 13 GB model resident all
   day by accident.

**Local by default, and by construction.**

- Only localhost and Unix sockets. No listening port on the network unless the
  user asks for one.
- Remote backends (Jev) are off until configured with a key; the first call to
  one names what will be sent. No telemetry anywhere.
- Downloads are verified by digest before first use. Nothing is written outside
  the store and config directories.

## Extensible like Flipper Zero

The core stays small on purpose. New abilities arrive as one of:

- a **reader** (a file type to lines),
- a **backend** (a runtime with one of the three capabilities),
- an **app/module**: a declared command that combines the core with a model
  capability ("label every screenshot", "score these 200 rows", "find the
  clauses in these contracts").

Modules are separate processes speaking JSON on stdin/stdout, with a manifest
that names the capabilities and file access they need. That keeps them
language-agnostic, crash-isolated, and safe to install from a community index.
The index and the protocol are later work; the rule starts now: if it can be a
reader, backend or module, it does not go into the core.

## Phases

| Phase | What ships | State |
| :--- | :--- | :--- |
| 0. File interpreter | `ollama run` for files, folders, images, PDFs; retrieval; live re-read; tests; docs | **done** (v0.1.0) |
| 1. Product shell | own name and CLI; library split from binaries; optional `ollama` shim; `models list` / `pull` through Ollama | next |
| 2. Catalog and store | own manifests and content-addressed store; Hugging Face GGUF; llama.cpp and MLX backends | planned |
| 3. Local broker | one service, Unix socket, GPU lease, keep-alive and eviction, hardware planner | planned |
| 4. Decision capability | typed `decide` on local models with a strict schema; Jev/TypeSafe backend, opt-in | planned |
| 5. Apps | module protocol and a community index | planned |

## Open decisions

- **The name.** The repository is `ollama-run` so the shim can be `ollama`, but
  the product should not carry Ollama's name into its platform phase. Working
  suggestion: **alive** (from "alive files system"), binary `alive`, with the
  `ollama` shim installed optionally. Nothing is renamed until this is chosen.
- **Install shape.** Prebuilt binaries first, or a source build with a good
  `cargo install`? The platform should work without a Rust toolchain.
- **Store first or Ollama first.** Borrow Ollama's store and catalog first
  (phase 1), then add the own store only with llama.cpp (phase 2). Avoid two
  copies of the same GGUF.
- **Remote consent.** Per-backend config with an explicit allow for file
  contents, or a prompt on each first call?
- **Module sandbox.** A manifest and process isolation are the baseline; OS
  sandboxing can come later without changing the protocol.

## Sources

- TypeSafe, [Introducing System One Models & Jev](https://typesafe.ai/blog/introducing-system-one-models-and-jev),
  and the [TypeSafe docs](https://docs.typesafe.ai/) (introduction, models,
  quick start).
- [typesafe-ai/system-one-adapter-python](https://github.com/typesafe-ai/system-one-adapter-python).
- [Ollama API](https://github.com/ollama/ollama/blob/main/docs/api.md).
- [Hugging Face Hub docs](https://huggingface.co/docs/hub) for GGUF and MLX
  repositories.
- GitHub's
  [community profile checklist](https://docs.github.com/en/communities/setting-up-your-project-for-healthy-contributions/about-community-profiles-for-public-repositories).
