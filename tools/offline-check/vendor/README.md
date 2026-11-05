# Vendored proc-macro toolchain sources

The five registry crates `linda-macros` and `linda-autoconfigure-macros` need
to compile — `proc-macro2`, `quote`, `syn` (plus `unicode-ident`, which
`proc-macro2` resolves identifiers with) and `async-trait`, which the data
starter's `Repository` contract is written against — snapshotted here so the
offline harness can compile the **real** macro crates and typecheck their
expansions without touching the registry.

| Crate | Version | Upstream | License |
| --- | --- | --- | --- |
| unicode-ident | 1.0.14 | https://github.com/dtolnay/unicode-ident | MIT OR Apache-2.0 |
| proc-macro2 | 1.0.92 | https://github.com/dtolnay/proc-macro2 | MIT OR Apache-2.0 |
| quote | 1.0.38 | https://github.com/dtolnay/quote | MIT OR Apache-2.0 |
| syn | 2.0.90 | https://github.com/dtolnay/syn | MIT OR Apache-2.0 |
| async-trait | 0.1.83 | https://github.com/dtolnay/async-trait | MIT OR Apache-2.0 |

Only `src/` and the licence files are kept: `run.sh` compiles each crate with
bare `rustc` (see the "vendored chain" section there), so build scripts, tests
and READMEs would be dead weight. The pinned versions satisfy the workspace
manifest (`proc-macro2 = "1"`, `quote = "1"`, `syn = "2"` with `full` and
`extra-traits`, `async-trait = "0.1"`) and build on the MSRV 1.88.

Upgrade policy: these are build-time dependencies of the macros, not runtime
dependencies of the framework — bump them together with a workspace-wide
`cargo update` review, keeping the table above truthful.
