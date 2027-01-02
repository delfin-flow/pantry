# pantry quality gate — the cargo commands are the contract; just bundles them.

# Full local gate: formatting, lints, unit + binary contract tests (offline).
check: fmt lint test

fmt:
	cargo fmt --all -- --check

lint:
	cargo clippy --offline --all-targets -- -D warnings

test:
	cargo test --offline

build:
	cargo build --offline
