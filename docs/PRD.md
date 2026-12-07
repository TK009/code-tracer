# PRD: `trace` — Compact CLI Traceability Tool

A high-assurance-style traceability tool that derives a node-edge graph from
source artifacts (markdown requirements and code/test comments), enforces
authoring discipline, and answers audit-shaped queries. Distributed as a
single Rust binary; the graph lives in a gitignored SQLite cache and is
recomputed incrementally on every invocation.

The PRD itself uses `REQ-` headings the tool is designed to parse — the
document is meant to be scannable by the very binary it specifies.

## Problem Statement

Engineers in regulated and safety-adjacent domains (avionics, automotive,
medical, security-critical software) need to demonstrate that every
requirement is implemented and verified, that no code is unjustified, and that
changes can be traced through the graph. Existing traceability tools
(DOORS, Polarion, Jama) are heavyweight, server-bound, and detached from the
source tree — links rot the moment code is renamed, and authoring lives
outside the developer's editor. Lighter alternatives either require manual
maintenance of a separate manifest (drifts immediately) or extract
nothing meaningful from the code itself.

Developers want a tool that:

- Lives next to the source, like `cargo` or `eslint`.
- Treats the codebase as the source of truth — links are authored where
  the code is, not in a parallel database.
- Produces auditor-shaped reports (`unverified requirements`, `orphan code`,
  end-to-end traces) without ceremony.
- Stays out of the way during work-in-progress development but tightens up
  for CI gating.
- Installs as a single binary, no runtime, no server.

## Solution

A single static Rust binary, `trace`, that:

1. **Derives the graph** from the working tree on every invocation:
   - Markdown headings of the form `# REQ-042: Title` define `Requirement`
     nodes (and similarly `DES-`, `TST-` for design and test). Prefix → kind
     is configurable.
   - Code/test comments containing `<verb> ID-pattern` (e.g.
     `// implements REQ-042`, `# verifies REQ-042`) define edges. The
     "node" the edge originates from is the comment's *target line* — the
     next non-comment, non-blank line below the comment (or the comment's
     own line if the comment is inline).
   - When no explicit verb is present, a default verb is chosen by the
     containing file's classification: tests default to `verifies`, code
     defaults to `implements`, anything else becomes `refers_to`. `refines`
     and `depends_on` require an explicit verb.

2. **Stores the derived graph in `.trace/cache.db`** (SQLite, WAL mode,
   gitignored). Cache is rebuilt from the working tree, so it never needs
   to be committed and never causes merge conflicts.

3. **Re-scans incrementally**: a `(size, mtime)` fingerprint pre-filters
   files; a content hash settles the few suspected changes. In a git repo,
   the tool unions `git diff` + `git status` to reduce the candidate set
   further. Sub-second on typical repos.

4. **Exposes seven subcommands** that answer the questions a developer and
   an auditor actually ask: `check`, `show`, `path`, `orphans`, `export`,
   `force-rescan`, `init`. Bare `trace` prints help (or an onboarding screen for
   empty graphs).

5. **Enforces authoring discipline** through a fixed error catalog (dangling
   references, duplicate definitions, ambiguous code references, refines
   cycles, unknown verbs, type-mismatched edges) and a configurable warning
   catalog (unverified-with-code, orphan code/design/test, dangling
   `refers_to`).

The tool refuses to be a database. The codebase is the database; the cache
is an index.

## User Stories

1. As a developer working on a safety-critical feature, I want to mark which
   requirement my code implements with a one-line comment, so that I don't
   have to context-switch to a separate tool to keep traceability current.
2. As a developer, I want my test files to be automatically associated with
   the requirements they verify when I mention the requirement ID, so that
   adding a test is sufficient to satisfy verification traceability.
3. As a tech lead, I want to run a single command in CI that fails the
   build when traceability is broken (dangling references, duplicate
   definitions, cycles), so that the trace graph cannot regress silently.
4. As an auditor, I want to ask "what verifies REQ-042?" and get every
   verifying test along with its file location, so that I can sample
   coverage without spelunking through the repo.
5. As an auditor, I want to list every requirement that has implementing
   code but no verifying test, so that I can identify gaps in verification
   coverage during a review.
6. As a developer, I want to see every edge into and out of a single node
   with file locations, so that I can understand how a requirement is
   covered without grepping.
7. As a developer, I want unambiguous file-level error messages when I
   reference a function name that matches multiple lines, so that I can
   either qualify the reference, switch to an inline comment, or enable
   tree-sitter.
