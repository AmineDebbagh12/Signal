CREATE TABLE IF NOT EXISTS signal.span_vertex (
    asset_id text NOT NULL REFERENCES signal.asset(id),
    position integer NOT NULL CHECK (position > 0),
    geom geometry(Point, 2154) NOT NULL CHECK (NOT ST_IsEmpty(geom)),
    PRIMARY KEY (asset_id, position)
);

CREATE TABLE IF NOT EXISTS signal.diagram_position (
    asset_id text PRIMARY KEY REFERENCES signal.asset(id),
    x double precision NOT NULL CHECK (x BETWEEN 0 AND 100),
    y double precision NOT NULL CHECK (y BETWEEN 0 AND 100)
);

CREATE OR REPLACE VIEW signal.span AS
SELECT asset.id, asset.kind, asset.name,
       ST_MakeLine(
           ARRAY[start_node.geom]
           || COALESCE(vertices.points, ARRAY[]::geometry[])
           || ARRAY[end_node.geom]
       )::geometry(LineString, 2154) AS geom
FROM signal.asset
JOIN signal.terminal AS start_terminal ON start_terminal.asset_id = asset.id AND start_terminal.role = 'a'
JOIN signal.terminal AS end_terminal ON end_terminal.asset_id = asset.id AND end_terminal.role = 'b'
JOIN signal.node AS start_node ON start_node.id = start_terminal.node_id
JOIN signal.node AS end_node ON end_node.id = end_terminal.node_id
LEFT JOIN LATERAL (
    SELECT array_agg(geom ORDER BY position) AS points
    FROM signal.span_vertex
    WHERE asset_id = asset.id
) AS vertices ON true
WHERE asset.kind IN ('troncon_hta_aerien', 'troncon_hta_souterrain', 'troncon_bt_aerien', 'troncon_bt_souterrain');
