use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Voltage {
    Hta,
    Bt,
}

impl Voltage {
    pub(crate) fn as_str(&self) -> &'static str {
        match self {
            Self::Hta => "HTA",
            Self::Bt => "BT",
        }
    }
}

pub(crate) struct Node<'a> {
    pub voltage: Voltage,
    pub scope: Option<&'a str>,
    pub coordinates: Option<(f64, f64)>,
}

pub(crate) struct Asset<'a> {
    pub kind: &'a str,
    pub parent: Option<&'a str>,
    pub name: &'a str,
    pub state: Option<&'a str>,
    pub prm: Option<&'a str>,
    pub terminals: Vec<(&'a str, &'a str)>,
}

pub(crate) struct Pilot<'a> {
    pub nodes: BTreeMap<&'a str, Node<'a>>,
    pub assets: BTreeMap<&'a str, Asset<'a>>,
}

enum Placement {
    Exterior,
    Substation,
    Column,
    ExteriorOrColumn,
}

struct Rules {
    terminals: &'static [(&'static str, Voltage)],
    placement: Placement,
    switch: bool,
    span: bool,
}

fn rules(kind: &str) -> Option<Rules> {
    use Placement::*;
    use Voltage::*;

    let exterior = |terminals| Rules {
        terminals,
        placement: Exterior,
        switch: false,
        span: false,
    };
    let substation = |terminals| Rules {
        placement: Substation,
        ..exterior(terminals)
    };
    let hta_span = &[("a", Hta), ("b", Hta)];
    let bt_span = &[("a", Bt), ("b", Bt)];
    let hta_switch = &[("amont", Hta), ("aval", Hta)];
    let transformer = &[("hta", Hta), ("bt", Bt)];

    Some(match kind {
        "poste_source" => exterior(&[("depart", Hta)]),
        "poste_hta_bt" => exterior(transformer),
        "boite_jonction_hta" => exterior(&[("raccord", Hta)]),
        "emergence_bt" => exterior(&[("raccord", Bt)]),
        "colonne_montante" => exterior(&[("entree", Bt)]),
        "troncon_hta_aerien" | "troncon_hta_souterrain" => Rules {
            span: true,
            ..exterior(hta_span)
        },
        "troncon_bt_aerien" | "troncon_bt_souterrain" => Rules {
            span: true,
            ..exterior(bt_span)
        },
        "interrupteur_hta_aerien" => Rules {
            switch: true,
            ..exterior(hta_switch)
        },
        "interrupteur_hta_interne" => Rules {
            switch: true,
            ..substation(hta_switch)
        },
        "transformateur_hta_bt" => substation(transformer),
        "tableau_hta" => substation(&[("entree", Hta), ("sortie", Hta)]),
        "tableau_bt" => substation(&[("entree", Bt), ("sortie", Bt)]),
        "liaison_colonne_bt" => Rules {
            placement: Column,
            ..exterior(bt_span)
        },
        "point_raccordement" => Rules {
            placement: ExteriorOrColumn,
            ..exterior(&[("raccord", Bt)])
        },
        _ => return None,
    })
}

pub(crate) fn terminal_voltage(kind: &str, role: &str) -> Option<&'static str> {
    rules(kind)?
        .terminals
        .iter()
        .find(|(expected, _)| *expected == role)
        .map(|(_, voltage)| voltage.as_str())
}

pub(crate) fn is_span(kind: &str) -> bool {
    rules(kind).is_some_and(|rules| rules.span)
}

pub struct Summary {
    pub assets: usize,
    pub nodes: usize,
    pub terminals: usize,
}

pub fn check(nodes: &str, assets: &str) -> Result<Summary, String> {
    let pilot = read(nodes, assets)?;
    Ok(Summary {
        assets: pilot.assets.len(),
        nodes: pilot.nodes.len(),
        terminals: pilot
            .assets
            .values()
            .map(|asset| asset.terminals.len())
            .sum(),
    })
}

