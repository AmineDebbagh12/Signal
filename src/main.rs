mod database;
mod pilot;
mod topology;
mod web;

use std::{env, process::ExitCode};

use topology::Trace;

fn main() -> ExitCode {
    let args: Vec<_> = env::args().skip(1).collect();
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    let result = match args.as_slice() {
        ["check-pilot"] => check_pilot(),
        ["load-pilot"] => load_pilot(),
        ["verify-pilot"] => verify_pilot(),
        ["serve"] => web::serve(),
        ["serve-client"] => web::serve_client(),
        ["trace", point] => trace(point, None),
        ["trace", point, "--close", switch] => trace(point, Some(switch)),
        _ => {
            eprintln!(
                "Utilisation : cargo run -- <check-pilot | load-pilot | verify-pilot | serve-client | serve | trace POINT [--close INTERRUPTEUR]>"
            );
            return ExitCode::from(2);
        }
    };
    if let Err(error) = result {
        eprintln!("{error}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

fn check_pilot() -> Result<(), String> {
    let summary = pilot::check(
        include_str!("../data/pilot/nodes.tsv"),
        include_str!("../data/pilot/assets.tsv"),
    )?;
    println!(
        "Pilote valide : {} ouvrages, {} nœuds et {} bornes.",
        summary.assets, summary.nodes, summary.terminals
    );
    Ok(())
}

fn load_pilot() -> Result<(), String> {
    let pilot = pilot::bundled()?;
    database::load(&mut database::connect()?, &pilot)?;
    println!("Pilote chargé dans le schéma signal.");
    Ok(())
}

fn trace(point: &str, close_switch: Option<&str>) -> Result<(), String> {
    let assets = database::topology(&mut database::connect()?)?;
    let result = topology::trace(&assets, point, close_switch)?;
    if let Some(id) = close_switch {
        println!("Fermeture simulée : {id}.");
    }
    match result {
        Trace::Reached { source, assets } => {
            let path: Vec<_> = std::iter::once(point)
                .chain(assets)
                .chain(std::iter::once(source))
                .collect();
            println!("{}", path.join(" -> "));
        }
        Trace::Disconnected { open_switches } => {
            println!("Aucun chemin vers un poste source depuis {point}.");
            if !open_switches.is_empty() {
                println!(
                    "Interrupteurs ouverts en limite du parcours : {}.",
                    open_switches.join(", ")
                );
            }
        }
    }
    Ok(())
}

fn verify_pilot() -> Result<(), String> {
    let mut client = database::connect()?;
    let assets = database::topology(&mut client)?;
    if !matches!(
        topology::trace(&assets, "point-flat-1", None)?,
        Trace::Reached { source: "source-1", assets } if assets.contains(&"p1-transformer")
    ) {
        return Err(
            "Recette échouée : le logement 1 doit rejoindre la source via p1-transformer.".into(),
        );
    }
    if topology::trace(&assets, "point-house-2", None)?
        != (Trace::Disconnected {
            open_switches: vec!["switch-1"],
        })
        || !matches!(
            topology::trace(&assets, "point-house-2", Some("switch-1"))?,
            Trace::Reached { source: "source-1", assets } if assets.contains(&"p2-transformer")
        )
    {
        return Err(
            "Recette échouée : switch-1 doit commander la liaison du poste 2 à la source.".into(),
        );
    }
    if !database::pilot_crosses_without_connection(&mut client)? {
        return Err(
            "Recette échouée : le croisement hta-01 / hta-04 doit être sans nœud commun.".into(),
        );
    }
    println!(
        "Recette PostGIS réussie : transformateurs, interrupteur ouvert et croisement sans connexion."
    );
    Ok(())
}
