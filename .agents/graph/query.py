#!/usr/bin/env python3
"""Linda Framework — Local Knowledge Graph Query Engine & CLI.

Queries `.agents/graph/knowledge_graph.sqlite` with sub-millisecond indexed SQL
and BFS graph traversals. Used both from the terminal (Windows 10 PowerShell /
POSIX shells) and directly by `.agents/mcp/linda_mcp_server.py`.
"""

from __future__ import annotations

import argparse
import collections
import json
import pathlib
import sqlite3
import sys
from typing import Any, Dict, List, Optional

GRAPH_DIR = pathlib.Path(__file__).resolve().parent
DEFAULT_SQLITE = GRAPH_DIR / "knowledge_graph.sqlite"


class KnowledgeGraphClient:
    def __init__(self, db_path: pathlib.Path = DEFAULT_SQLITE) -> None:
        self.db_path = db_path
        if not self.db_path.is_file():
            from indexer import KnowledgeGraphBuilder, REPO_ROOT, DEFAULT_JSON

            builder = KnowledgeGraphBuilder(REPO_ROOT)
            builder.build()
            builder.write_sqlite(self.db_path)
            builder.write_json(DEFAULT_JSON)

    def _connect(self) -> sqlite3.Connection:
        conn = sqlite3.connect(str(self.db_path))
        conn.row_factory = sqlite3.Row
        return conn

    def summary(self) -> Dict[str, Any]:
        with self._connect() as conn:
            total_nodes = conn.execute("SELECT COUNT(*) FROM nodes").fetchone()[0]
            total_edges = conn.execute("SELECT COUNT(*) FROM edges").fetchone()[0]
            violations = conn.execute("SELECT COUNT(*) FROM layer_violations").fetchone()[0]
            by_kind = {
                row["kind"]: row["c"]
                for row in conn.execute(
                    "SELECT kind, COUNT(*) AS c FROM nodes GROUP BY kind ORDER BY kind"
                )
            }
            by_layer = {
                row["layer"]: row["c"]
                for row in conn.execute(
                    "SELECT layer, COUNT(*) AS c FROM nodes GROUP BY layer ORDER BY layer"
                )
            }
            by_rel = {
                row["relation"]: row["c"]
                for row in conn.execute(
                    "SELECT relation, COUNT(*) AS c FROM edges GROUP BY relation ORDER BY relation"
                )
            }
        return {
            "database": str(self.db_path),
            "total_nodes": total_nodes,
            "total_edges": total_edges,
            "layer_violations": violations,
            "nodes_by_kind": by_kind,
            "nodes_by_layer": by_layer,
            "edges_by_relation": by_rel,
        }

    def find_entities(
        self,
        query: str,
        kind: Optional[str] = None,
        layer: Optional[str] = None,
        limit: int = 25,
    ) -> List[Dict[str, Any]]:
        sql = """
            SELECT id, kind, name, qualified, crate_name, layer, file_path,
                   line_number, visibility, signature
            FROM nodes
            WHERE (name LIKE ? OR qualified LIKE ?)
        """
        params: List[Any] = [f"%{query}%", f"%{query}%"]
        if kind:
            sql += " AND kind = ?"
            params.append(kind)
        if layer:
            sql += " AND layer = ?"
            params.append(layer)
        sql += " ORDER BY CASE WHEN name = ? THEN 0 ELSE 1 END, kind, name LIMIT ?"
        params.extend([query, limit])

        results: List[Dict[str, Any]] = []
        with self._connect() as conn:
            rows = conn.execute(sql, params).fetchall()
            for row in rows:
                nid = row["id"]
                outgoing = [
                    {
                        "relation": er["relation"],
                        "target": er["target_id"],
                        "evidence": er["evidence"],
                    }
                    for er in conn.execute(
                        "SELECT relation, target_id, evidence FROM edges WHERE source_id = ? LIMIT 20",
                        (nid,),
                    )
                ]
                incoming = [
                    {
                        "relation": er["relation"],
                        "source": er["source_id"],
                        "evidence": er["evidence"],
                    }
                    for er in conn.execute(
                        "SELECT relation, source_id, evidence FROM edges WHERE target_id = ? LIMIT 20",
                        (nid,),
                    )
                ]
                item = dict(row)
                item["outgoing"] = outgoing
                item["incoming"] = incoming
                results.append(item)
        return results

    def crate_dependencies(self, crate_name: str) -> Dict[str, Any]:
        cid = f"crate:{crate_name}"
        with self._connect() as conn:
            node = conn.execute("SELECT * FROM nodes WHERE id = ?", (cid,)).fetchone()
            if not node:
                return {"error": f"Unknown crate `{crate_name}`"}
            props = {
                r["prop"]: r["val"]
                for r in conn.execute(
                    "SELECT prop, val FROM node_properties WHERE node_id = ?", (cid,)
                )
            }
            direct = [
                r["name"]
                for r in conn.execute(
                    """SELECT t.name FROM edges e
                       JOIN nodes t ON t.id = e.target_id
                       WHERE e.source_id = ? AND e.relation = 'DEPENDS_ON'
                       ORDER BY t.name""",
                    (cid,),
                )
            ]
            transitive = [
                {"crate": r["dep_crate"], "depth": r["min_depth"], "path": r["path"]}
                for r in conn.execute(
                    """SELECT dep_crate, min_depth, path
                       FROM v_crate_dependency_closure
                       WHERE root_crate = ?
                       ORDER BY min_depth, dep_crate""",
                    (crate_name,),
                )
            ]
            reverse = [
                {"crate": r["root_crate"], "depth": r["min_depth"], "path": r["path"]}
                for r in conn.execute(
                    """SELECT root_crate, min_depth, path
                       FROM v_crate_dependency_closure
                       WHERE dep_crate = ?
                       ORDER BY min_depth, root_crate""",
                    (crate_name,),
                )
            ]
        return {
            "crate": crate_name,
            "layer": node["layer"],
            "manifest": node["file_path"],
            "properties": props,
            "direct_dependencies": direct,
            "transitive_dependencies": transitive,
            "reverse_dependents": reverse,
        }

    def impact_analysis(self, symbol_or_id: str, max_depth: int = 3) -> Dict[str, Any]:
        with self._connect() as conn:
            seeds = conn.execute(
                "SELECT id, kind, name, crate_name, layer, file_path FROM nodes WHERE id = ? OR name = ? LIMIT 10",
                (symbol_or_id, symbol_or_id),
            ).fetchall()
            if not seeds:
                return {"target": symbol_or_id, "seeds": [], "impacted": []}

            visited = {r["id"]: 0 for r in seeds}
            queue = collections.deque((r["id"], 0) for r in seeds)
            impacted: List[Dict[str, Any]] = []

            while queue:
                current_id, depth = queue.popleft()
                if depth >= max_depth:
                    continue
                dependents = conn.execute(
                    """SELECT e.source_id, e.relation, n.kind, n.name, n.crate_name, n.layer, n.file_path
                       FROM edges e
                       JOIN nodes n ON n.id = e.source_id
                       WHERE e.target_id = ?""",
                    (current_id,),
                ).fetchall()
                for dep in dependents:
                    sid = dep["source_id"]
                    if sid not in visited:
                        visited[sid] = depth + 1
                        queue.append((sid, depth + 1))
                        impacted.append(
                            {
                                "id": sid,
                                "kind": dep["kind"],
                                "name": dep["name"],
                                "crate": dep["crate_name"],
                                "layer": dep["layer"],
                                "file": dep["file_path"],
                                "via_relation": dep["relation"],
                                "distance": depth + 1,
                            }
                        )
        return {
            "target": symbol_or_id,
            "seeds": [dict(r) for r in seeds],
            "impacted_count": len(impacted),
            "impacted": impacted[:50],
        }

    def shortest_path(self, source: str, target: str) -> Dict[str, Any]:
        with self._connect() as conn:
            src_row = conn.execute(
                "SELECT id FROM nodes WHERE id = ? OR name = ? ORDER BY kind LIMIT 1",
                (source, source),
            ).fetchone()
            dst_row = conn.execute(
                "SELECT id FROM nodes WHERE id = ? OR name = ? ORDER BY kind LIMIT 1",
                (target, target),
            ).fetchone()
            if not src_row or not dst_row:
                return {"found": False, "reason": "source or target node not found"}
            start_id, goal_id = src_row["id"], dst_row["id"]
            if start_id == goal_id:
                return {"found": True, "hops": 0, "path": [start_id]}

            adj: Dict[str, List[Tuple[str, str]]] = collections.defaultdict(list)
            for r in conn.execute("SELECT source_id, target_id, relation FROM edges"):
                adj[r["source_id"]].append((r["target_id"], f"--{r['relation']}-->"))
                adj[r["target_id"]].append((r["source_id"], f"<--{r['relation']}--"))

            prev: Dict[str, Tuple[Optional[str], str]] = {start_id: (None, "")}
            q = collections.deque([start_id])
            while q:
                cur = q.popleft()
                if cur == goal_id:
                    break
                for nxt, rel_arrow in adj.get(cur, ()):
                    if nxt not in prev:
                        prev[nxt] = (cur, rel_arrow)
                        q.append(nxt)

            if goal_id not in prev:
                return {"found": False, "source": start_id, "target": goal_id}

            steps: List[str] = []
            cursor: Optional[str] = goal_id
            while cursor is not None:
                parent, arrow = prev[cursor]
                steps.append(cursor)
                if arrow:
                    steps.append(arrow)
                cursor = parent
            steps.reverse()
            return {"found": True, "source": start_id, "target": goal_id, "steps": steps}

    def endpoints(self) -> List[Dict[str, Any]]:
        with self._connect() as conn:
            rows = conn.execute(
                """SELECT id, name, crate_name, file_path, line_number, signature
                   FROM nodes WHERE kind = 'endpoint' ORDER BY name"""
            ).fetchall()
            return [dict(r) for r in rows]

    def violations(self) -> List[Dict[str, Any]]:
        with self._connect() as conn:
            rows = conn.execute("SELECT * FROM layer_violations ORDER BY id").fetchall()
            return [dict(r) for r in rows]


