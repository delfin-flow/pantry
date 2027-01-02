default:
    @just --list

# --- quality gate -------------------------------------------------------------

# Full gate: format, lint, panic-free scan, tests.
check: fmt lint panic-free test

# --- individual stages ---------------------------------------------------------

# Format check (never mutates).
fmt:
    cargo fmt --all -- --check

# Clippy with warnings denied.
lint:
    cargo clippy --locked --offline --all-targets -- -D warnings

# Tests keep `unwrap` as their idiom, so the scan stops at each file's `#[cfg(test)]`
# module.
# Report production panic points (`unwrap`/`expect`/`panic!`/`todo!`/`unimplemented!`).
panic-free:
    #!/usr/bin/env bash
    set -euo pipefail
    hits="$(awk '
      FNR == 1 { in_tests = 0 }
      /^[[:space:]]*#\[cfg\(test\)\]/ { in_tests = 1 }
      /^[[:space:]]*(pub[[:space:]]+)?mod[[:space:]]+tests/ { in_tests = 1 }
      !in_tests && !/^[[:space:]]*\/\// && /\.unwrap\(\)|\.expect\(|panic!|todo!|unimplemented!/ { print FILENAME ":" FNR ": " $0 }
    ' $(find src -name '*.rs' | sort))"
    if [ -n "$hits" ]; then
        echo "panic points in production code:" >&2
        echo "$hits" >&2
        exit 1
    fi
    echo "panic-free: no production unwrap/expect/panic sites"

# Unit + binary contract tests (offline, hermetic fixture).
test:
    cargo test --locked --offline --all-targets

# Build the debug binary with the locked dependency set.
build:
    cargo build --locked --offline