8. As a developer onboarding to a new repo, I want a friendly first-run
   message that tells me exactly what to type next, so that I am not faced
   with an empty graph and no obvious path forward.
9. As a developer, I want the tool to work without committing anything to
   the repository other than (optionally) a `trace.toml`, so that I don't
   inflict trace artifacts on my git history.
10. As a developer, I want my requirements to live in markdown documents I
    already maintain, so that I'm not authoring traceability in a parallel
    system.
11. As a tech lead, I want to promote individual warnings to errors via
    config, so that safety-critical projects can enforce strict gating
    while hobby projects stay permissive.
12. As an auditor, I want to export the full graph as JSON or DOT, so that
    I can run my own analyses or generate diagrams for certification
    artifacts.
13. As a developer in a non-git checkout (e.g. a downloaded tarball), I
    want the tool to still work, so that I'm not blocked by infrastructure
    assumptions.
14. As a CI engineer, I want a single fast-running command that returns a
    non-zero exit on traceability errors, so that I don't need to write
    a CI wrapper.
15. As a developer doing impact analysis, I want to ask which nodes a
    given node reaches via `depends_on` edges, so that I can scope a
    change.
16. As a developer, I want code references to functions to be resolved by
    full-word match against the saved target line, so that renames don't
    silently break links — they produce a loud `DANGLING_REF` instead.
17. As a project lead, I want to see how many nodes and edges and issues
    exist after every command, so that I have a running sense of the
    project's traceability state.
18. As a developer, I want the tool's output to be ASCII-only and
    grep-friendly (file:line on every line), so that it composes with my
    editor and shell pipelines.
19. As a tool author, I want the tool to dogfood itself — its own PRD
    contains `REQ-` headings parseable by the tool — so that the tool is
    validated against a real document from day one.
20. As a developer, I want bare `trace` to be safe and read-only (just
    print help), so that I don't accidentally trigger an expensive scan or
    write by tab-completing the binary name.

## Requirements

The numbered REQ headings below are the formal requirements. Each is also a
node the tool itself will recognize when scanning this file.

### REQ-001: Graph derivation from source

The tool derives the trace graph from working-tree files on every
invocation. The cache is an index, not a source of truth. Editing files
and re-running the tool is the only way to change the graph.

### REQ-002: Markdown headings define nodes

A markdown heading of the form `^#+\s+(<prefix>-<id>)(\s*[:—–-]\s*(.*))?\s*$`
defines a node whose kind is determined by the prefix. Title is the heading
text after the optional separator. Heading level is preserved as a node
attribute but has no semantic effect.

### REQ-003: Configurable prefix to kind mapping

The mapping from ID prefix (e.g. `REQ`) to node kind (e.g. `requirement`) is
configured in `trace.toml` under `[ids.prefixes]`. Defaults are
`REQ=requirement`, `DES=design`, `TST=test`. Unknown prefixes are silently
skipped (they may be ticket numbers from other systems).

### REQ-004: Case-sensitive uppercase IDs

The prefix must be uppercase. `req-042` does not match `REQ-042` and is not
recognized. This is intentional to keep IDs visually distinctive and to
prevent collisions with everyday identifiers.

### REQ-005: Code and test nodes are implicit

Code and test nodes are not authored as headings. They are materialized
when a comment in a code or test file references a node. Their identity is
`code:<path>:<target_line_number>`, and the target line's verbatim content
is saved as the node's display text.

### REQ-006: Target-line attachment rule

For a comment in a non-markdown file, the comment's "target line" is the
next non-comment, non-blank line below it; or, for an inline comment, the
comment's own line.

### REQ-007: Verb resolution

Edge verb resolution proceeds top-down: (1) explicit verb in the comment;
(2) `verifies` if the file matches the `tests` glob; (3) `implements` if
the file matches the `code` glob; (4) `refers_to` if the mention is in a
markdown body (not a heading); (5) heading mentions are node definitions,
not edges. `refines` and `depends_on` require an explicit verb.

### REQ-008: Comment-syntax table

Comment delimiters per file extension are configured in `[comments]`.
Built-in defaults cover Rust, Python, Go, TypeScript, JavaScript, C/C++,
Java, Markdown. Unknown extensions trigger `MISSING_COMMENT_SYNTAX`
(default warn) and fall back to raw-text scanning.

### REQ-009: Function-name code references

