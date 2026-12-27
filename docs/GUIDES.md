# How-to guides

Each guide gets one task done. Facts live in [REFERENCE.md](REFERENCE.md),
reasons in [ARCHITECTURE.md](ARCHITECTURE.md).

## Chat with a file that changes

Run `ollama run notes.txt` and leave it open. Edit and save the file in another
window, then ask your next question.

Before every question the file is read again. When it changed, stderr shows
`[changed: notes.txt]`, and the answer uses the new text. In a folder, new,
edited and deleted files are found the same way. Images and PDFs are read only
once, because OCR and PDF extraction cost time.

## Ask about a screenshot

```bash
ollama pull glm-ocr
ollama run screenshot.png "what error is shown?"
```

The image goes to `glm-ocr` first, and the text it finds becomes the document.
PNG, JPG, JPEG and WEBP are read this way.

## Ask about a PDF

```bash
sudo apt install poppler-utils    # provides pdftotext
ollama run manual.pdf "how do I reset the device?"
```

A PDF with a text layer is read with `pdftotext -layout`. A scanned PDF has no
text to read: run OCR on it first (for example with OCRmyPDF) and ask about the
resulting PDF.

## Ask from a script or an agent

Put the question on stdin. stdout carries the answer and nothing else:

```bash
answer=$(echo "which services failed?" | ollama run system.log 2>/dev/null)
```

Ask for a JSON answer in one shot:

```bash
ollama run notes.txt --format json "list every decision as a JSON array"
```

The exit code is 0 on success and 1 on any error. Notes, thinking and errors
go to stderr, so scripts can drop stderr. To answer with a different model set
`OLLAMA_FILE_MODEL`, as below.

## Make a big folder answer better

A question reads about 15–18 KB from a large file or folder. Four things help:

1. Use words that appear in the files or their paths (`walrus`, `loudness`).
   Words from the path, like `src/scoring.py`, count.
2. Keep a README at the top of the project: its first chunks are always
   included.
3. For a complete list, use `rg` or `grep` to find the matches, then ask the
   model to explain them:

   ```bash
   rg -n "failed" system.log | head -40
   ```

4. For one specific file, point at the file instead of the folder.

If the question is "does the file mention …", a "no" can mean "not in the
excerpts". The status line on stderr says how much was read.

## Keep something out of a folder

Inside a git repository, `.gitignore` decides: a file or folder listed there is
not read. Outside git, hidden files and the folders `node_modules`, `target`,
`dist`, `build`, `venv` and `__pycache__` are skipped. Lock files, source maps
and minified files are skipped everywhere.

## Use a different model

```bash
OLLAMA_FILE_MODEL=gpt-oss:latest ollama run notes.txt "why?"
```

`ollama ls` lists installed models. The defaults use `gpt-oss` for answers and
`glm-ocr` for images.

## Keep the real ollama

Nothing is installed over the real binary. `make install` only creates a link at
`~/.local/bin/ollama`. Remove it with `make uninstall`; `type -a ollama` then
shows only the real one.
