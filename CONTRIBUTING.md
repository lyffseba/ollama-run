# Contributing

Thanks for helping. This is a small tool, and small contributions are the most
useful: a failing test, a sharper sentence in the docs, a file type that does
not read right.

## Before you start

- For a bug, open an issue with the [bug form](https://github.com/lyffseba/ollama-run/issues/new/choose),
  or send a pull request with a failing test.
- For anything that changes behaviour, adds a flag or adds a dependency, open an
  issue first so the design can be agreed before code is written.
- Security reports go through [SECURITY.md](SECURITY.md), never a public issue.
- By contributing, you agree to follow the [Code of Conduct](CODE_OF_CONDUCT.md).

## Set up

Needs Rust 1.94 (selected by `rust-toolchain.toml`) and Python 3 for the
command tests. Nothing else; the tests need no model and no network.

```bash
git clone https://github.com/lyffseba/ollama-run.git
cd ollama-run
make check
```

`make check` runs, in order:

1. `cargo fmt --all -- --check`
2. `cargo clippy --all-targets -- -D warnings`
3. `make test`: release build, `cargo test`, then the Python tests in `tests/`

The Python tests start a fake Ollama on `127.0.0.1` and put a stub `ollama` in
front on `PATH`, so they run anywhere. If you want a real run:

```bash
make install
ollama run README.md "What is this project?"
```

## Making a change

- **One pull request, one thing.** Explain what changes and why in the
  description. Fill in the pull request template.
- **New behaviour needs a test.** Rust unit tests live next to their code
  (`#[cfg(test)]`). Anything a user sees belongs in `tests/test_command.py`.
- **Keep the [invariants](docs/ARCHITECTURE.md#invariants) true.** If one has to
  change, say so in the pull request and update `docs/ARCHITECTURE.md` in the
  same change.
- **stdout is for answers only.** Notes, status, thinking and errors go to
  stderr.
- **Dependencies need a reason.** Prefer the standard library; keep the build
  small. Every dependency must build with the repository toolchain and must not
  raise the MSRV above `rust-version = "1.91"` in `Cargo.toml`. (`rustyline` is
  held at 18 because 19 needs a newer compiler.)
- **Docs change with behaviour.** `docs/REFERENCE.md` for facts and numbers,
  `docs/GUIDES.md` for a new recipe, `docs/ARCHITECTURE.md` for a design
  decision, and `CHANGELOG.md` under `[Unreleased]` for anything a user can
  notice.
- **Write plainly.** Short sentences, concrete numbers, no hype, no "simply".
  Comments explain why, not what. British or American spelling is fine; be
  consistent within a file.

## Where things live

| Path | Holds |
| :--- | :--- |
| `src/` | The program. See the table in [ARCHITECTURE.md](docs/ARCHITECTURE.md#the-shape). |
| `tests/test_command.py` | Black-box tests of the built command and its chat. |
| `docs/` | How-to guides, reference, architecture. Index in [docs/README.md](docs/README.md). |
| `.github/` | CI, dependency updates, issue forms, pull request template. |

## Releasing (maintainers)

1. Move the `[Unreleased]` entries in `CHANGELOG.md` under the new version and
   date, and update the version in `docs/REFERENCE.md`.
2. Update `version` in `Cargo.toml` to the same number.
3. `make check`, then commit.
4. Tag `vX.Y.Z`, push the tag, and create a GitHub release from it using the
   changelog section as the notes.

Versions follow [Semantic Versioning](https://semver.org/spec/v2.0.0.html):
breaking changes for users bump the major version while the project is below
1.0.
