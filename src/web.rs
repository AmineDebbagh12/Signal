use axum::{
    Json, Router,
    extract::{Path, Request},
    http::{StatusCode, header::HOST, uri::Authority},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, patch, put},
};
use postgres::{Client, Transaction, error::SqlState};
use serde::Deserialize;
use serde_json::{Value, json};
use tower_http::services::ServeDir;

use crate::{database, pilot};

pub fn serve() -> Result<(), String> {
    start(true)
}

pub fn serve_client() -> Result<(), String> {
    start(false)
}

fn start(prototype: bool) -> Result<(), String> {
    let dist = std::path::Path::new("web/dist");
    if prototype && !dist.join("index.html").is_file() {
        return Err("Interface absente. Lancez npm ci puis npm run build dans web/.".into());
    }
    let port = std::env::var("SIGNAL_PORT")
        .unwrap_or_else(|_| "3000".into())
        .parse::<u16>()
        .map_err(|_| "SIGNAL_PORT doit être un port TCP valide.".to_owned())?;
    let mut client = database::connect()?;
    let mut tx = client
        .transaction()
        .map_err(|error| database::describe(&error))?;
    tx.batch_execute(database::WRITE_LOCK)
        .map_err(|error| database::describe(&error))?;
    if !tx
        .query_one("SELECT to_regclass('signal.asset') IS NOT NULL", &[])
        .map_err(|error| database::describe(&error))?
        .get::<_, bool>(0)
    {
        return Err("Schéma absent. Chargez le pilote avec cargo run -- load-pilot.".into());
    }
    tx.batch_execute(include_str!("../sql/002_editor.sql"))
        .map_err(|error| database::describe(&error))?;
    tx.commit().map_err(|error| database::describe(&error))?;

    let mut app = Router::new().route("/api/network", get(network));
    if prototype {
        app = app
            .route("/api/assets/{id}", patch(update_asset))
            .route("/api/assets/{id}/terminals/{role}", put(reconnect))
            .route("/api/assets/{id}/shape", put(update_shape))
            .route("/api/assets/{id}/diagram", put(update_diagram))
            .fallback_service(ServeDir::new(dist));
    }
    let app = app.layer(middleware::from_fn(require_local_host));
    tokio::runtime::Runtime::new()
        .map_err(|error| error.to_string())?
        .block_on(async {
            let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port))
                .await
                .map_err(|error| error.to_string())?;
            println!(
                "SIGnal disponible sur http://{}",
                listener.local_addr().map_err(|error| error.to_string())?
            );
            axum::serve(listener, app)
                .await
                .map_err(|error| error.to_string())
        })
}

async fn require_local_host(request: Request, next: Next) -> Response {
    let authority = request
        .headers()
        .get(HOST)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<Authority>().ok());
    if !authority.is_some_and(|value| matches!(value.host(), "127.0.0.1" | "localhost")) {
        return StatusCode::FORBIDDEN.into_response();
    }
    next.run(request).await
}

struct ApiError(StatusCode, String);

impl ApiError {
    fn invalid(message: &str) -> Self {
        Self(StatusCode::UNPROCESSABLE_ENTITY, message.into())
    }

    fn missing(message: &str) -> Self {
        Self(StatusCode::NOT_FOUND, message.into())
    }

    fn internal(error: impl std::fmt::Display) -> Self {
        eprintln!("{error}");
        Self(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Erreur d’accès aux données.".into(),
        )
    }
}

impl From<postgres::Error> for ApiError {
    fn from(error: postgres::Error) -> Self {
        if error.code() == Some(&SqlState::UNIQUE_VIOLATION) {
            return Self(
                StatusCode::CONFLICT,
                "Cette valeur est déjà utilisée.".into(),
            );
        }
        Self::internal(database::describe(&error))
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.1 }))).into_response()
    }
}

async fn with_database<T: Send + 'static>(
    operation: impl FnOnce(&mut Client) -> Result<T, ApiError> + Send + 'static,
) -> Result<T, ApiError> {
    tokio::task::spawn_blocking(move || {
        let mut client = database::connect().map_err(ApiError::internal)?;
        operation(&mut client)
    })
    .await
    .map_err(ApiError::internal)?
}

