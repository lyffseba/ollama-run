#!/usr/bin/env python3
"""Offline tests of the built command. A small fake server stands in for Ollama."""
from __future__ import annotations

import fcntl
import json
import os
import pty
import select
import subprocess
import tempfile
import termios
import threading
import time
import unittest
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

CLI = Path(__file__).resolve().parents[1] / "target" / "release" / "ollama"


class FakeOllama(BaseHTTPRequestHandler):
    def do_GET(self):
        self.reply({"models": [{"name": "taken:latest"}]})

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        self.server.requests.append(body)
        if body["messages"][-1]["content"] == "slow":
            time.sleep(3)
        if body.get("stream") is False:
            self.reply({"message": {"content": "text from the image"}, "done": True})
        else:
            self.reply(
                {"message": {"content": "forty"}},
                {"message": {"content": "-two"}},
                {"done": True, "done_reason": "stop"},
            )

    def reply(self, *events):
        try:
            self.send_response(200)
            self.end_headers()
            for event in events:
                self.wfile.write(json.dumps(event).encode() + b"\n")
        except ConnectionError:
            pass  # the command hung up, as it should after Ctrl+C

    def log_message(self, *args):
        pass


class Terminal:
    """Runs a command in a terminal of its own, like a person would."""

    def __init__(self, args, **options):
        self.fd, inner = pty.openpty()
        self.seen = b""
        self.process = subprocess.Popen(
            args, stdin=inner, stdout=inner, stderr=inner, start_new_session=True,
            preexec_fn=lambda: fcntl.ioctl(0, termios.TIOCSCTTY, 0), **options,
        )
        os.close(inner)

    def close(self):
        self.process.kill()
        self.process.wait()
        os.close(self.fd)

    def send(self, text):
        os.write(self.fd, text.encode())

    def wait_for(self, text, seconds=5.0):
        end = time.monotonic() + seconds
        while text.encode() not in self.seen:
            left = end - time.monotonic()
            if left <= 0 or not select.select([self.fd], [], [], left)[0]:
                raise AssertionError(f"{text!r} did not appear in {self.seen!r}")
            self.seen += os.read(self.fd, 4096)
        self.seen = self.seen.split(text.encode(), 1)[1]

    def forget(self):
        """Drop everything printed so far."""
        while select.select([self.fd], [], [], 0.2)[0]:
            os.read(self.fd, 4096)
        self.seen = b""


