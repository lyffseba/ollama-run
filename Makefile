LINK := $(HOME)/.local/bin/ollama

build:
	cargo build --release

fmt-check:
	cargo fmt --all -- --check

lint:
	cargo clippy --all-targets -- -D warnings

test: build
	cargo test --quiet
	python3 -m unittest discover -s tests

check: fmt-check lint test

# A link, not a copy: if this folder moves, the shell falls back to the real ollama.
install: build
	mkdir -p $(dir $(LINK))
	ln -sfn $(CURDIR)/target/release/ollama $(LINK)

uninstall:
	rm -f $(LINK)

.PHONY: build fmt-check lint test check install uninstall