pub(crate) fn bundled() -> Result<Pilot<'static>, String> {
    read(
        include_str!("../data/pilot/nodes.tsv"),
        include_str!("../data/pilot/assets.tsv"),
    )
}

fn read<'a>(nodes: &'a str, assets: &'a str) -> Result<Pilot<'a>, String> {
    let nodes = read_nodes(nodes)?;
    let assets = read_assets(assets)?;
    let mut used_nodes = BTreeSet::new();

    for (&id, asset) in &assets {
        let parent = asset.parent.and_then(|parent| assets.get(parent));
        if asset.parent.is_some() && parent.is_none() {
            return Err(format!("{id} : ouvrage parent inconnu"));
        }
        let parent_kind = parent.map(|parent| parent.kind);
        let rules = rules(asset.kind).expect("type vérifié à la lecture");
        let valid_placement = match rules.placement {
            Placement::Exterior => parent_kind.is_none(),
            Placement::Substation => parent_kind == Some("poste_hta_bt"),
            Placement::Column => parent_kind == Some("colonne_montante"),
            Placement::ExteriorOrColumn => matches!(parent_kind, None | Some("colonne_montante")),
        };
        if !valid_placement {
            return Err(format!("{id} : type d’ouvrage parent incompatible"));
        }

        let mut asset_nodes = BTreeSet::new();
        for ((role, node_id), (_, voltage)) in asset.terminals.iter().zip(rules.terminals) {
            let node = nodes
                .get(node_id)
                .ok_or_else(|| format!("{id}.{role} : nœud inconnu {node_id}"))?;
            if node.voltage != *voltage {
                return Err(format!("{id}.{role} : tension incompatible avec {node_id}"));
            }
            let is_interface = node.scope.is_none()
                && parent.is_some_and(|parent| {
                    parent
                        .terminals
                        .iter()
                        .any(|(_, boundary)| boundary == node_id)
                });
            if node.scope != asset.parent && !is_interface {
                return Err(format!(
                    "{id}.{role} : nœud {node_id} hors du périmètre autorisé"
                ));
            }
            if !asset_nodes.insert(*node_id) {
                return Err(format!(
                    "{id} : plusieurs bornes utilisent le nœud {node_id}"
                ));
            }
            used_nodes.insert(*node_id);
        }

        if rules.span {
            let start = &nodes[asset.terminals[0].1];
            let end = &nodes[asset.terminals[1].1];
            if start.coordinates == end.coordinates {
                return Err(format!("{id} : tronçon extérieur de longueur nulle"));
            }
        }
    }

    if let Some(id) = nodes.keys().find(|id| !used_nodes.contains(*id)) {
        return Err(format!("{id} : nœud inutilisé"));
    }

    Ok(Pilot { nodes, assets })
}

fn read_nodes(input: &str) -> Result<BTreeMap<&str, Node<'_>>, String> {
    let mut nodes = BTreeMap::new();
    for row in rows(input, "nodes.tsv", "id\tvoltage\tscope\tx\ty")? {
        let [id, voltage, scope, x, y] = row?;
        let voltage = match voltage {
            "HTA" => Voltage::Hta,
            "BT" => Voltage::Bt,
            _ => return Err(format!("{id} : niveau de tension inconnu")),
        };
        let scope = optional(scope);
        let coordinates = if scope.is_none() {
            Some((coordinate(id, x)?, coordinate(id, y)?))
        } else if x == "-" && y == "-" {
            None
        } else {
            return Err(format!("{id} : coordonnées fournies pour un nœud interne"));
        };
        let node = Node {
            voltage,
            scope,
            coordinates,
        };
        if id == "-" || nodes.insert(id, node).is_some() {
            return Err(format!("{id} : identifiant de nœud absent ou en double"));
        }
    }
    if nodes.is_empty() {
        return Err("nodes.tsv : aucun nœud".into());
    }
    Ok(nodes)
}

