# Security policy

## Supported versions

The latest release on the `main` branch. There are no backports yet.

## Reporting a vulnerability

Do not open a public issue.

Use GitHub's private vulnerability reporting: open the repository's **Security**
tab and choose **Report a vulnerability**.

Include what you ran, what happened, and what you expected. A small made-up file
that reproduces the problem helps. Never attach private files or real secrets.

You can expect an acknowledgement within a few days and an update when there is
a fix or a decision. This is a volunteer project, so no deadline is promised.

## What is in scope

- The wrapper's own code in this repository: argument handling, file and folder
  reading, requests to Ollama, output, and handing over to the real `ollama`.
- Anything that sends file contents somewhere other than `OLLAMA_HOST`, runs a
  command from file contents, or writes files unexpectedly.

## Out of scope

- Vulnerabilities in Ollama itself. Report those to the
  [Ollama project](https://github.com/ollama/ollama/security).
- Model answers that follow instructions written inside a file. The prompt marks
  the file as material to read, not instructions to follow, but that is not a
  guarantee; see [Security and privacy](docs/ARCHITECTURE.md#security-and-privacy).
- The accuracy of answers. That is a limitation, not a vulnerability; open an
  issue instead.
