use postgres::{Client, NoTls};

use crate::{pilot::Pilot, topology::Asset};

pub const WRITE_LOCK: &str = "SELECT pg_advisory_xact_lock(5457241184796012192)";

pub fn connect() -> Result<Client, String> {
    let url = std::env::var("SIGNAL_DATABASE_URL")
        .map_err(|_| "Définissez SIGNAL_DATABASE_URL pour la base PostgreSQL locale.".to_owned())?;
    Client::connect(&url, NoTls).map_err(|error| describe(&error))
}

pub fn load(client: &mut Client, pilot: &Pilot<'_>) -> Result<(), String> {
    let mut tx = client.transaction().map_err(|error| describe(&error))?;
    tx.batch_execute(WRITE_LOCK)
        .map_err(|error| describe(&error))?;
    if !tx
        .query_one("SELECT to_regclass('signal.asset') IS NOT NULL", &[])
        .map_err(|error| describe(&error))?
        .get::<_, bool>(0)
    {
        tx.batch_execute(include_str!("../sql/001_network.sql"))
            .map_err(|error| describe(&error))?;
    }
    let occupied: bool = tx
        .query_one(
            "SELECT EXISTS (SELECT 1 FROM signal.asset)
                 OR EXISTS (SELECT 1 FROM signal.node)",
            &[],
        )
        .map_err(|error| describe(&error))?
        .get(0);
    if occupied {
        return Err(
            "Le schéma signal contient déjà des données. Utilisez une base pilote vide.".into(),
        );
    }

    let insert_asset = tx
        .prepare(
            "INSERT INTO signal.asset (id, kind, parent_id, name, state, prm)
                  VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .map_err(|error| describe(&error))?;
    let insert_node = tx
        .prepare(
            "INSERT INTO signal.node (id, voltage, scope_id, geom)
                  VALUES ($1, $2, $3, ST_SetSRID(ST_MakePoint($4, $5), 2154))",
        )
        .map_err(|error| describe(&error))?;
    let insert_terminal = tx
        .prepare(
            "INSERT INTO signal.terminal (asset_id, role, node_id, position)
                  VALUES ($1, $2, $3, $4)",
        )
        .map_err(|error| describe(&error))?;

    for (&id, asset) in &pilot.assets {
        tx.execute(
            &insert_asset,
            &[
                &id,
                &asset.kind,
                &asset.parent,
                &asset.name,
                &asset.state,
                &asset.prm,
            ],
        )
        .map_err(|error| describe(&error))?;
    }
    for (&id, node) in &pilot.nodes {
        let (x, y) = node.coordinates.unzip();
        tx.execute(
            &insert_node,
            &[&id, &node.voltage.as_str(), &node.scope, &x, &y],
        )
        .map_err(|error| describe(&error))?;
    }
    for (&id, asset) in &pilot.assets {
        for (position, (role, node_id)) in (1_i32..).zip(&asset.terminals) {
            tx.execute(&insert_terminal, &[&id, role, node_id, &position])
                .map_err(|error| describe(&error))?;
        }
    }
    tx.commit().map_err(|error| describe(&error))
}

pub fn topology(client: &mut Client) -> Result<Vec<Asset>, String> {
    let rows = client
        .query(
            "SELECT asset.id, asset.kind, asset.state,
                    COALESCE(array_agg(terminal.node_id ORDER BY terminal.position)
                             FILTER (WHERE terminal.node_id IS NOT NULL), ARRAY[]::text[])
             FROM signal.asset
             LEFT JOIN signal.terminal ON terminal.asset_id = asset.id
             GROUP BY asset.id
             ORDER BY asset.id",
            &[],
        )
        .map_err(|error| describe(&error))?;
    Ok(rows
        .into_iter()
        .map(|row| Asset {
            id: row.get(0),
            kind: row.get(1),
            state: row.get(2),
            nodes: row.get(3),
        })
        .collect())
}

pub fn pilot_crosses_without_connection(client: &mut Client) -> Result<bool, String> {
    let row = client
        .query_opt(
            "SELECT COALESCE(ST_Crosses(first.geom, second.geom), false)
                    AND ST_SRID(first.geom) = 2154 AND ST_SRID(second.geom) = 2154
                    AND NOT EXISTS (
                        SELECT 1 FROM signal.terminal AS a
                        JOIN signal.terminal AS b ON b.node_id = a.node_id
                        WHERE a.asset_id = first.id AND b.asset_id = second.id
                    )
             FROM signal.span AS first
             CROSS JOIN signal.span AS second
             WHERE first.id = 'hta-01' AND second.id = 'hta-04'",
            &[],
        )
        .map_err(|error| describe(&error))?;
    Ok(row.is_some_and(|row| row.get(0)))
}

pub fn describe(error: &postgres::Error) -> String {
    if let Some(error) = error.as_db_error() {
        format!("PostgreSQL [{}] {}", error.code().code(), error.message())
    } else {
        format!("PostgreSQL : {error}")
    }
}