def main(argv: Optional[List[str]] = None) -> int:
    parser = argparse.ArgumentParser(description="Query the Linda Framework local knowledge graph.")
    parser.add_argument("--db", type=pathlib.Path, default=DEFAULT_SQLITE)
    sub = parser.add_subparsers(dest="cmd", required=True)

    sub.add_parser("summary", help="Show node, edge, and layer counts")

    p_find = sub.add_parser("find", help="Search symbols/entities in the graph")
    p_find.add_argument("query")
    p_find.add_argument("--kind", default=None)
    p_find.add_argument("--layer", default=None)

    p_deps = sub.add_parser("deps", help="Show direct, transitive, and reverse crate dependencies")
    p_deps.add_argument("crate_name")

    p_imp = sub.add_parser("impact", help="Compute downstream blast radius for a symbol or node")
    p_imp.add_argument("target")

    p_path = sub.add_parser("path", help="Find shortest semantic path between two nodes")
    p_path.add_argument("source")
    p_path.add_argument("target")

    sub.add_parser("endpoints", help="List indexed HTTP REST endpoints")
    sub.add_parser("violations", help="List Clean Architecture layer violations")

    args = parser.parse_args(argv)
    client = KnowledgeGraphClient(args.db)

    if args.cmd == "summary":
        out = client.summary()
    elif args.cmd == "find":
        out = client.find_entities(args.query, kind=args.kind, layer=args.layer)
    elif args.cmd == "deps":
        out = client.crate_dependencies(args.crate_name)
    elif args.cmd == "impact":
        out = client.impact_analysis(args.target)
    elif args.cmd == "path":
        out = client.shortest_path(args.source, args.target)
    elif args.cmd == "endpoints":
        out = client.endpoints()
    elif args.cmd == "violations":
        out = client.violations()
    else:
        return 1

    print(json.dumps(out, indent=2, ensure_ascii=False))
    return 0


if __name__ == "__main__":
    sys.exit(main())
