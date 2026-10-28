#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Open-Source Plugin: Rust REST Controller <-> Frontend Endpoint Parity Inspector."""

from __future__ import annotations

import json
import pathlib
import sys

AGENTS_DIR = pathlib.Path(__file__).resolve().parents[1]
sys.path.insert(0, str(AGENTS_DIR / "graph"))

from query import KnowledgeGraphClient  # noqa: E402


def inspect_parity() -> dict:
    client = KnowledgeGraphClient()
    endpoints = client.endpoints()
    with client._connect() as conn:
        calls = [
            dict(r)
            for r in conn.execute(
                """SELECT s.file_path AS frontend_file, t.name AS endpoint, e.evidence
                   FROM edges e
                   JOIN nodes s ON s.id = e.source_id
                   JOIN nodes t ON t.id = e.target_id
                   WHERE e.relation = 'CALLS_ENDPOINT'
                   ORDER BY t.name"""
            )
        ]
    return {
        "backend_endpoint_count": len(endpoints),
        "frontend_bound_calls": len(calls),
        "endpoints": endpoints,
        "frontend_bindings": calls,
    }


if __name__ == "__main__":
    print(json.dumps(inspect_parity(), indent=2, ensure_ascii=False))
