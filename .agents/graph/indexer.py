#!/usr/bin/env python3
"""Linda Framework — Deterministic Local Knowledge Graph Indexer.

Builds `.agents/graph/knowledge_graph.sqlite` and `.agents/graph/knowledge_graph.json`
using only the Python 3.11+ standard library (`sqlite3`, `tomllib`, `re`, `json`,
`pathlib`) so it runs natively on Windows 10, Linux, and macOS without external
network downloads.
"""

from __future__ import annotations

import argparse
import json
import pathlib
import re
import sqlite3
import sys
import tomllib
from dataclasses import dataclass, field
from typing import Dict, List, Optional, Set, Tuple

REPO_ROOT = pathlib.Path(__file__).resolve().parents[2]
GRAPH_DIR = pathlib.Path(__file__).resolve().parent
SCHEMA_SQL = GRAPH_DIR / "schema.sql"
DEFAULT_SQLITE = GRAPH_DIR / "knowledge_graph.sqlite"
DEFAULT_JSON = GRAPH_DIR / "knowledge_graph.json"

EXCLUDED_DIRS = {
    ".git",
    "target",
    "node_modules",
    "dist",
    ".angular",
    "coverage",
    "__pycache__",
    ".linda-tools",
}

RE_PUB_ITEM = re.compile(
    r"^\s*(pub(?:\([^)]+\))?\s+)?(?:async\s+)?(?:const\s+)?(struct|enum|trait|fn|type)\s+([A-Za-z_][A-Za-z0-9_]*)"
)
RE_IMPL_TRAIT = re.compile(
    r"^\s*impl(?:<[^>]+>)?\s+([A-Za-z0-9_:]+)(?:<[^>]+>)?\s+for\s+([A-Za-z_][A-Za-z0-9_]*)"
)
RE_PROC_MACRO = re.compile(
    r"^\s*#\[(proc_macro_attribute|proc_macro_derive|proc_macro)(?:\(([^)]*)\))?\]"
)
RE_REST_CONTROLLER = re.compile(r'^\s*#\[(?:linda::)?rest_controller\("([^"]*)"\)\]')
RE_HTTP_ROUTE = re.compile(
    r'^\s*#\[(get|post|put|delete|patch)\("([^"]*)"\)\]'
)
RE_INJECT_FIELD = re.compile(
    r"^\s*(?:pub\s+)?([A-Za-z_][A-Za-z0-9_]*)\s*:\s*(?:Arc<\s*)?([A-Za-z_][A-Za-z0-9_]*)"
)
RE_USE_STMT = re.compile(r"^\s*(?:pub\s+)?use\s+([^;]+);")
RE_SQL_TABLE = re.compile(
    r"CREATE\s+TABLE(?:\s+IF\s+NOT\s+EXISTS)?\s+[`\"'\[]?([A-Za-z_][A-Za-z0-9_]*)[`\"'\]]?",
    re.IGNORECASE,
)
RE_TS_API_CALL = re.compile(
    r"this\.http\.(get|post|put|delete|patch)\b[^(]*\(\s*[`'\"]([^`'\"]+)[`'\"]"
)


@dataclass
class NodeRecord:
    id: str
    kind: str
    name: str
    qualified: str
    crate_name: str
    layer: str
    file_path: str
    line_number: int = 1
    visibility: str = "private"
    signature: str = ""
    properties: Dict[str, str] = field(default_factory=dict)


@dataclass
class EdgeRecord:
    source_id: str
    target_id: str
    relation: str
    weight: int = 1
    evidence: str = ""


@dataclass
class LayerViolation:
    crate_name: str
    file_path: str
    line_number: int
    from_layer: str
    forbidden: str
    statement: str


def normalize_rel(path: pathlib.Path, root: pathlib.Path) -> str:
    return path.resolve().relative_to(root.resolve()).as_posix()


