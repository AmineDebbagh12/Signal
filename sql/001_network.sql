CREATE EXTENSION IF NOT EXISTS postgis;
CREATE SCHEMA IF NOT EXISTS signal;

CREATE TABLE IF NOT EXISTS signal.asset (
    id text PRIMARY KEY,
    kind text NOT NULL,
    parent_id text REFERENCES signal.asset(id) DEFERRABLE INITIALLY DEFERRED,
    name text NOT NULL,
    state text,
    prm text UNIQUE,
    CHECK (parent_id <> id),
    CHECK (
        CASE WHEN kind IN ('interrupteur_hta_aerien', 'interrupteur_hta_interne')
            THEN state IS NOT NULL AND state IN ('ouvert', 'ferme')
            ELSE state IS NULL
        END
    ),
    CHECK (prm IS NULL OR kind = 'point_raccordement')
);

CREATE TABLE IF NOT EXISTS signal.node (
    id text PRIMARY KEY,
    voltage text NOT NULL CHECK (voltage IN ('HTA', 'BT')),
    scope_id text REFERENCES signal.asset(id),
    geom geometry(Point, 2154),
    CHECK ((scope_id IS NULL) = (geom IS NOT NULL)),
    CHECK (geom IS NULL OR NOT ST_IsEmpty(geom))
);

CREATE TABLE IF NOT EXISTS signal.terminal (
    asset_id text NOT NULL REFERENCES signal.asset(id),
    role text NOT NULL,
    node_id text NOT NULL REFERENCES signal.node(id),
    position integer NOT NULL CHECK (position > 0),
    PRIMARY KEY (asset_id, role),
    UNIQUE (asset_id, position),
    UNIQUE (asset_id, node_id)
);

CREATE INDEX IF NOT EXISTS node_geom_idx ON signal.node USING gist (geom);
CREATE INDEX IF NOT EXISTS terminal_node_idx ON signal.terminal (node_id);

CREATE OR REPLACE VIEW signal.span AS
SELECT asset.id, asset.kind, asset.name,
       ST_MakeLine(start_node.geom, end_node.geom)::geometry(LineString, 2154) AS geom
FROM signal.asset
JOIN signal.terminal AS start_terminal ON start_terminal.asset_id = asset.id AND start_terminal.role = 'a'
JOIN signal.terminal AS end_terminal ON end_terminal.asset_id = asset.id AND end_terminal.role = 'b'
JOIN signal.node AS start_node ON start_node.id = start_terminal.node_id
JOIN signal.node AS end_node ON end_node.id = end_terminal.node_id
WHERE asset.kind IN ('troncon_hta_aerien', 'troncon_hta_souterrain', 'troncon_bt_aerien', 'troncon_bt_souterrain');