A reference of the form `code:<file>:<name>` is resolved by full-word
regex match against the saved `line_content` of all code nodes from
`<file>`. Multiple matches → `AMBIG_CODE_REF` error listing every
candidate with file, line, and line content, plus the three-option
remediation message.

### REQ-010: Tree-sitter is opt-in

Function-level parsing via tree-sitter is gated behind
`[tree_sitter] enable = true`. The default uses the comment-syntax table
and target-line heuristic, which is sufficient for ~95% of cases.

When tree-sitter is enabled, mentions are detected by walking comment
AST nodes; string literals, raw-string blocks, and other non-comment
regions are not scanned. The heuristic path's regex scan does match
comment-shaped content inside strings (e.g. `"// implements REQ-1"` in
a test fixture), so toggling `enable = true` can cause such mentions
to disappear. This is the intended precision improvement, not a
regression — flag any genuine mention that lived in a string literal
as a separate bug.

### REQ-011: SQLite cache at `.trace/cache.db`

The derived graph is stored in `.trace/cache.db` with WAL mode,
synchronous=NORMAL, busy_timeout=5000. The `.trace/` directory is
gitignored. Schema includes `files`, `nodes`, `edges`, `ref_resolutions`,
`issues`, `meta`, all with `src_file`-keyed cascading deletes.

### REQ-012: Atomic per-file contribution replacement

Within a single SQLite transaction, the scanner deletes a file's full
existing contributions (via `ON DELETE CASCADE` from the `files` row)
and inserts the freshly parsed contributions. Re-scanning the same file
is idempotent. Readers see either the pre-scan or post-scan state, never
a partial state.

### REQ-013: Incremental scan with fingerprint table

On each run, the scanner enumerates candidates (via the walk or git fast
path), then for each candidate compares `(size, mtime)` against the
`files` table. On mismatch it computes a `blake3` hash; if the hash also
mismatches, the file is re-parsed.

### REQ-014: Git fast path with graceful fallback

In a git repo, candidate files are reduced via the union of
`git diff --name-only <last_scanned_commit> HEAD` and
`git status --porcelain`, intersected with scan globs. If
`last_scanned_commit` is no longer reachable (rebase, force-push), a
full walk is performed. Outside a git repo, the walk uses
`ignore` + `.gitignore` patterns when present.

### REQ-015: Six subcommands

The CLI exposes exactly six subcommands: `force-rescan`, `check`, `show`,
`path`, `orphans`, `export`. Bare `trace` prints help (or the onboarding
screen if the graph is empty). Every command except `force-rescan` runs
an incremental scan before producing output.

### REQ-016: `check` is the CI gate

`trace check` runs the validation rule set and exits non-zero on any
error (or any warning when `--fail-on-warnings` is set). Output is one
issue per line, `file:line` first, severity column, terse message.
Errors are not configurable down to warnings.

### REQ-017: Issue code catalog

Errors (fixed): `DANGLING_REF`, `DUP_DEF`, `AMBIG_CODE_REF`,
`UNKNOWN_VERB`, `TYPE_MISMATCH`, `REFINES_CYCLE`, `BAD_CONFIG`,
`UNSUPPORTED_ID`. Configurable warnings (default warn, promotable to
error): `UNVERIFIED_WITH_CODE`, `ORPHAN_CODE`, `ORPHAN_DESIGN`,
`ORPHAN_TEST`, `DANGLING_REFERS_TO`, `MISSING_COMMENT_SYNTAX`.
Silent-by-default: `CASE_MISMATCH`, `SKIPPED_PREFIX`, surfaced by
`trace check --show-skipped`.

### REQ-018: Orphan query semantics

A node is an "orphan" (per its kind) when no forward path through the
trace spine edges (`implements`, `verifies`) reaches a `Requirement`.
For requirements, orphan means no incoming `verifies` despite incoming
`implements` (the `UNVERIFIED_WITH_CODE` rule). `trace orphans` accepts
`--kind=<node-type>`, `--without=<node-type>`, and `--unreferenced`.

### REQ-019: Path query semantics

`trace path <FROM> <TO>` performs bounded DFS over an undirected view of
the graph, restricted to the trace-spine edge kinds by default (`refines`,
`implements`, `verifies`). All simple paths are returned, sorted by
length, capped by `--max-depth` (default 8) and a print cap (default 10,
removed by `--all`). `<TO>` accepts kind wildcards like `'TST-*'`.

### REQ-020: Refines forms a DAG

`refines` edges must form a DAG. A cycle is reported as `REFINES_CYCLE`
and is always an error. Cycle detection runs on every `check`.