def classify_layer(crate_name: str, rel_path: str) -> str:
    parts = rel_path.split("/")
    if parts[0] == "examples" and len(parts) > 1 and "angular" in parts[1]:
        return "frontend"
    if parts[0] == "crates":
        if crate_name.endswith("-macros"):
            return "proc-macro"
        if crate_name in ("linda-cli", "cargo-linda"):
            return "cli"
        if crate_name.startswith("linda-starter-"):
            return "framework-starter"
        return "framework-core"
    if "/domain/" in rel_path or rel_path.endswith("/domain.rs"):
        return "domain"
    if "/application/" in rel_path or rel_path.endswith("/application.rs"):
        return "application"
    if "/infrastructure/" in rel_path or rel_path.endswith("/infrastructure.rs"):
        return "infrastructure"
    if "/presentation/" in rel_path or rel_path.endswith("/presentation.rs"):
        return "presentation"
    return "composition-root"


class KnowledgeGraphBuilder:
    def __init__(self, root: pathlib.Path) -> None:
        self.root = root.resolve()
        self.nodes: Dict[str, NodeRecord] = {}
        self.edges: Set[Tuple[str, str, str, int, str]] = set()
        self.violations: List[LayerViolation] = []
        self.symbol_index: Dict[str, List[str]] = {}
        self.endpoint_index: Dict[Tuple[str, str], str] = {}

    def add_node(self, node: NodeRecord) -> None:
        self.nodes[node.id] = node
        self.symbol_index.setdefault(node.name, []).append(node.id)

    def add_edge(
        self,
        source_id: str,
        target_id: str,
        relation: str,
        weight: int = 1,
        evidence: str = "",
    ) -> None:
        if source_id in self.nodes and target_id in self.nodes and source_id != target_id:
            self.edges.add((source_id, target_id, relation, weight, evidence))

    def build(self) -> None:
        crates = self._discover_crates()
        self._index_crates_and_dependencies(crates)
        for crate_name, crate_dir in sorted(crates.items()):
            self._index_rust_sources(crate_name, crate_dir)
            self._index_sql_migrations(crate_name, crate_dir)
        self._index_angular_frontend()
        self._resolve_deferred_links()

    def _discover_crates(self) -> Dict[str, pathlib.Path]:
        discovered: Dict[str, pathlib.Path] = {}
        for manifest in sorted(self.root.rglob("Cargo.toml")):
            if any(part in EXCLUDED_DIRS for part in manifest.parts):
                continue
            rel = normalize_rel(manifest, self.root)
            if rel == "Cargo.toml":
                continue
            data = tomllib.loads(manifest.read_text(encoding="utf-8"))
            pkg = data.get("package")
            if pkg and "name" in pkg:
                discovered[pkg["name"]] = manifest.parent
        return discovered

    def _index_crates_and_dependencies(
        self, crates: Dict[str, pathlib.Path]
    ) -> None:
        manifest_cache: Dict[str, dict] = {}
        for crate_name, crate_dir in sorted(crates.items()):
            manifest_path = crate_dir / "Cargo.toml"
            rel = normalize_rel(manifest_path, self.root)
            data = tomllib.loads(manifest_path.read_text(encoding="utf-8"))
            manifest_cache[crate_name] = data
            pkg = data.get("package", {})
            features = sorted(data.get("features", {}).keys())
            node_id = f"crate:{crate_name}"
            props = {
                "version": str(pkg.get("version", "0.1.0")),
                "manifest": rel,
            }
            if features:
                props["features"] = ",".join(features)
            self.add_node(
                NodeRecord(
                    id=node_id,
                    kind="crate",
                    name=crate_name,
                    qualified=crate_name,
                    crate_name=crate_name,
                    layer=classify_layer(crate_name, rel),
                    file_path=rel,
                    line_number=1,
                    visibility="pub",
                    signature=f"crate {crate_name}",
                    properties=props,
                )
            )

        for crate_name, data in sorted(manifest_cache.items()):
            src_id = f"crate:{crate_name}"
            for section in ("dependencies", "dev-dependencies", "build-dependencies"):
                deps = data.get(section, {})
                for dep_key, dep_val in sorted(deps.items()):
                    pkg_name = (
                        dep_val.get("package", dep_key)
                        if isinstance(dep_val, dict)
                        else dep_key
                    )
                    target_id = f"crate:{pkg_name}"
                    if target_id in self.nodes:
                        self.add_edge(
                            src_id,
                            target_id,
                            "DEPENDS_ON",
                            weight=1 if section == "dependencies" else 2,
                            evidence=section,
                        )

    def _index_rust_sources(self, crate_name: str, crate_dir: pathlib.Path) -> None:
        src_dir = crate_dir / "src"
        if not src_dir.is_dir():
            return
        deferred_traits: List[Tuple[str, str, str]] = []
        deferred_injects: List[Tuple[str, str, str]] = []

        for rs_file in sorted(src_dir.rglob("*.rs")):
            rel = normalize_rel(rs_file, self.root)
            layer = classify_layer(crate_name, rel)
            mod_stem = rs_file.relative_to(src_dir).with_suffix("").as_posix().replace("/", "::")
            if mod_stem in ("lib", "main"):
                qualified_mod = crate_name.replace("-", "_")
            elif mod_stem.endswith("::mod"):
                qualified_mod = f"{crate_name.replace('-', '_')}::{mod_stem[:-5]}"
            else:
                qualified_mod = f"{crate_name.replace('-', '_')}::{mod_stem}"

            mod_id = f"module:{crate_name}:{rel}"
            self.add_node(
                NodeRecord(
                    id=mod_id,
                    kind="module",
                    name=rs_file.stem,
                    qualified=qualified_mod,
                    crate_name=crate_name,
                    layer=layer,
                    file_path=rel,
                    line_number=1,
                    visibility="pub",
                    signature=f"mod {qualified_mod}",
                )
            )
            self.add_edge(f"crate:{crate_name}", mod_id, "CONTAINS", evidence=rel)

            lines = rs_file.read_text(encoding="utf-8", errors="replace").splitlines()
            pending_macro: Optional[str] = None
            controller_prefix: Optional[str] = None
            pending_route: Optional[Tuple[str, str, int]] = None
            pending_inject = False
            current_struct_id: Optional[str] = None

            for idx, line in enumerate(lines, start=1):
                stripped = line.strip()
                if stripped.startswith("//"):
                    continue

                use_m = RE_USE_STMT.match(line)
                if use_m:
                    use_expr = use_m.group(1).strip()
                    self._check_clean_layer_import(
                        crate_name, rel, idx, layer, use_expr, mod_id
                    )

                pm = RE_PROC_MACRO.match(line)
                if pm:
                    pending_macro = pm.group(1)
                    continue

                rc = RE_REST_CONTROLLER.match(line)
                if rc:
                    controller_prefix = rc.group(1)
                    continue

                rt = RE_HTTP_ROUTE.match(line)
                if rt and controller_prefix is not None:
                    pending_route = (rt.group(1).upper(), rt.group(2), idx)
                    continue

                if stripped == "#[inject]":
                    pending_inject = True
                    continue

                if pending_inject and current_struct_id is not None:
                    inj = RE_INJECT_FIELD.match(line)
                    if inj:
                        deferred_injects.append(
                            (current_struct_id, inj.group(2), f"{rel}:{idx}")
                        )
                    pending_inject = False

                imp = RE_IMPL_TRAIT.match(line)
                if imp:
                    trait_name = imp.group(1).split("::")[-1]
                    type_name = imp.group(2)
                    deferred_traits.append((crate_name, type_name, trait_name))

                item = RE_PUB_ITEM.match(line)
                if item:
                    vis_raw, kind_kw, item_name = item.groups()
                    vis = "pub" if vis_raw else "private"
                    kind_map = {
                        "struct": "struct",
                        "enum": "enum",
                        "trait": "trait",
                        "fn": "macro" if pending_macro else "function",
                        "type": "type_alias",
                    }
                    node_kind = kind_map[kind_kw]
                    qualified = f"{qualified_mod}::{item_name}"
                    item_id = f"{node_kind}:{crate_name}:{rel}:{item_name}:{idx}"
                    sig = stripped.rstrip("{").strip()
                    self.add_node(
                        NodeRecord(
                            id=item_id,
                            kind=node_kind,
                            name=item_name,
                            qualified=qualified,
                            crate_name=crate_name,
                            layer=layer,
                            file_path=rel,
                            line_number=idx,
                            visibility=vis,
                            signature=sig[:160],
                        )
                    )
                    self.add_edge(mod_id, item_id, "DEFINES", evidence=f"{rel}:{idx}")
                    if kind_kw == "struct":
                        current_struct_id = item_id
                    pending_macro = None

                    if pending_route and kind_kw == "fn" and controller_prefix is not None:
                        method, sub_path, route_line = pending_route
                        full_path = self._join_http_path(controller_prefix, sub_path)
                        ep_id = f"endpoint:{crate_name}:{method}:{full_path}"
                        self.add_node(
                            NodeRecord(
                                id=ep_id,
                                kind="endpoint",
                                name=f"{method} {full_path}",
                                qualified=f"{crate_name} {method} {full_path}",
                                crate_name=crate_name,
                                layer="presentation",
                                file_path=rel,
                                line_number=route_line,
                                visibility="pub",
                                signature=f"{method} {full_path} -> {item_name}",
                                properties={"method": method, "path": full_path},
                            )
                        )
                        self.add_edge(
                            item_id, ep_id, "EXPOSES_ENDPOINT", evidence=f"{rel}:{route_line}"
                        )
                        norm_path = re.sub(r":[A-Za-z_][A-Za-z0-9_]*", ":param", full_path)
                        self.endpoint_index[(method, norm_path)] = ep_id
                        pending_route = None

        self._deferred_traits = getattr(self, "_deferred_traits", []) + deferred_traits
        self._deferred_injects = getattr(self, "_deferred_injects", []) + deferred_injects

    @staticmethod
    def _join_http_path(prefix: str, sub: str) -> str:
        base = "/" + prefix.strip("/") if prefix.strip("/") else ""
        tail = sub.strip("/")
        if not tail:
            return base or "/"
        return f"{base}/{tail}"

    def _check_clean_layer_import(
        self,
        crate_name: str,
        rel_path: str,
        line_no: int,
        layer: str,
        use_expr: str,
        mod_id: str,
    ) -> None:
        head = use_expr.split("::")[0].strip()
        target_crate = head.replace("_", "-")
        if f"crate:{target_crate}" in self.nodes and target_crate != crate_name:
            self.add_edge(
                mod_id,
                f"crate:{target_crate}",
                "IMPORTS",
                evidence=f"{rel_path}:{line_no}",
            )

        if layer == "domain":
            forbidden_prefixes = (
                "crate::infrastructure",
                "crate::presentation",
                "crate::application",
                "axum",
                "sqlx",
                "linda::web",
            )
            for fb in forbidden_prefixes:
                if use_expr.startswith(fb):
                    self.violations.append(
                        LayerViolation(
                            crate_name=crate_name,
                            file_path=rel_path,
                            line_number=line_no,
                            from_layer=layer,
                            forbidden=fb,
                            statement=f"use {use_expr};",
                        )
                    )
        elif layer == "application":
            forbidden_prefixes = (
                "crate::infrastructure",
                "crate::presentation",
                "axum",
                "sqlx",
                "linda::web",
            )
            for fb in forbidden_prefixes:
                if use_expr.startswith(fb):
                    self.violations.append(
                        LayerViolation(
                            crate_name=crate_name,
                            file_path=rel_path,
                            line_number=line_no,
                            from_layer=layer,
                            forbidden=fb,
                            statement=f"use {use_expr};",
                        )
                    )

    def _index_sql_migrations(self, crate_name: str, crate_dir: pathlib.Path) -> None:
        mig_dir = crate_dir / "migrations"
        if not mig_dir.is_dir():
            return
        for sql_file in sorted(mig_dir.glob("*.sql")):
            rel = normalize_rel(sql_file, self.root)
            mig_id = f"migration:{crate_name}:{sql_file.name}"
            sql_text = sql_file.read_text(encoding="utf-8", errors="replace")
            tables = sorted(set(RE_SQL_TABLE.findall(sql_text)))
            self.add_node(
                NodeRecord(
                    id=mig_id,
                    kind="migration",
                    name=sql_file.name,
                    qualified=f"{crate_name}::{sql_file.name}",
                    crate_name=crate_name,
                    layer="infrastructure",
                    file_path=rel,
                    line_number=1,
                    visibility="pub",
                    signature=f"SQL migration ({', '.join(tables) or 'DDL'})",
                    properties={"tables": ",".join(tables)},
                )
            )
            self.add_edge(f"crate:{crate_name}", mig_id, "MIGRATES_TABLE", evidence=rel)

    def _index_angular_frontend(self) -> None:
        ng_src = self.root / "examples/petclinic-angular/src"
        if not ng_src.is_dir():
            return
        for ts_file in sorted(ng_src.rglob("*.ts")):
            if ts_file.name.endswith(".spec.ts"):
                continue
            rel = normalize_rel(ts_file, self.root)
            svc_id = f"angular_service:petclinic-angular:{rel}"
            self.add_node(
                NodeRecord(
                    id=svc_id,
                    kind="angular_service",
                    name=ts_file.stem,
                    qualified=f"petclinic-angular::{ts_file.stem}",
                    crate_name="petclinic-angular",
                    layer="frontend",
                    file_path=rel,
                    line_number=1,
                    visibility="pub",
                    signature=f"TypeScript module {ts_file.name}",
                )
            )
            text = ts_file.read_text(encoding="utf-8", errors="replace")
            url_consts: Dict[str, str] = {}
            for cm in re.finditer(
                r"readonly\s+([A-Za-z0-9_]+)\s*=\s*`\$\{this\.apiBaseUrl\}(/[^`]+)`",
                text,
            ):
                url_consts[cm.group(1)] = f"/api/v1{cm.group(2)}"
            for hm in re.finditer(
                r"this\.http\.(get|post|put|delete|patch)(?:<[^>]+>)?\(\s*([^,)]+)",
                text,
            ):
                method = hm.group(1).upper()
                arg_expr = hm.group(2).strip()
                resolved: Optional[str] = None
                if arg_expr.startswith("this.") and arg_expr[5:] in url_consts:
                    resolved = url_consts[arg_expr[5:]]
                elif arg_expr.startswith("`") and arg_expr.endswith("`"):
                    inner = arg_expr[1:-1]
                    for cname, cval in url_consts.items():
                        inner = inner.replace(f"${{this.{cname}}}", cval)
                    inner = inner.replace("${this.apiBaseUrl}", "/api/v1")
                    resolved = re.sub(r"\$\{[^}]+\}", ":param", inner)
                elif (arg_expr.startswith("'") and arg_expr.endswith("'")) or (
                    arg_expr.startswith('"') and arg_expr.endswith('"')
                ):
                    resolved = arg_expr[1:-1]
                if resolved:
                    ep_id = self.endpoint_index.get((method, resolved))
                    if ep_id:
                        self.add_edge(
                            svc_id,
                            ep_id,
                            "CALLS_ENDPOINT",
                            evidence=f"{method} {resolved}",
                        )

    def _resolve_deferred_links(self) -> None:
        for crate_name, type_name, trait_name in getattr(self, "_deferred_traits", []):
            type_ids = [
                nid
                for nid in self.symbol_index.get(type_name, [])
                if self.nodes[nid].crate_name == crate_name
            ]
            trait_ids = [
                nid
                for nid in self.symbol_index.get(trait_name, [])
                if self.nodes[nid].kind == "trait"
            ]
            for src in type_ids:
                for dst in trait_ids:
                    self.add_edge(src, dst, "IMPLEMENTS_TRAIT", evidence=f"{type_name}: {trait_name}")

        for struct_id, target_type, evidence in getattr(self, "_deferred_injects", []):
            for dst in self.symbol_index.get(target_type, []):
                if self.nodes[dst].kind in ("struct", "trait", "type_alias"):
                    self.add_edge(struct_id, dst, "INJECTS", evidence=evidence)

    def write_sqlite(self, db_path: pathlib.Path) -> None:
        db_path.parent.mkdir(parents=True, exist_ok=True)
        if db_path.exists():
            db_path.unlink()
        conn = sqlite3.connect(str(db_path))
        try:
            conn.executescript(SCHEMA_SQL.read_text(encoding="utf-8"))
            conn.executemany(
                "INSERT INTO metadata(key, value) VALUES (?, ?)",
                [
                    ("project", "linda-framework"),
                    ("schema_version", "1.0.0"),
                    ("node_count", str(len(self.nodes))),
                    ("edge_count", str(len(self.edges))),
                    ("layer_violations", str(len(self.violations))),
                ],
            )
            for node in sorted(self.nodes.values(), key=lambda n: n.id):
                conn.execute(
                    """INSERT INTO nodes(id, kind, name, qualified, crate_name, layer,
                       file_path, line_number, visibility, signature)
                       VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)""",
                    (
                        node.id,
                        node.kind,
                        node.name,
                        node.qualified,
                        node.crate_name,
                        node.layer,
                        node.file_path,
                        node.line_number,
                        node.visibility,
                        node.signature,
                    ),
                )
                for prop, val in sorted(node.properties.items()):
                    conn.execute(
                        "INSERT INTO node_properties(node_id, prop, val) VALUES (?, ?, ?)",
                        (node.id, prop, val),
                    )
            for src, dst, rel, weight, ev in sorted(self.edges):
                conn.execute(
                    """INSERT OR IGNORE INTO edges(source_id, target_id, relation, weight, evidence)
                       VALUES (?, ?, ?, ?, ?)""",
                    (src, dst, rel, weight, ev),
                )
            for v in self.violations:
                conn.execute(
                    """INSERT INTO layer_violations(crate_name, file_path, line_number,
                       from_layer, forbidden, statement) VALUES (?, ?, ?, ?, ?, ?)""",
                    (
                        v.crate_name,
                        v.file_path,
                        v.line_number,
                        v.from_layer,
                        v.forbidden,
                        v.statement,
                    ),
                )
            conn.commit()
        finally:
            conn.close()

    def write_json(self, json_path: pathlib.Path) -> None:
        json_path.parent.mkdir(parents=True, exist_ok=True)
        counts_by_kind: Dict[str, int] = {}
        counts_by_layer: Dict[str, int] = {}
        for n in self.nodes.values():
            counts_by_kind[n.kind] = counts_by_kind.get(n.kind, 0) + 1
            counts_by_layer[n.layer] = counts_by_layer.get(n.layer, 0) + 1
        counts_by_rel: Dict[str, int] = {}
        for _, _, rel, _, _ in self.edges:
            counts_by_rel[rel] = counts_by_rel.get(rel, 0) + 1

        payload = {
            "project": "linda-framework",
            "schema_version": "1.0.0",
            "summary": {
                "total_nodes": len(self.nodes),
                "total_edges": len(self.edges),
                "layer_violations": len(self.violations),
                "nodes_by_kind": dict(sorted(counts_by_kind.items())),
                "nodes_by_layer": dict(sorted(counts_by_layer.items())),
                "edges_by_relation": dict(sorted(counts_by_rel.items())),
            },
            "crates": [
                {
                    "id": n.id,
                    "name": n.name,
                    "layer": n.layer,
                    "manifest": n.file_path,
                    "properties": n.properties,
                }
                for n in sorted(self.nodes.values(), key=lambda x: x.name)
                if n.kind == "crate"
            ],
            "endpoints": [
                {
                    "id": n.id,
                    "name": n.name,
                    "crate": n.crate_name,
                    "file": f"{n.file_path}:{n.line_number}",
                    "handler": n.signature,
                }
                for n in sorted(self.nodes.values(), key=lambda x: x.name)
                if n.kind == "endpoint"
            ],
            "crate_edges": [
                {"from": s, "to": t, "relation": r, "evidence": ev}
                for (s, t, r, _, ev) in sorted(self.edges)
                if s.startswith("crate:") and t.startswith("crate:")
            ],
            "violations": [v.__dict__ for v in self.violations],
        }
        json_path.write_text(
            json.dumps(payload, indent=2, ensure_ascii=False) + "\n",
            encoding="utf-8",
        )


def main(argv: Optional[List[str]] = None) -> int:
    parser = argparse.ArgumentParser(description="Index Linda Framework into a local knowledge graph.")
    parser.add_argument("--root", type=pathlib.Path, default=REPO_ROOT)
    parser.add_argument("--sqlite", type=pathlib.Path, default=DEFAULT_SQLITE)
    parser.add_argument("--json", type=pathlib.Path, default=DEFAULT_JSON)
    args = parser.parse_args(argv)

    builder = KnowledgeGraphBuilder(args.root)
    builder.build()
    builder.write_sqlite(args.sqlite)
    builder.write_json(args.json)
    print(
        f"Indexed {len(builder.nodes)} nodes, {len(builder.edges)} edges, "
        f"{len(builder.violations)} Clean Architecture violations -> {args.sqlite.name}"
    )
    return 1 if builder.violations else 0


if __name__ == "__main__":
    sys.exit(main())
