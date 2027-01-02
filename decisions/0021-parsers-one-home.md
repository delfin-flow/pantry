# 0021 — Parsers: one bounded TOML parser, one fail-closed JSON reader

- **Date:** 2027-01-02
- **Status:** current · clarifies 0003

## Decision

- **One TOML parser** lives in `domain/toml.rs` and is used by the feed definitions, the
  host config and the profiles. It is a bounded subset (tables, keys, basic/literal and
  multiline strings with escapes, booleans, arrays) and rejects duplicate keys, unknown
  syntax and trailing garbage uniformly — one fail-closed rule for every caller.
- **One JSON reader** lives in `domain/json.rs` and is used by every `soar … -j` consumer.
  It validates structure and truncation and fails closed (`Result`), returning `Err` for
  malformed or unsupported input instead of best-effort guessing. String escapes are
  decoded (including `\uXXXX`), and field lookup happens on parsed objects, not on a
  substring search of the text.

Both stay std-only (decision 0003).

## Why

The review (AR-31, AR-32) found three ad-hoc TOML/config parsers with different
fail-closed rules and a `jsonlite` reader that searched for substrings and could misread
malformed `soar` output without an error.

## Consequences

- Schema wrappers (`FeedDef::parse`, config `parse`, profile `parse`) keep their own
  semantic validation and error messages on top of the shared parser.
- Malformed/truncated/escape tests live with the shared parsers; schema tests stay with the
  models.
