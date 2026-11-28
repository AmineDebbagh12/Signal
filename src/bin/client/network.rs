use std::{net::Ipv4Addr, time::Duration};

use postgres::{Config, NoTls, SimpleQueryMessage};

use crate::model::{Draft, Network};

pub fn fetch(server: String) -> Result<Draft, String> {
    let address = server
        .trim()
        .parse::<axum::http::Uri>()
        .map_err(|_| "Adresse du serveur invalide.")?;
    if address.scheme_str() != Some("http")
        || !matches!(address.host(), Some("localhost" | "127.0.0.1"))
        || address.query().is_some()
        || address.path() != "/"
    {
        return Err(
            "Indiquez une adresse locale comme http://127.0.0.1:3000 ou un port transféré par SSH."
                .into(),
        );
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(12)))
        .max_redirects(0)
        .proxy(None)
        .build()
        .into();
    let mut response = agent
        .get(format!(
            "{}/api/network",
            server.trim().trim_end_matches('/')
        ))
        .call()
        .map_err(|error| format!("Connexion au serveur SIGnal impossible : {error}"))?;
    let snapshot: Network = response
        .body_mut()
        .read_json()
        .map_err(|error| format!("Réponse réseau invalide : {error}"))?;
    Draft::new(server.trim().into(), snapshot)
}

#[derive(Clone)]
pub struct SqlConnection {
    pub port: u16,
    pub database: String,
    pub user: String,
    pub password: String,
}

pub struct SqlResults {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Option<String>>>,
    pub truncated: bool,
}

pub fn query(config: SqlConnection, sql: String) -> Result<SqlResults, String> {
    let mut client = Config::new()
        .hostaddr(Ipv4Addr::LOCALHOST.into())
        .port(config.port)
        .dbname(config.database.trim())
        .user(config.user.trim())
        .password(config.password)
        .connect_timeout(Duration::from_secs(5))
        .connect(NoTls)
        .map_err(|error| error.as_db_error().map_or_else(
            || "Connexion SQL impossible. Vérifiez le port local, le compte et le tunnel éventuel.".into(),
            |error| error.message().to_owned(),
        ))?;
    let mut tx = client
        .build_transaction()
        .read_only(true)
        .start()
        .map_err(describe)?;
    tx.batch_execute("SET LOCAL statement_timeout = '10s'; SET LOCAL lock_timeout = '3s'")
        .map_err(describe)?;

    // Le protocole étendu refuse plusieurs instructions dans une préparation.
    // Le curseur borne le nombre de lignes rapatriées pour un SELECT rédigé librement.
    let declaration = format!(
        "DECLARE signal_console NO SCROLL CURSOR FOR\n{}",
        sql.trim()
    );
    tx.prepare(&declaration).map_err(describe)?;
    tx.batch_execute(&declaration).map_err(describe)?;
    let messages = tx
        .simple_query("FETCH FORWARD 501 FROM signal_console")
        .map_err(describe)?;
    let mut columns = Vec::new();
    let mut rows = Vec::new();
    for message in messages {
        match message {
            SimpleQueryMessage::RowDescription(description) => {
                columns = description
                    .iter()
                    .map(|column| column.name().into())
                    .collect();
            }
            SimpleQueryMessage::Row(row) => rows.push(
                (0..row.len())
                    .map(|index| row.get(index).map(str::to_owned))
                    .collect(),
            ),
            _ => {}
        }
    }
    let truncated = rows.len() > 500;
    rows.truncate(500);
    tx.rollback().map_err(describe)?;
    Ok(SqlResults {
        columns,
        rows,
        truncated,
    })
}

fn describe(error: postgres::Error) -> String {
    error
        .as_db_error()
        .map_or_else(|| error.to_string(), |error| error.message().to_owned())
}

#[cfg(test)]
mod tests {
    use super::{SqlConnection, fetch, query};
    use crate::model::Draft;

    #[test]
    #[ignore = "nécessite le pilote servi et un compte PostgreSQL de lecture"]
    fn pilote_lecture_sql_et_brouillon() {
        let address = std::env::var("SIGNAL_TEST_SERVER").unwrap();
        let config = SqlConnection {
            port: std::env::var("SIGNAL_TEST_SQL_PORT")
                .unwrap()
                .parse()
                .unwrap(),
            database: std::env::var("SIGNAL_TEST_SQL_DB").unwrap(),
            user: std::env::var("SIGNAL_TEST_SQL_USER").unwrap(),
            password: std::env::var("SIGNAL_TEST_SQL_PASSWORD").unwrap_or_default(),
        };
        let mut draft = fetch(address.clone()).unwrap();
        assert_eq!(draft.working.assets.len(), 30);
        assert_eq!(draft.changed(), 0);
        let base = draft.base.clone();
        let point = "point-house-1";
        assert!(draft.working.reconnect(point, 0, "hta-branch").is_err());
        draft.working.reconnect(point, 0, "bt-column").unwrap();
        let segment = draft
            .working
            .assets
            .iter_mut()
            .find(|asset| asset.id == "hta-01")
            .unwrap();
        segment
            .line
            .as_mut()
            .unwrap()
            .insert(1, [700125.0, 6600030.0]);
        let transformer = draft
            .working
            .assets
            .iter_mut()
            .find(|asset| asset.id == "p1-transformer")
            .unwrap();
        transformer.diagram = Some([67.0, 43.0]);

        let local = tempfile::tempdir().unwrap();
        let path = local.path().join("draft.json");
        draft.save(&path).unwrap();
        draft.save(&path).unwrap(); // mise à jour atomique d’un fichier existant
        let reopened = Draft::read(&path).unwrap().unwrap();
        assert_eq!(reopened.base, base);
        assert_eq!(reopened.changed(), 3);
        assert_eq!(reopened.working, draft.working);
        assert_eq!(fetch(address).unwrap().base, base);

        let read_sql = "SELECT ST_SRID(geom) AS srid, ST_Length(geom) AS metres FROM signal_read.spans WHERE id = 'hta-01';";
        let data = query(config.clone(), read_sql.into()).unwrap();
        assert_eq!(data.columns, ["srid", "metres"]);
        assert_eq!(data.rows, [vec![Some("2154".into()), Some("400".into())]]);
        let empty = query(
            config.clone(),
            "SELECT id FROM signal_read.assets WHERE false".into(),
        )
        .unwrap();
        assert_eq!(empty.columns, ["id"]);
        assert!(empty.rows.is_empty());
        let capped = query(
            config.clone(),
            "SELECT generate_series(1, 505) AS id".into(),
        )
        .unwrap();
        assert_eq!(capped.rows.len(), 500);
        assert!(capped.truncated);
        assert!(query(config.clone(), "SELECT * FROM signal_read.prm".into()).is_err());
        assert!(
            query(
                config.clone(),
                "UPDATE signal_read.assets SET name = 'test'".into()
            )
            .is_err()
        );
        assert!(query(config, "SELECT 1; SELECT 2".into()).is_err());
    }
}
