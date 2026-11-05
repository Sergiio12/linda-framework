#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Renders the registry-light generated mains into the offline harness output.

`crates/linda-cli/tests/render_main_templates.py` rebuilds every generated
`main.rs` from the template literals in `project.rs` — the same pieces, in the
same order, that `cargo linda new` writes. This dumper reuses that machinery
to drop the mains that need nothing from the registry (today: the `worker`
variant, which is pure `linda-core` + macros) where `run.sh` can compile them
against the real facade rlib, so the rendered text itself — not just its
syntax — has to be type-correct.

It also writes the two configuration files the same command drops next to the
main (`application.toml` and `application-dev.toml`), pulled from the same
`project.rs` literals: the main's `Environment::from_directory(".")` reads
exactly those files, and a harness test runs it inside this directory so the
generated project boots the way a freshly scaffolded one does.

Usage:

    python3 tools/offline-check/render_generated_mains.py <output-dir>
"""

from __future__ import annotations

import importlib.util
import re
import sys
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
RENDERER = REPO_ROOT / "crates" / "linda-cli" / "tests" / "render_main_templates.py"
PROJECT_RS = REPO_ROOT / "crates" / "linda-cli" / "src" / "project.rs"

# The mains this dumper may render, and why. A variant only belongs here when
# every import it carries resolves on the harness's real rlib chain (core,
# macros, autoconfigure, data) without a registry crate: `data` and friends
# need `linda::web` (Axum), `data-sqlx` needs SQLx, and the actuator variants
# need both plus the actuator starter — those stay covered by the workspace
# build in CI.
REGISTRY_LIGHT_MAINS = {
    "worker": "pure core + macros: environment, logging, binding, context start",
}

# The name and port `cargo linda new` would use: the worker opens no port, but
# `application.toml` carries the server table anyway and the harness renders
# what the command writes, not what the variant happens to use.
PROJECT_NAME = "worker"
SERVER_PORT = "8080"


def load_renderer():
    spec = importlib.util.spec_from_file_location("render_main_templates", RENDERER)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def unescape(rust_literal: str) -> str:
    """Turns the escapes that can appear in these literals into text."""
    return rust_literal.replace("\\n", "\n").replace('\\"', '"').replace("\\\\", "\\")


def generated_configuration() -> tuple[str, str]:
    """The `application.toml` / `application-dev.toml` pair for a worker.

    Both texts come from the literals in `project.rs` — the base
    `application_config` format string and the `[application] profile = "dev"`
    push that closes `dev_config` (a worker has no database and no actuator,
    so nothing else is appended) — so the harness runs the main against the
    same bytes a generated project reads, placeholders filled the way
    `cargo linda new` fills them.
    """
    source = PROJECT_RS.read_text(encoding="utf-8")
    application = re.search(
        r'let mut application_config = format!\(\s*"((?:[^"\\]|\\.)*)"', source
    )
    # `dev_config` gets two push_str calls; the refresh-interval one is
    # actuator-only, so the pair this dumper wants is the literal that carries
    # the `[application]` table every profile file ends with.
    dev = next(
        (
            literal
            for literal in re.findall(
                r'dev_config\.push_str\("((?:[^"\\]|\\.)*)"\)', source
            )
            if "[application]" in literal
        ),
        None,
    )
    if application is None or dev is None:
        raise SystemExit(
            "project.rs no longer carries the application.toml literals where "
            "this dumper expects them; update it alongside project.rs"
        )
    application_toml = (
        unescape(application.group(1))
        .replace("{name}", PROJECT_NAME)
        .replace("{server_port}", SERVER_PORT)
    )
    dev_toml = unescape(dev)
    return application_toml, dev_toml


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    out_dir = Path(sys.argv[1])
    out_dir.mkdir(parents=True, exist_ok=True)
    renderer = load_renderer()
    for variant, why in REGISTRY_LIGHT_MAINS.items():
        rendered = renderer.build(variant)
        target = out_dir / f"{variant}.rs"
        target.write_text(rendered, encoding="utf-8")
        print(f"rendered {variant} ({why}): {len(rendered.splitlines())} lines -> {target}")
    application_toml, dev_toml = generated_configuration()
    (out_dir / "application.toml").write_text(application_toml, encoding="utf-8")
    (out_dir / "application-dev.toml").write_text(dev_toml, encoding="utf-8")
    print(f"rendered application.toml / application-dev.toml -> {out_dir}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
