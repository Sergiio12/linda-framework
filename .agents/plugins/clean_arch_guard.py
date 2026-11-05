#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Open-Source Plugin: Clean Architecture Dependency Direction Guard.

Verifies that inner layers (`domain`, `application`) never depend on outer
layers (`infrastructure`, `presentation`, HTTP routers, or SQL drivers).
"""

from __future__ import annotations

import json
import pathlib
import re
import sys
from typing import Any, Dict, List

RE_USE = re.compile(r"^\s*(?:pub\s+)?use\s+([^;]+);")

DOMAIN_FORBIDDEN = (
    "crate::application",
    "crate::infrastructure",
    "crate::presentation",
    "axum",
    "sqlx",
    "linda::web",
    "tokio::net",
)

APPLICATION_FORBIDDEN = (
    "crate::infrastructure",
    "crate::presentation",
    "axum",
    "sqlx",
    "linda::web",
    "tokio::net",
)


def audit_directory(target: pathlib.Path) -> Dict[str, Any]:
    src = target / "src" if (target / "src").is_dir() else target
    checked_files = 0
    violations: List[Dict[str, Any]] = []

    for rs_file in sorted(src.rglob("*.rs")):
        rel = rs_file.relative_to(target).as_posix()
        layer = None
        if "/domain/" in f"/{rel}" or rel.endswith("domain.rs"):
            layer = "domain"
            forbidden = DOMAIN_FORBIDDEN
        elif "/application/" in f"/{rel}" or rel.endswith("application.rs"):
            layer = "application"
            forbidden = APPLICATION_FORBIDDEN
        else:
            continue

        checked_files += 1
        for line_no, line in enumerate(
            rs_file.read_text(encoding="utf-8", errors="replace").splitlines(),
            start=1,
        ):
            m = RE_USE.match(line)
            if not m:
                continue
            expr = m.group(1).strip()
            for fb in forbidden:
                if expr.startswith(fb):
                    violations.append(
                        {
                            "file": rel,
                            "line": line_no,
                            "layer": layer,
                            "forbidden_import": fb,
                            "statement": f"use {expr};",
                        }
                    )

    return {
        "target": str(target),
        "checked_inner_layer_files": checked_files,
        "compliant": len(violations) == 0,
        "violations": violations,
    }


def main() -> int:
    target = pathlib.Path(sys.argv[1]) if len(sys.argv) > 1 else pathlib.Path("examples/petclinic-rust")
    report = audit_directory(target.resolve())
    print(json.dumps(report, indent=2, ensure_ascii=False))
    return 0 if report["compliant"] else 1


if __name__ == "__main__":
    sys.exit(main())
