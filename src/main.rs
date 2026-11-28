mod pilot;

use std::{env, process::ExitCode};

fn main() -> ExitCode {
    let mut args = env::args().skip(1);
    if args.next().as_deref() != Some("check-pilot") || args.next().is_some() {
        eprintln!("Utilisation : cargo run -- check-pilot");
        return ExitCode::from(2);
    }

    match pilot::check(
        include_str!("../data/pilot/nodes.tsv"),
        include_str!("../data/pilot/assets.tsv"),
    ) {
        Ok(summary) => {
            println!(
                "Pilote valide : {} ouvrages, {} nœuds et {} bornes.",
                summary.assets, summary.nodes, summary.terminals
            );
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("Pilote invalide : {error}");
            ExitCode::FAILURE
        }
    }
}
