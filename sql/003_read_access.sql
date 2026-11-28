BEGIN;

SELECT pg_advisory_xact_lock(5457241184796012192);

DO $roles$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'signal_sql_reader') THEN
        CREATE ROLE signal_sql_reader NOLOGIN;
    END IF;
    IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'signal_sql_prm_reader') THEN
        CREATE ROLE signal_sql_prm_reader NOLOGIN;
    END IF;
END;
$roles$;

GRANT signal_sql_reader TO signal_sql_prm_reader;

CREATE SCHEMA IF NOT EXISTS signal_read;
REVOKE ALL ON SCHEMA signal_read FROM PUBLIC, signal_sql_reader, signal_sql_prm_reader;
GRANT USAGE ON SCHEMA signal_read TO signal_sql_reader;

CREATE OR REPLACE VIEW signal_read.assets AS
SELECT id, kind, parent_id, name, state
FROM signal.asset;

CREATE OR REPLACE VIEW signal_read.nodes AS
SELECT id, voltage, scope_id, geom
FROM signal.node;

CREATE OR REPLACE VIEW signal_read.terminals AS
SELECT asset_id, role, node_id, position
FROM signal.terminal;

CREATE OR REPLACE VIEW signal_read.spans AS
SELECT id, kind, name, geom
FROM signal.span;

CREATE OR REPLACE VIEW signal_read.asset_points AS
SELECT asset.id, asset.kind, asset.name, node.geom
FROM signal.asset
JOIN signal.terminal AS terminal ON terminal.asset_id = asset.id AND terminal.position = 1
JOIN signal.node AS node ON node.id = terminal.node_id
WHERE asset.parent_id IS NULL
  AND node.geom IS NOT NULL
  AND NOT EXISTS (SELECT 1 FROM signal.span WHERE span.id = asset.id);

CREATE OR REPLACE VIEW signal_read.prm AS
SELECT id AS asset_id, prm
FROM signal.asset
WHERE prm IS NOT NULL;

REVOKE ALL ON signal_read.assets, signal_read.nodes, signal_read.terminals,
    signal_read.spans, signal_read.asset_points, signal_read.prm
    FROM PUBLIC, signal_sql_reader, signal_sql_prm_reader;
GRANT SELECT ON signal_read.assets, signal_read.nodes, signal_read.terminals,
    signal_read.spans, signal_read.asset_points TO signal_sql_reader;
GRANT SELECT ON signal_read.prm TO signal_sql_prm_reader;

COMMIT;