### REQ-021: Edge endpoint type schema

Each edge kind has fixed endpoint-kind expectations. `refines` is
requirement-to-requirement; `implements` is code/design-to-requirement
(or code-to-design); `verifies` is test-to-requirement (or test-to-code);
`depends_on` is code-to-code; `refers_to` is unrestricted. Violations are
`TYPE_MISMATCH` errors.

### REQ-022: `trace.toml` is optional

Running with no `trace.toml` uses built-in defaults. `trace init` writes
a minimal starter file. `BAD_CONFIG` fires before any scan if the file is
malformed.

### REQ-023: Configurable severity promotion only

Warning-level rules can be promoted to error via `[check]` entries.
Error-level rules cannot be relaxed.

### REQ-024: ASCII-only output

Human output uses ASCII only: `<-`, `->`, `--`, plain quotes. The arrow
tip (`<-` or `->`) appears to the left of the edge verb. Every output
line ends with a `file:line` location where applicable, for editor
navigation.

### REQ-025: JSON output across all commands

Every command accepts `--format=human|json` (default `human`). JSON
shape mirrors the logical structure of the human output. The summary
line is suppressed in JSON mode.

### REQ-026: Onboarding for empty graphs

Bare `trace` in a repo with zero defined nodes prints an onboarding
screen with concrete next-step examples (define a REQ, reference it,
re-run). Bare `trace` in a non-empty repo prints help.

### REQ-027: Concurrency policy

SQLite WAL mode. Writers serialize with `BEGIN IMMEDIATE`; a 5-second
busy timeout absorbs realistic contention. If any command's scan
completes but cannot commit within the busy timeout, the command fails
loudly. No degraded read-only fallback — outputs always reflect a
freshly committed scan of the current working tree.

### REQ-028: No external state

The tool writes nothing outside the repository's `.trace/` directory.
No `~/.config/trace`, no telemetry, no first-run prompts.

### REQ-029: Self-hosting (dogfood)

This PRD is itself a valid input to the tool. Scanning the repo must
materialize a `Requirement` node for each `### REQ-NNN:` heading in
`docs/PRD.md`.

### REQ-030: Default orphans is auditor-shaped per-node coverage

`trace orphans` invoked without `--kind`, `--without`, or `--unreferenced`
answers the bidirectional traceability questions an auditor asks. Over the
directed spine edges (`verifies`, `implements`, `refines`) a node is orphan
when:

- It is a `Requirement` that no `Test` reaches via outgoing spine edges
  (directly, or transitively through implementing code/design or refined
  requirements) — "every requirement must be verified."
- It is a `Test` whose outgoing spine edges never reach a `Requirement` —
  "every test must justify its existence."
- It is a `Code` or `Design` node whose outgoing spine edges never reach a
  `Requirement` — "every code/design artifact must trace to a requirement."

Shared components do not count: verification must directly target the
node. Per-node "show me the verification chain for REQ-N" is the job of
`trace path`; graph-integrity findings (dangling refs, duplicate
definitions, cycles) belong to `trace check`. The flag-driven `orphans`
modes (`--kind`, `--without`, `--unreferenced`) are unchanged.

### REQ-031: Opt-in hyphenated id tails

By default the id tail after the prefix is one word of `[A-Za-z0-9_]`,
so `REQ-1-x` reads as `REQ-1`. With `[ids] hyphenated_tail = true` the
tail is one or more such words joined by single hyphens, and
`REQ-app-MAP-260-11` is one id in headings and in mentions. Punctuation
after the id, a trailing hyphen included, is not part of it, and neither
is a parenthesised suffix such as `(c)`. In a heading a hyphen separates
the title only after whitespace (`### REQ-app-MAP-260 - Title`); `:` and
the dashes `—` and `–` separate it as before. A range written with a
hyphen (`REQ-app-MAP-260-270`) reads as one id, so prose writes ranges
with an en dash or as a list.

## Implementation Decisions

**Language and distribution.** Rust, distributed as a single static binary.
Crates: `clap` (derive), `rusqlite` (bundled), `ignore`, `regex`,
`blake3`, `globset`, `toml`, `serde`/`serde_json`, `git2`. Optional
`tree-sitter` behind a Cargo feature flag.

**Module decomposition.** Eleven modules; seven deep, four shallow.

Deep modules — pure, typed in/out, no I/O except `store`:

- `config` — loads and validates `trace.toml`, computes `config_hash`.
  Interface: `Config::load(path) -> Result<Config>`.
