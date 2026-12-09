# trace

A compact CLI traceability tool that derives a graph from markdown
requirements and code/test comments, caches it in SQLite, and answers
auditor-shaped questions.

See [`docs/PRD.md`](docs/PRD.md) for the full specification (31 requirements).

## What it does

- **Requirements live in markdown.** Headings like `### REQ-042: Title`
  become nodes; you don't author traceability in a parallel system.
- **Code and test links are comments.** `// implements REQ-042` in a
  source file and `// verifies REQ-042` in a test file form the spine.
- **`trace check`** is a CI gate. It exits non-zero on any
  `DANGLING_REF`, `DUP_DEF` (one id defined by two headings, anywhere in
  the repo), `TYPE_MISMATCH`, `REFINES_CYCLE`, etc.
- **`trace orphans`** is the auditor view. Requirements with implementing
  code but no verifying test surface as `UNVERIFIED_WITH_CODE`.

## Install

```sh
cargo install --path .
```

For the optional precision improvement (skips IDs inside Rust string
literals via tree-sitter):

```sh
cargo install --path . --features tree-sitter
```

## Quick start

```sh
trace init           # write a starter trace.toml
trace check          # validate the graph (CI gate)
trace show REQ-1     # inspect a single node
trace path REQ-1 'TST-*'
trace orphans
trace export --kind json
trace force-rescan
```

Bare `trace` prints onboarding hints when the graph is empty; otherwise it
prints help.

## How edges are built

| Comment                              | Verb resolution                       |
| ------------------------------------ | ------------------------------------- |
| `// implements REQ-1`                | explicit                              |
| `// REQ-1` in `src/**`               | defaults to `implements`              |
| `// REQ-1` in `tests/**`             | defaults to `verifies`                |
| `REQ-1` in markdown body             | defaults to `refers_to`               |
| `// refines REQ-2`                   | `refines` / `depends_on` need explicit |

The target of a comment edge is the next non-comment, non-blank line.
Inline trailing comments target their own line.

## Configuration

`trace.toml` is optional. Defaults handle Rust/TS/JS/Go/Java/C/C++/Python.
Common knobs:

```toml
[scan]
include = ["**/*"]
exclude = ["target/**", "node_modules/**"]

[ids]
hyphenated_tail = false   # true: REQ-app-MAP-260-11 is one id

[ids.prefixes]
REQ = "requirement"
DES = "design"
TST = "test"

[check]
promote = { UNVERIFIED_WITH_CODE = "error" }

[tree_sitter]
enable = true   # requires the `tree-sitter` Cargo feature
```

An id is an uppercase prefix from `[ids.prefixes]`, a hyphen, and a
tail of `[A-Za-z0-9_]`: `REQ-042`, `REQ-PFT_1_3`. The id ends at the
first other character, so `REQ-PFT_1_3(c)` cites `REQ-PFT_1_3` and
`REQ-app-MAP-260` reads as `REQ-app`. Projects whose ids have more
hyphen-joined words set `hyphenated_tail = true`; then
`REQ-app-MAP-260-11` is one id, trailing punctuation and `(c)` suffixes
still end it, and a heading title after a hyphen needs a space before
the hyphen (`### REQ-app-MAP-260 - Title`). A hyphenated range such as
`REQ-app-MAP-260-270` then reads as one id; write ranges with an en
dash or as a list.

## Status

Self-hosting: this repo's own `trace.toml` enables tree-sitter and
`trace check` passes with 0 errors. See `docs/PRD.md` for the spec
mapped to 31 requirements.

## License

[MIT](LICENSE.md)
