#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Open-Source Addon: DBeaver Multi-Engine & Knowledge Graph Workspace Generator.

Creates or updates `.dbeaver/data-sources.json` and `.dbeaver/project-description.xml`
with pre-configured connections for:
- Linda Local Knowledge Graph (`.agents/graph/knowledge_graph.sqlite`)
- Petclinic SQLite (`examples/petclinic-rust/petclinic.db`)
- Local Docker dev profiles for PostgreSQL, MySQL, MariaDB, MSSQL, and Oracle Free
No passwords are stored on disk (`save-password: false`).
"""

from __future__ import annotations

import argparse
import json
import pathlib
import sys

REPO_ROOT = pathlib.Path(__file__).resolve().parents[2]


def generate_dbeaver_bundle(root: pathlib.Path) -> pathlib.Path:
    dbeaver_dir = root / ".dbeaver"
    dbeaver_dir.mkdir(parents=True, exist_ok=True)

    graph_db = (root / ".agents/graph/knowledge_graph.sqlite").as_posix()
    petclinic_db = (root / "examples/petclinic-rust/petclinic.db").as_posix()

    payload = {
        "folders": {
            "Linda Knowledge Graph": {},
            "Linda SQL Engines": {},
        },
        "connections": {
            "linda-knowledge-graph-sqlite": {
                "provider": "sqlite",
                "driver": "sqlite_jdbc",
                "name": "Linda — Knowledge Graph (.agents)",
                "folder": "Linda Knowledge Graph",
                "save-password": False,
                "read-only": True,
                "configuration": {
                    "database": graph_db,
                    "url": f"jdbc:sqlite:{graph_db}",
                    "type": "dev",
                },
            },
            "linda-petclinic-sqlite": {
                "provider": "sqlite",
                "driver": "sqlite_jdbc",
                "name": "Linda — Petclinic SQLite (WAL)",
                "folder": "Linda SQL Engines",
                "save-password": False,
                "configuration": {
                    "database": petclinic_db,
                    "url": f"jdbc:sqlite:{petclinic_db}",
                    "type": "dev",
                },
            },
            "linda-local-postgres": {
                "provider": "postgresql",
                "driver": "postgres-jdbc",
                "name": "Linda — PostgreSQL 17",
                "folder": "Linda SQL Engines",
                "save-password": False,
                "configuration": {
                    "host": "localhost",
                    "port": "5432",
                    "database": "linda",
                    "url": "jdbc:postgresql://localhost:5432/linda",
                    "type": "dev",
                    "auth-model": "native",
                },
            },
            "linda-local-mysql": {
                "provider": "mysql",
                "driver": "mysql8",
                "name": "Linda — MySQL 8.4",
                "folder": "Linda SQL Engines",
                "save-password": False,
                "configuration": {
                    "host": "localhost",
                    "port": "3306",
                    "database": "linda",
                    "url": "jdbc:mysql://localhost:3306/linda",
                    "type": "dev",
                    "auth-model": "native",
                },
            },
            "linda-local-mariadb": {
                "provider": "mysql",
                "driver": "mariaDB",
                "name": "Linda — MariaDB 11.4",
                "folder": "Linda SQL Engines",
                "save-password": False,
                "configuration": {
                    "host": "localhost",
                    "port": "3306",
                    "database": "linda",
                    "url": "jdbc:mariadb://localhost:3306/linda",
                    "type": "dev",
                    "auth-model": "native",
                },
            },
            "linda-local-mssql": {
                "provider": "sqlserver",
                "driver": "mssql_jdbc_ms",
                "name": "Linda — SQL Server 2022 (Windows 10 / Docker)",
                "folder": "Linda SQL Engines",
                "save-password": False,
                "configuration": {
                    "host": "localhost",
                    "port": "1433",
                    "database": "linda",
                    "url": "jdbc:sqlserver://localhost:1433;databaseName=linda;trustServerCertificate=true",
                    "type": "dev",
                    "auth-model": "sqlserver_database",
                },
            },
            "linda-local-oracle": {
                "provider": "oracle",
                "driver": "oracle_thin",
                "name": "Linda — Oracle Database 23ai Free",
                "folder": "Linda SQL Engines",
                "save-password": False,
                "configuration": {
                    "host": "localhost",
                    "port": "1521",
                    "database": "FREEPDB1",
                    "url": "jdbc:oracle:thin:@//localhost:1521/FREEPDB1",
                    "type": "dev",
                    "auth-model": "oracle_native",
                },
            },
        },
    }

    ds_path = dbeaver_dir / "data-sources.json"
    ds_path.write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")

    xml = (
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        "<projectDescription>\n"
        "  <name>linda-framework</name>\n"
        "  <comment>Linda Framework Multi-Engine & Knowledge Graph DBeaver Workspace</comment>\n"
        "  <projects></projects>\n"
        "  <buildSpec></buildSpec>\n"
        "  <natures>\n"
        "    <nature>org.jkiss.dbeaver.DBeaverNature</nature>\n"
        "  </natures>\n"
        "</projectDescription>\n"
    )
    (dbeaver_dir / "project-description.xml").write_text(xml, encoding="utf-8")
    return ds_path


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--output-root", type=pathlib.Path, default=REPO_ROOT / ".agents/config/dbeaver-sample")
    args = parser.parse_args()
    out = generate_dbeaver_bundle(args.output_root.resolve())
    print(f"Wrote DBeaver workspace configuration to {out}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
