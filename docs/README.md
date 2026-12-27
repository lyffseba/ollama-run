# Documentation

The docs are organised by what you are trying to do, following the four kinds
described by [Diátaxis](https://diataxis.fr/). Each page sticks to its kind.

| | What you need | Page |
| :--- | :--- | :--- |
| **Tutorial** | to learn by doing, the first time | [README quick start](../README.md#install) |
| **How-to guides** | to get a particular task done | [GUIDES.md](GUIDES.md) |
| **Reference** | to look up a fact | [REFERENCE.md](REFERENCE.md) |
| **Explanation** | to understand why it is built this way | [ARCHITECTURE.md](ARCHITECTURE.md) |

Project rules live in [CONTRIBUTING.md](../CONTRIBUTING.md), security reporting
in [SECURITY.md](../SECURITY.md), and the history of releases in
[CHANGELOG.md](../CHANGELOG.md).

Where the project is going — its model catalog, interchangeable runtimes and
the local deployment architecture — is in [PLATFORM.md](PLATFORM.md). It is a
design page, not a description of today's behaviour.

## Where does a new page go?

- Steps that teach a newcomer: the README quick start, or a new tutorial.
- Steps for someone who already knows the tool: a section in `GUIDES.md`.
- Facts — flags, defaults, limits, error messages: `REFERENCE.md`.
- Reasons, trade-offs, history: `ARCHITECTURE.md`.

If a page starts mixing two kinds, split it. Every number and claim in these
pages should be checkable against the source or a command; when behaviour
changes, change the doc in the same pull request.

## Why these docs look like this

The layout follows widely used open-source practice:

- The [community files](https://docs.github.com/en/communities/setting-up-your-project-for-healthy-contributions/about-community-profiles-for-public-repositories)
  GitHub looks for are present: README, LICENSE, CONTRIBUTING, CODE_OF_CONDUCT,
  SECURITY, issue forms, a pull request template and CI.
- The README covers what GitHub recommends: what the project does, why it is
  useful, how to start, and who maintains it. Section order follows
  [standard-readme](https://github.com/RichardLitt/standard-readme).
- Docs are split by user need after [Diátaxis](https://diataxis.fr/map/):
  tutorial, how-to, reference and explanation.
- Changes are recorded in [Keep a Changelog](https://keepachangelog.com/en/1.1.0/)
  format, and versions follow [Semantic Versioning](https://semver.org/spec/v2.0.0.html).
- Markdown is plain GitHub Flavored Markdown, with relative links, so the docs
  read well in a clone, on GitHub, and in an editor.

These are conventions, not rules for their own sake. If a page is hard to use,
that is a bug: open an issue.