async fn edit(
    operation: impl FnOnce(&mut Transaction<'_>) -> Result<(), ApiError> + Send + 'static,
) -> Result<StatusCode, ApiError> {
    with_database(move |client| {
        let mut tx = client.transaction()?;
        tx.batch_execute(database::WRITE_LOCK)?;
        operation(&mut tx)?;
        tx.commit()?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

async fn network() -> Result<Json<Value>, ApiError> {
    with_database(|client| {
        let row = client.query_one(include_str!("../sql/editor_snapshot.sql"), &[])?;
        Ok(Json(row.get(0)))
    })
    .await
}

#[derive(Deserialize)]
struct AssetChanges {
    name: String,
    state: Option<String>,
    prm: Option<String>,
}

async fn update_asset(
    Path(id): Path<String>,
    Json(changes): Json<AssetChanges>,
) -> Result<StatusCode, ApiError> {
    edit(move |tx| {
        let (kind, _) = asset_location(tx, &id)?;
        let name = changes.name.trim();
        if name.is_empty() || name.chars().count() > 160 || name.contains('\0') {
            return Err(ApiError::invalid(
                "Le nom doit contenir entre 1 et 160 caractères.",
            ));
        }
        let switch = matches!(
            kind.as_str(),
            "interrupteur_hta_aerien" | "interrupteur_hta_interne"
        );
        if (switch && !matches!(changes.state.as_deref(), Some("ouvert" | "ferme")))
            || (!switch && changes.state.is_some())
        {
            return Err(ApiError::invalid(
                "État d’interrupteur incompatible avec cet ouvrage.",
            ));
        }
        let prm = changes
            .prm
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty());
        if prm.is_some_and(|value| {
            kind != "point_raccordement" || value.chars().count() > 40 || value.contains('\0')
        }) {
            return Err(ApiError::invalid(
                "Référence PRM invalide pour cet ouvrage.",
            ));
        }
        tx.execute(
            "UPDATE signal.asset SET name = $2, state = $3, prm = $4 WHERE id = $1",
            &[&id, &name, &changes.state, &prm],
        )?;
        Ok(())
    })
    .await
}

#[derive(Deserialize)]
struct Connection {
    node: String,
}

async fn reconnect(
    Path((asset, role)): Path<(String, String)>,
    Json(connection): Json<Connection>,
) -> Result<StatusCode, ApiError> {
    edit(move |tx| {
        let (kind, parent) = asset_location(tx, &asset)?;
        let voltage = pilot::terminal_voltage(&kind, &role)
            .ok_or_else(|| ApiError::missing("Borne inconnue."))?;
        let current: String = tx
            .query_opt("SELECT node_id FROM signal.terminal WHERE asset_id = $1 AND role = $2", &[&asset, &role])?
            .ok_or_else(|| ApiError::missing("Borne inconnue."))?
            .get(0);
        let node = connection.node;
        if node == current {
            return Ok(());
        }
        let row = tx.query_opt(
            "SELECT voltage, scope_id, EXISTS (
                 SELECT 1 FROM signal.terminal WHERE asset_id = $2 AND node_id = $1
             ) FROM signal.node WHERE id = $1",
            &[&node, &parent],
        )?.ok_or_else(|| ApiError::missing("Nœud inconnu."))?;
        let actual_voltage: String = row.get(0);
        let scope: Option<String> = row.get(1);
        let parent_interface: bool = row.get(2);
        if actual_voltage != voltage || (scope != parent && !(scope.is_none() && parent_interface)) {
            return Err(ApiError::invalid("Le nœud doit avoir la même tension et appartenir au réseau ou à l’interface de cet ouvrage."));
        }

        if tx.query_one(
            "SELECT EXISTS (
                 SELECT 1 FROM signal.terminal AS terminal
                 JOIN signal.asset AS child ON child.id = terminal.asset_id
                 WHERE child.parent_id = $1 AND terminal.node_id = $2
             )",
            &[&asset, &current],
        )?.get::<_, bool>(0) {
            return Err(ApiError::invalid("Cette interface est utilisée par le schéma interne."));
        }
        tx.execute(
            "UPDATE signal.terminal SET node_id = $3 WHERE asset_id = $1 AND role = $2",
            &[&asset, &role, &node],
        )?;
        if pilot::is_span(&kind) {
            ensure_span(tx, &asset)?;
        }
        Ok(())
    }).await
}

#[derive(Deserialize)]
struct Shape {
    vertices: Vec<[f64; 2]>,
}

async fn update_shape(
    Path(id): Path<String>,
    Json(shape): Json<Shape>,
) -> Result<StatusCode, ApiError> {
    if shape.vertices.len() > 1000
        || shape
            .vertices
            .iter()
            .flatten()
            .any(|value| !value.is_finite())
    {
        return Err(ApiError::invalid(
            "Le tracé accepte jusqu’à 1 000 sommets avec des coordonnées finies.",
        ));
    }
    edit(move |tx| {
        let (kind, _) = asset_location(tx, &id)?;
        if !pilot::is_span(&kind) {
            return Err(ApiError::invalid("Le tracé s’applique aux tronçons extérieurs."));
        }
        tx.execute("DELETE FROM signal.span_vertex WHERE asset_id = $1", &[&id])?;
        tx.execute(
            "INSERT INTO signal.span_vertex (asset_id, position, geom)
             SELECT $1, position, ST_SetSRID(ST_MakePoint((xy ->> 0)::float8, (xy ->> 1)::float8), 2154)
             FROM jsonb_array_elements($2) WITH ORDINALITY AS vertices(xy, position)",
            &[&id, &json!(shape.vertices)],
        )?;
        ensure_span(tx, &id)
    }).await
}

#[derive(Deserialize)]
struct DiagramPosition {
    x: f64,
    y: f64,
}

async fn update_diagram(
    Path(id): Path<String>,
    Json(position): Json<DiagramPosition>,
) -> Result<StatusCode, ApiError> {
    if ![position.x, position.y]
        .iter()
        .all(|value| (0.0..=100.0).contains(value))
    {
        return Err(ApiError::invalid(
            "Les coordonnées du schéma doivent être comprises entre 0 et 100.",
        ));
    }
    edit(move |tx| {
        let (_, parent) = asset_location(tx, &id)?;
        if parent.is_none() {
            return Err(ApiError::invalid(
                "Le schéma contient les composants internes.",
            ));
        }
        tx.execute(
            "INSERT INTO signal.diagram_position (asset_id, x, y) VALUES ($1, $2, $3)
             ON CONFLICT (asset_id) DO UPDATE SET x = EXCLUDED.x, y = EXCLUDED.y",
            &[&id, &position.x, &position.y],
        )?;
        Ok(())
    })
    .await
}

fn asset_location(
    tx: &mut Transaction<'_>,
    id: &str,
) -> Result<(String, Option<String>), ApiError> {
    let row = tx
        .query_opt(
            "SELECT kind, parent_id FROM signal.asset WHERE id = $1",
            &[&id],
        )?
        .ok_or_else(|| ApiError::missing("Ouvrage inconnu."))?;
    Ok((row.get(0), row.get(1)))
}

fn ensure_span(tx: &mut Transaction<'_>, id: &str) -> Result<(), ApiError> {
    let row = tx.query_opt(
        "SELECT COALESCE(ST_Length(geom) > 0
            AND ST_NPoints(ST_RemoveRepeatedPoints(geom)) = ST_NPoints(geom), false)
         FROM signal.span WHERE id = $1",
        &[&id],
    )?;
    if !row.is_some_and(|row| row.get::<_, bool>(0)) {
        return Err(ApiError::invalid(
            "Le tracé doit avoir une longueur positive et des sommets consécutifs distincts.",
        ));
    }
    Ok(())
}