- `parse` — given a path, source bytes, and a comment-syntax entry,
  returns the file's contributions (nodes defined, edges authored, parse
  issues). No DB, no filesystem.
- `resolve` — resolves a `code:file:name` reference to a concrete code
  node ID via full-word regex over candidate line content. Emits
  `AMBIG_CODE_REF` on multiple matches.
- `store` — owns the SQLite schema, migrations, WAL setup, and atomic
  per-file contribution replacement. Hides SQL from the rest of the
  binary. Methods: `replace_file(...)`, `get_node`, `query_*`.
- `check` — runs the full validation rule set against a read-only store
  handle. Returns a typed `Vec<Issue>`.
- `query` — implements `show`, `path` (bounded DFS), and `orphans` as
  pure functions over a store handle.
- `render` — formats typed records into bytes for human or JSON output.
  Owns column widths, truncation, color handling.

Shallow modules — orchestration, light tests only:

- `walk` — gitignore + scan globs + optional `git diff` fast path.
- `fingerprint` — `(size, mtime, blake3)` comparison.
- `scan` — conductor for walk → fingerprint → parse → resolve → store
  within one SQLite transaction.
- `cli` — `clap`-derive entry point, dispatch, `init`, onboarding screen.

**Storage schema.** Six tables in `.trace/cache.db`: `files` (fingerprint
table), `nodes` (with `def_file` FK), `edges` (with `src_file` FK and
composite PK including `src_file`/`src_line`), `ref_resolutions`
(per-source-file resolution cache), `issues` (regenerated per scan,
keyed by `file`), `meta` (`schema_version`, `last_scanned_commit`,
`config_hash`). `ON DELETE CASCADE` from `files` provides atomic per-file
replacement: deleting the `files` row drops every dependent record.

**Configuration model.** `trace.toml` is the single config file with
sections `[scan]`, `[classify]`, `[ids]`, `[verbs]`, `[comments]`,
`[check]`, `[tree_sitter]`. Empty file is valid; all keys have defaults.
A `config_hash` over the resolved config is stored in `meta`; mismatch
on startup forces a full rescan because classification can change.

**Verb resolution rule** (see REQ-007). Implemented in `parse` as a
five-step lookup: explicit verb → test-file default → code-file default
→ markdown-body default → heading-definition. `refines` and
`depends_on` reject step 2–4 fallbacks and require an explicit verb.

