-- Linda Framework — Local Contextual Knowledge Graph Schema (SQLite 3 / DBeaver compatible)
-- Models crates, modules, Clean Architecture layers, types, traits, functions, macros,
-- REST endpoints, SQL migrations, and directed semantic relationships.

PRAGMA foreign_keys = ON;

CREATE TABLE IF NOT EXISTS metadata (
    key   TEXT PRIMARY KEY NOT NULL,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS nodes (
    id          TEXT PRIMARY KEY NOT NULL,
    kind        TEXT NOT NULL,          -- crate | module | struct | enum | trait | function | macro | endpoint | migration | angular_service
    name        TEXT NOT NULL,
    qualified   TEXT NOT NULL,
    crate_name  TEXT NOT NULL,
    layer       TEXT NOT NULL,          -- domain | application | infrastructure | presentation | framework-core | framework-starter | proc-macro | cli | frontend
    file_path   TEXT NOT NULL,
    line_number INTEGER NOT NULL DEFAULT 1,
    visibility  TEXT NOT NULL DEFAULT 'private',
    signature   TEXT NOT NULL DEFAULT ''
);

CREATE TABLE IF NOT EXISTS edges (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    source_id   TEXT NOT NULL REFERENCES nodes(id) ON DELETE CASCADE,
    target_id   TEXT NOT NULL REFERENCES nodes(id) ON DELETE CASCADE,
    relation    TEXT NOT NULL,          -- DEPENDS_ON | CONTAINS | DEFINES | IMPLEMENTS_TRAIT | INJECTS | IMPORTS | EXPOSES_ENDPOINT | CALLS_ENDPOINT | MIGRATES_TABLE
    weight      INTEGER NOT NULL DEFAULT 1,
    evidence    TEXT NOT NULL DEFAULT '',
    UNIQUE(source_id, target_id, relation, evidence)
);

CREATE TABLE IF NOT EXISTS node_properties (
    node_id TEXT NOT NULL REFERENCES nodes(id) ON DELETE CASCADE,
    prop    TEXT NOT NULL,
    val     TEXT NOT NULL,
    PRIMARY KEY (node_id, prop)
);

CREATE TABLE IF NOT EXISTS layer_violations (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    crate_name  TEXT NOT NULL,
    file_path   TEXT NOT NULL,
    line_number INTEGER NOT NULL,
    from_layer  TEXT NOT NULL,
    forbidden   TEXT NOT NULL,
    statement   TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_nodes_kind ON nodes(kind);
CREATE INDEX IF NOT EXISTS idx_nodes_name ON nodes(name);
CREATE INDEX IF NOT EXISTS idx_nodes_crate ON nodes(crate_name);
CREATE INDEX IF NOT EXISTS idx_nodes_layer ON nodes(layer);
CREATE INDEX IF NOT EXISTS idx_edges_source ON edges(source_id);
CREATE INDEX IF NOT EXISTS idx_edges_target ON edges(target_id);
CREATE INDEX IF NOT EXISTS idx_edges_relation ON edges(relation);

-- Recursive transitive dependency view for DBeaver & SQL inspection
CREATE VIEW IF NOT EXISTS v_crate_dependency_closure AS
WITH RECURSIVE dep_tree(root_crate, dep_crate, depth, path) AS (
    SELECT
        s.name AS root_crate,
        t.name AS dep_crate,
        1 AS depth,
        s.name || ' -> ' || t.name AS path
    FROM edges e
    JOIN nodes s ON s.id = e.source_id AND s.kind = 'crate'
    JOIN nodes t ON t.id = e.target_id AND t.kind = 'crate'
    WHERE e.relation = 'DEPENDS_ON'
    UNION ALL
    SELECT
        dt.root_crate,
        t.name AS dep_crate,
        dt.depth + 1,
        dt.path || ' -> ' || t.name
    FROM dep_tree dt
    JOIN nodes s ON s.kind = 'crate' AND s.name = dt.dep_crate
    JOIN edges e ON e.source_id = s.id AND e.relation = 'DEPENDS_ON'
    JOIN nodes t ON t.id = e.target_id AND t.kind = 'crate'
    WHERE dt.depth < 12 AND instr(dt.path, t.name) = 0
)
SELECT DISTINCT root_crate, dep_crate, MIN(depth) AS min_depth, path
FROM dep_tree
GROUP BY root_crate, dep_crate;