fn read_assets(input: &str) -> Result<BTreeMap<&str, Asset<'_>>, String> {
    let mut assets = BTreeMap::new();
    let mut prm_ids = BTreeSet::new();
    let header = "id\ttype\tparent\tname\tstate\tprm\tterminals";
    for row in rows(input, "assets.tsv", header)? {
        let [id, kind, parent, name, state, prm, bindings] = row?;
        let rules = rules(kind).ok_or_else(|| format!("{id} : type d’ouvrage inconnu {kind}"))?;
        if name == "-" {
            return Err(format!("{id} : nom d’ouvrage absent"));
        }
        let valid_state = if rules.switch {
            matches!(state, "ouvert" | "ferme")
        } else {
            state == "-"
        };
        if !valid_state {
            return Err(format!("{id} : état incompatible avec le type {kind}"));
        }
        if let Some(prm) = optional(prm)
            && (kind != "point_raccordement" || !prm_ids.insert(prm))
        {
            return Err(format!("{id} : référence PRM non autorisée ou en double"));
        }
        let terminals = bindings
            .split(',')
            .map(|binding| binding.split_once('='))
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| format!("{id} : format de borne attendu, rôle=nœud"))?;
        if terminals.len() != rules.terminals.len()
            || !terminals
                .iter()
                .zip(rules.terminals)
                .all(|((role, _), (expected, _))| role == expected)
        {
            return Err(format!("{id} : bornes incompatibles avec le type {kind}"));
        }

        let asset = Asset {
            kind,
            parent: optional(parent),
            name,
            state: optional(state),
            prm: optional(prm),
            terminals,
        };
        if id == "-" || assets.insert(id, asset).is_some() {
            return Err(format!("{id} : identifiant d’ouvrage absent ou en double"));
        }
    }
    if assets.is_empty() {
        return Err("assets.tsv : aucun ouvrage".into());
    }
    Ok(assets)
}

fn optional(value: &str) -> Option<&str> {
    (value != "-").then_some(value)
}

fn coordinate(id: &str, raw: &str) -> Result<f64, String> {
    raw.parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
        .ok_or_else(|| format!("{id} : coordonnée Lambert-93 invalide {raw}"))
}

fn rows<'a, const N: usize>(
    input: &'a str,
    file: &'static str,
    header: &str,
) -> Result<impl Iterator<Item = Result<[&'a str; N], String>>, String> {
    let mut lines = input.lines();
    if lines.next() != Some(header) {
        return Err(format!("{file} : en-tête invalide"));
    }
    Ok(lines.enumerate().map(move |(index, line)| {
        let fields: Vec<_> = line.split('\t').collect();
        if fields.iter().any(|field| field.trim().is_empty()) {
            return Err(format!("{file}:{} : champ vide", index + 2));
        }
        fields
            .try_into()
            .map_err(|_| format!("{file}:{} : {N} champs attendus", index + 2))
    }))
}

#[cfg(test)]
mod tests {
    use super::check;

    const NODES: &str = include_str!("../data/pilot/nodes.tsv");
    const ASSETS: &str = include_str!("../data/pilot/assets.tsv");

    #[test]
    fn validates_pilot_with_windows_line_endings() {
        let nodes = NODES.replace('\n', "\r\n");
        let assets = ASSETS.replace('\n', "\r\n");
        let summary = check(&nodes, &assets).expect("jeu pilote valide");
        assert_eq!(
            (summary.assets, summary.nodes, summary.terminals),
            (30, 21, 52)
        );
    }

    #[test]
    fn rejects_connection_between_different_voltage_levels() {
        let assets = ASSETS.replace("depart=hta-source", "depart=bt-poste-1");
        let Err(error) = check(NODES, &assets) else {
            panic!("le départ HTA a été accepté sur un nœud BT");
        };
        assert!(error.contains("source-1.depart : tension incompatible"));
    }

    #[test]
    fn rejects_connection_into_another_substation() {
        let assets = ASSETS.replace("entree=hta-poste-1", "entree=hta-poste-2");
        let Err(error) = check(NODES, &assets) else {
            panic!("un tableau a été raccordé à la borne d’un autre poste");
        };
        assert!(error.contains("p1-hta.entree : nœud hta-poste-2 hors du périmètre"));
    }
}