**Reference resolution and ambiguity**. `code:file:name` references are
resolved by full-word regex (`\bname\b`) over the `line_content` of all
code nodes from `file`. Multiple matches → `AMBIG_CODE_REF` with all
candidates listed plus the three-option remediation message ("either
follow ref-before-function convention, change to an inline comment, or
enable tree-sitter in config"). Successful resolutions are cached in
`ref_resolutions` for speedup; cache is invalidated per source file.

**Issue severity model.** Errors are fixed and not configurable down;
warnings are listed in `[check]` and can be promoted to error.
`--fail-on-warnings` is a global flag on `check` that promotes every
warning at runtime without touching config.

**Output shape.** Two-space indent, no boxes or ASCII art, lowercase
section labels, `(none)` for empty sections so absence is visible.
Arrows: `<-` or `->` to the left of the verb. Each output line ends
with `file:line` for editor jump. Summary line (`scanned N files in Xs,
Y nodes, Z edges, W issues`) on stderr, suppressible with `--quiet`,
omitted in `--format=json`.

**Concurrency.** SQLite WAL with `busy_timeout=5000`. All writers use
`BEGIN IMMEDIATE` to fail fast on contention rather than work-then-fail.
No external lockfile. NFS is unsupported (documented).

**No `INFO` severity.** The `issues` table is for things requiring
attention. Statistical "I did some work" output goes to stderr behind
`--verbose`.

**Schema for `path` results.** Path uniqueness is by node sequence, not
edge sequence — when two distinct `implements` edges produce the same
two-node hop, the path appears once. Per-edge detail surfaces only in
`trace show <node>`.

## Testing Decisions

**Good tests cover external behavior.** Every deep module is tested at
its public interface (`Config::load`, `parse(...)`, `resolve(...)`,
`Store::replace_file`, `check(&Store)`, `query::show/path/orphans`,
`render::human/json`). No tests assert on internal struct shapes,
private helpers, or SQL statements directly.

**Per-deep-module test approach.**

- `config` — table-driven: a corpus of `trace.toml` snippets (valid and
  invalid) and the `Config` or `BAD_CONFIG` that should result. One
  test per supported config knob.
- `parse` — fixture-driven against `tests/fixtures/parse/*` (small
  source files in each supported language, each paired with a golden
  JSON of expected nodes/edges/issues). One test per verb-resolution
  branch (explicit verb, test default, code default, markdown body,
  heading definition, `refines`/`depends_on` requiring explicit verb,
  unknown-verb error).
- `resolve` — unit tests for unique match, ambiguous match (with the
  three-option remediation message asserted verbatim), no match,
  case-sensitivity.
- `store` — integration tests against an in-memory SQLite (`:memory:`).
  Verifies cascading delete on `files` removal, transactional
  per-file replacement (no partial state visible mid-transaction), WAL
  setup pragmas, schema migration from version N to N+1, busy-timeout
  behavior under simulated contention.
- `check` — fixture-driven trace graphs (built directly via `Store`
  test helpers) producing each issue code. One test per issue in
  `REQ-017`. Cycle detection tested with a 3-node cycle, a self-loop,
  and a non-cycle graph as the negative case.
- `query` — fixture graphs covering `show` (incoming/outgoing/issues
  sections), `path` (single path, multiple paths, no path,
  `--max-depth` cap, wildcard target), `orphans` (each
  `--kind`/`--without` combination).
- `render` — golden-file tests for human and JSON output of every
  command's typed record. Snapshot diffs surface formatting
  regressions cheaply.

**End-to-end smoke test.** One integration test exercises the full
pipeline: a tiny fixture repo under `tests/fixtures/e2e/` containing a
markdown requirement, a code file implementing it, and a test verifying
it. The test runs `trace check` via `assert_cmd` and asserts exit code
0 and the expected one-line `0 issues` summary, then mutates the test
file to remove the `verifies` comment and asserts `UNVERIFIED_WITH_CODE`
fires.

**Dogfood test.** A test scans this PRD (`docs/PRD.md`) and asserts the
expected `REQ-NNN` set is materialized as `requirement` nodes with
correct titles. Functions as both an executable spec check and an
example of the tool consuming real markdown.

**Shallow modules.** `walk`, `fingerprint`, `scan`, `cli` get light
smoke tests only — they're orchestration over already-tested deep
modules.

**Prior art.** No existing tests in this greenfield repo. The
fixture-and-golden-file pattern mirrors how `rustfmt`, `clippy`, and
`tree-sitter` grammars test parsers; the `assert_cmd` + in-memory
SQLite pattern is standard in the Rust CLI ecosystem.

## Out of Scope

- **A GUI or TUI.** Pipe `trace export json` to whatever interactive
  tool you prefer.
- **Multi-repo / federated graphs.** v1 is single-repo.
- **A server / sync daemon.** No background processes; every command
  is a one-shot.
- **Authoring assistance (autocomplete, inline lint).** Editor
  integration is left to editor plugins consuming `trace export json`.
- **NFS support.** SQLite WAL on NFS is unsafe; we document the
  limitation rather than work around it.
- **Manual graph editing.** No `trace add` / `trace link`. Mutations
  happen by editing files.
- **History / time-travel queries on the graph.** The cache is rebuilt
  per scan; running the tool at past commits is the way to see past
  graph states.
- **Tree-sitter integration as the default.** Available behind a Cargo
  feature flag and a config switch, but not on the v1 default install
  path.
- **Network features**: no remote requirements, no JIRA sync, no
  webhook posting.
- **Telemetry of any kind.**

## Further Notes

- **Self-bootstrap.** REQ-029 makes this PRD the first input the tool
  is validated against. Implementing the parser is incomplete until
  scanning `docs/PRD.md` materializes the full requirement set.
- **Versioning.** Pre-1.0 the schema may change; on schema-version
  mismatch the cache is automatically rebuilt. After 1.0 schema
  migrations become explicit and tested.
- **Performance budget.** Sub-second incremental scan on repos up to
  ~10k files is the target. Beyond that, profiling-driven optimizations
  (parallel parsing, mmap for hashing) are fair game but out of scope
  for v1.
- **Future work likely on the path:** tree-sitter as default for
  precise function-level Code nodes; `trace impact <file>` as a
  first-class change-impact subcommand; SARIF output for CI
  integration; LSP server mode for editor integrations.
- **Compactness target.** ~3,000–4,000 lines of Rust. Anything beyond
  warrants questioning whether a feature belongs in v1.
