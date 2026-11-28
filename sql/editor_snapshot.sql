SELECT jsonb_build_object(
    'nodes', COALESCE((
        SELECT jsonb_agg(jsonb_build_object(
            'id', id, 'voltage', voltage, 'scope', scope_id,
            'xy', CASE WHEN geom IS NOT NULL THEN jsonb_build_array(ST_X(geom), ST_Y(geom)) END
        ) ORDER BY id) FROM signal.node
    ), '[]'::jsonb),
    'assets', COALESCE((
        SELECT jsonb_agg(jsonb_build_object(
            'id', asset.id, 'kind', asset.kind, 'name', asset.name,
            'parent', asset.parent_id, 'state', asset.state, 'prm', asset.prm,
            'line', ST_AsGeoJSON(span.geom, 12)::jsonb -> 'coordinates',
            'diagram', CASE WHEN diagram.asset_id IS NOT NULL THEN jsonb_build_array(diagram.x, diagram.y) END,
            'terminals', COALESCE((
                SELECT jsonb_agg(jsonb_build_object('role', role, 'node', node_id) ORDER BY position)
                FROM signal.terminal WHERE asset_id = asset.id
            ), '[]'::jsonb)
        ) ORDER BY asset.name, asset.id)
        FROM signal.asset AS asset
        LEFT JOIN signal.span AS span ON span.id = asset.id
        LEFT JOIN signal.diagram_position AS diagram ON diagram.asset_id = asset.id
    ), '[]'::jsonb)
);
