.PHONY: build run test check fmt clippy

build:
	cargo build

run:
	cargo run -- --root ../materiale

test:
	cargo test

check:
	cargo check

fmt:
	cargo fmt

clippy:
	cargo clippy --all-targets
