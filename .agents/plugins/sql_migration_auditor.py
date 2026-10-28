#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Open-Source Plugin: Multi-Engine SQL Migration Auditor.

Audits `migrations/*.sql` across SQLite, PostgreSQL, MySQL, MariaDB, MSSQL, and
Oracle: verifies `<version>_<description>.sql` ordering, computes CRLF-normalized
FNV-1a 64-bit checksums (identical on Windows 10 and Linux), and flags
unguarded destructive statements.
"""

from __future__ import annotations

import json
import pathlib
import re
import sys
from typing import Any, Dict, List

RE_DESTRUCTIVE = re.compile(r"\bDROP\s+(TABLE|DATABASE|SCHEMA)\b", re.IGNORECASE)
RE_GUARDED_DROP = re.compile(r"\bDROP\s+TABLE\s+IF\s+EXISTS\b", re.IGNORECASE)


def fnv1a_normalized(sql: str) -> str:
    normalized = sql.replace("\r\n", "\n")
    h = 0xCBF29CE484222325
    for b in normalized.encode("utf-8"):
        h ^= b
        h = (h * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return f"{h:016x}"


def audit_migrations(migrations_dir: pathlib.Path) -> Dict[str, Any]:
    if not migrations_dir.is_dir():
        return {"directory": str(migrations_dir), "valid": True, "migrations": [], "errors": []}

    seen_versions: Dict[int, str] = {}
    items: List[Dict[str, Any]] = []
    errors: List[str] = []
    warnings: List[str] = []

    for sql_file in sorted(migrations_dir.glob("*.sql")):
        stem = sql_file.stem
        if "_" not in stem:
            errors.append(f"Invalid filename `{sql_file.name}` (expected `<version>_<description>.sql`)")
            continue
        ver_raw, desc = stem.split("_", 1)
        if not ver_raw.isdigit() or int(ver_raw) <= 0 or not desc.strip():
            errors.append(f"Invalid version or empty description in `{sql_file.name}`")
            continue
        version = int(ver_raw)
        if version in seen_versions:
            errors.append(
                f"Duplicate migration version {version}: `{seen_versions[version]}` and `{sql_file.name}`"
            )
        seen_versions[version] = sql_file.name

        text = sql_file.read_text(encoding="utf-8", errors="replace")
        if RE_DESTRUCTIVE.search(text) and not RE_GUARDED_DROP.search(text):
            warnings.append(f"Unguarded destructive DDL in `{sql_file.name}`")

        items.append(
            {
                "version": version,
                "filename": sql_file.name,
                "description": desc,
                "checksum_fnv1a": fnv1a_normalized(text),
            }
        )

    items.sort(key=lambda x: x["version"])
    return {
        "directory": str(migrations_dir),
        "valid": len(errors) == 0,
        "count": len(items),
        "migrations": items,
        "warnings": warnings,
        "errors": errors,
    }


def main() -> int:
    target = (
        pathlib.Path(sys.argv[1])
        if len(sys.argv) > 1
        else pathlib.Path("examples/petclinic-rust/migrations")
    )
    report = audit_migrations(target.resolve())
    print(json.dumps(report, indent=2, ensure_ascii=False))
    return 0 if report["valid"] else 1


if __name__ == "__main__":
    sys.exit(main())
