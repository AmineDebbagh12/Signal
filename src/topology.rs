use std::collections::{HashMap, VecDeque};

pub struct Asset {
    pub id: String,
    pub kind: String,
    pub state: Option<String>,
    pub nodes: Vec<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Trace<'a> {
    Reached {
        source: &'a str,
        assets: Vec<&'a str>,
    },
    Disconnected {
        open_switches: Vec<&'a str>,
    },
}

fn is_switch(asset: &Asset) -> bool {
    matches!(
        asset.kind.as_str(),
        "interrupteur_hta_aerien" | "interrupteur_hta_interne"
    )
}

fn is_link(asset: &Asset) -> bool {
    is_switch(asset)
        || matches!(
            asset.kind.as_str(),
            "troncon_hta_aerien"
                | "troncon_hta_souterrain"
                | "troncon_bt_aerien"
                | "troncon_bt_souterrain"
                | "tableau_hta"
                | "tableau_bt"
                | "transformateur_hta_bt"
                | "liaison_colonne_bt"
        )
}

pub fn trace<'a>(
    assets: &'a [Asset],
    point: &str,
    close_switch: Option<&str>,
) -> Result<Trace<'a>, String> {
    let point_asset = assets
        .iter()
        .find(|asset| asset.id == point && asset.kind == "point_raccordement")
        .ok_or_else(|| format!("Point de raccordement inconnu : {point}"))?;
    let [start] = point_asset.nodes.as_slice() else {
        return Err(format!("{point} : une borne de raccordement est attendue"));
    };
    if let Some(id) = close_switch
        && !assets
            .iter()
            .any(|asset| asset.id == id && is_switch(asset))
    {
        return Err(format!("Interrupteur inconnu : {id}"));
    }

    let mut sources = HashMap::new();
    let mut links: HashMap<&str, Vec<(&str, &str)>> = HashMap::new();
    let mut open_switches = Vec::new();

    for asset in assets {
        let id = asset.id.as_str();
        if asset.kind == "poste_source" {
            let [node] = asset.nodes.as_slice() else {
                return Err(format!("{id} : une borne de départ est attendue"));
            };
            sources.entry(node.as_str()).or_insert(id);
        }
        if is_link(asset) {
            let [a, b] = asset.nodes.as_slice() else {
                return Err(format!("{id} : deux bornes sont attendues"));
            };
            if asset.state.as_deref() == Some("ouvert") && close_switch != Some(id) {
                open_switches.push((id, a.as_str(), b.as_str()));
            } else {
                links.entry(a).or_default().push((b, id));
                links.entry(b).or_default().push((a, id));
            }
        }
    }

    let mut predecessors = HashMap::from([(start.as_str(), None)]);
    let mut queue = VecDeque::from([start.as_str()]);
    while let Some(node) = queue.pop_front() {
        if let Some(&source) = sources.get(node) {
            let mut path = Vec::new();
            let mut current = node;
            while let Some((previous, asset)) = predecessors[current] {
                path.push(asset);
                current = previous;
            }
            path.reverse();
            return Ok(Trace::Reached {
                source,
                assets: path,
            });
        }
        for &(neighbor, asset) in links.get(node).into_iter().flatten() {
            if let std::collections::hash_map::Entry::Vacant(entry) = predecessors.entry(neighbor) {
                entry.insert(Some((node, asset)));
                queue.push_back(neighbor);
            }
        }
    }

    let open_switches = open_switches
        .into_iter()
        .filter(|(_, a, b)| predecessors.contains_key(a) ^ predecessors.contains_key(b))
        .map(|(id, _, _)| id)
        .collect();
    Ok(Trace::Disconnected { open_switches })
}

#[cfg(test)]
mod tests {
    use super::{Asset, Trace, trace};
    use crate::pilot;

    fn assets() -> Vec<Asset> {
        pilot::bundled()
            .unwrap()
            .assets
            .into_iter()
            .map(|(id, asset)| Asset {
                id: id.into(),
                kind: asset.kind.into(),
                state: asset.state.map(str::to_owned),
                nodes: asset
                    .terminals
                    .into_iter()
                    .map(|(_, node)| node.into())
                    .collect(),
            })
            .collect()
    }

    #[test]
    fn follows_the_internal_transformer_to_the_source() {
        let assets = assets();
        assert_eq!(
            trace(&assets, "point-flat-1", None).unwrap(),
            Trace::Reached {
                source: "source-1",
                assets: vec![
                    "column-line-1",
                    "column-feed",
                    "bt-02",
                    "bt-01",
                    "p1-bt",
                    "p1-transformer",
                    "p1-switch",
                    "p1-hta",
                    "hta-02",
                    "hta-01",
                ],
            }
        );
    }

    #[test]
    fn detects_open_switch_and_can_simulate_closing_it() {
        let assets = assets();
        assert_eq!(
            trace(&assets, "point-house-2", None).unwrap(),
            Trace::Disconnected {
                open_switches: vec!["switch-1"]
            }
        );
        assert!(matches!(
            trace(&assets, "point-house-2", Some("switch-1")).unwrap(),
            Trace::Reached { source: "source-1", assets } if assets.contains(&"p2-transformer")
        ));
    }

    #[test]
    fn the_poste_does_not_bypass_an_open_internal_switch() {
        let mut assets = assets();
        let switch = assets
            .iter_mut()
            .find(|asset| asset.id == "p1-switch")
            .unwrap();
        switch.state = Some("ouvert".into());
        assert_eq!(
            trace(&assets, "point-flat-1", None).unwrap(),
            Trace::Disconnected {
                open_switches: vec!["p1-switch"]
            }
        );
    }
}