class TestCommand(unittest.TestCase):
    def setUp(self):
        self.server = ThreadingHTTPServer(("127.0.0.1", 0), FakeOllama)
        self.server.requests = []
        threading.Thread(target=self.server.serve_forever, daemon=True).start()
        self.addCleanup(self.server.server_close)
        self.addCleanup(self.server.shutdown)

        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.dir = Path(tmp.name)
        self.write("real/ollama", '#!/bin/sh\necho "real: $*"\nexit 7\n').chmod(0o755)
        self.write("notes.txt", "the answer is 42\n")

        self.env = dict(os.environ, TERM="xterm-256color")
        self.env.pop("OLLAMA_FILE_MODEL", None)
        self.env["OLLAMA_HOST"] = f"127.0.0.1:{self.server.server_port}"
        # Our own folder comes first, so this also proves it never calls itself.
        self.env["PATH"] = f"{CLI.parent}:{self.dir / 'real'}:/usr/bin:/bin"

    def write(self, name, text):
        path = self.dir / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
        return path

    def ollama(self, *args, stdin=""):
        return subprocess.run(
            [str(CLI), *args],
            cwd=self.dir, env=self.env, input=stdin, capture_output=True, text=True, timeout=30,
        )

    def sent(self, request=0):
        """The system message and the last user message of a request."""
        messages = self.server.requests[request]["messages"]
        return messages[0]["content"], messages[-1]["content"]

    # --- the real ollama ---

    def test_everything_else_reaches_the_real_ollama(self):
        for args in (["ls"], ["run", "gpt-oss", "hello there"], ["run", "--verbose", "missing.txt"], ["run", "-h"]):
            with self.subTest(args=args):
                result = self.ollama(*args)
                self.assertEqual(result.stdout, f"real: {' '.join(args)}\n")
                self.assertEqual(result.returncode, 7)
        self.assertEqual(self.server.requests, [])

    def test_installed_model_wins_over_a_file_with_the_same_name(self):
        self.write("taken", "a file")
        self.assertEqual(self.ollama("run", "taken").stdout, "real: run taken\n")

    def test_folder_without_a_slash_is_a_model_name(self):
        self.assertEqual(self.ollama("run", "real").stdout, "real: run real\n")

    # --- files ---

    def test_small_file_is_sent_whole(self):
        result = self.ollama("run", "notes.txt", "what is the answer?")
        self.assertEqual((result.returncode, result.stdout), (0, "forty-two\n"))
        system, question = self.sent()
        self.assertIn("the answer is 42", system)
        self.assertEqual(question, "what is the answer?")

    def test_large_file_sends_the_matching_part(self):
        lines = [f"row {n} nothing to see" for n in range(1, 10_001)]
        lines[7_002] = "the backup disk is named walrus"
        self.write("big.log", "\n".join(lines))
        result = self.ollama("run", "big.log", "what is the backup disk called?")
        _, prompt = self.sent()
        self.assertIn("walrus", prompt)
        self.assertLess(len(prompt), 22_000)
        self.assertIn("KB of", result.stderr)

    def test_image_is_read_by_the_ocr_model_first(self):
        (self.dir / "shot.png").write_bytes(b"\x89PNG\0")
        self.ollama("run", "shot.png", "what does it say?")
        ocr = self.server.requests[0]
        self.assertEqual(ocr["model"], "glm-ocr")
        self.assertTrue(ocr["messages"][0]["images"])
        self.assertIn("text from the image", self.sent(1)[0])

    # --- folders ---

    def test_folder_lists_its_files_and_skips_downloads(self):
        self.write("app/README.md", "An app about sea animals.\n")
        self.write("app/src/animals.py", "def feed_walrus(): ...\n")
        self.write("app/node_modules/junk.js", "walrus junk\n")
        self.write("app/package-lock.json", "{}\n")
        self.ollama("run", "app/", "who feeds the walrus?")
        system, _ = self.sent()
        self.assertIn("src/animals.py\n", system)
        self.assertIn("feed_walrus", system)
        self.assertNotIn("junk", system)
        self.assertNotIn("package-lock", system)

    def test_folder_follows_gitignore(self):
        self.write("app/main.py", "print('hi')\n")
        self.write("app/.gitignore", "private.txt\n")
        self.write("app/private.txt", "do not read this\n")
        subprocess.run(["git", "init", "-q", str(self.dir / "app")], check=True)
        self.ollama("run", "app/", "what is here?")
        system, _ = self.sent()
        self.assertIn("main.py", system)
        self.assertNotIn("do not read this", system)

    def test_large_folder_points_to_file_and_lines(self):
        for n in range(40):
            self.write(f"app/part_{n}.txt", "nothing to see here\n" * 100)
        self.write("app/deep/animals.txt", "filler\n" * 50 + "the walrus eats at noon\n")
        self.ollama("run", "app/", "when does the walrus eat?")
        _, prompt = self.sent()
        self.assertIn("[deep/animals.txt lines 1-51]", prompt)
        self.assertIn("eats at noon", prompt)

    # --- questions, flags, errors ---

    def test_question_can_come_from_stdin(self):
        self.ollama("run", "notes.txt", stdin="what is the answer?")
        self.assertEqual(self.sent()[1], "what is the answer?")

    def test_flags(self):
        self.ollama("run", "--keepalive", "10m", "--think=high", "notes.txt", "why?", "--format", "json")
        body = self.server.requests[0]
        self.assertEqual((body["keep_alive"], body["think"], body["format"]), ("10m", "high", "json"))

    def test_clear_errors(self):
        (self.dir / "program").write_bytes(b"\x7fELF\0\0")
        self.write("empty.txt", "\n\n")
        (self.dir / "nothing").mkdir()
        for args, message in (
            (["run", "program", "hi"], "binary file"),
            (["run", "empty.txt", "hi"], "no text found"),
            (["run", "nothing/", "hi"], "no text files found"),
            (["run", "notes.txt"], "no question given"),
            (["run", "notes.txt", "hi", "--voice", "x"], "--voice does not work with a file"),
        ):
            with self.subTest(args=args):
                result = self.ollama(*args)
                self.assertEqual((result.returncode, result.stdout), (1, ""))
                self.assertIn(message, result.stderr)

    def test_chat_notices_edits_and_stops_on_ctrl_c(self):
        chat = Terminal([str(CLI), "run", "notes.txt"], cwd=self.dir, env=self.env)
        self.addCleanup(chat.close)
        chat.wait_for(">>> ")
        chat.send("first\r")
        chat.wait_for("forty-two")
        chat.wait_for(">>> ")

        self.write("notes.txt", "the answer is 43\n")
        chat.send("second\r")
        chat.wait_for("[changed: notes.txt]")
        chat.wait_for("forty-two")
        chat.wait_for(">>> ")
        self.assertIn("the answer is 43", self.sent(1)[0])

        chat.send("slow\r")
        while len(self.server.requests) < 3:
            time.sleep(0.01)
        chat.forget()
        chat.send("\x03")
        chat.wait_for(">>> ", seconds=1)

        chat.send("/bye\r")
        self.assertEqual(chat.process.wait(5), 0)


if __name__ == "__main__":
    unittest.main()
