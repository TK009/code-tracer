# trace

Compact CLI traceability tool. See `docs/PRD.md` for the full specification.

## Install

    cargo install --path .

## Usage

    trace init           # write a starter trace.toml
    trace check          # validate the graph (CI gate)
    trace show REQ-1     # inspect a single node
    trace path REQ-1 TST-*
    trace orphans
    trace export --kind json
