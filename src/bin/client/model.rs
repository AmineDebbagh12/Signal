use std::{
    collections::HashSet,
    fs,
    io::Write,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub type Xy = [f64; 2];

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Node {
    pub id: String,
    pub voltage: String,
    pub scope: Option<String>,
    pub xy: Option<Xy>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Terminal {
    pub role: String,
    pub node: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Asset {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub parent: Option<String>,
    pub state: Option<String>,
    pub prm: Option<String>,
    pub line: Option<Vec<Xy>>,
    pub diagram: Option<Xy>,
    pub terminals: Vec<Terminal>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Network {
    pub nodes: Vec<Node>,
    pub assets: Vec<Asset>,
}

impl Network {
    pub fn node(&self, id: &str) -> Option<&Node> {
        self.nodes.iter().find(|node| node.id == id)
    }

    pub fn asset(&self, id: &str) -> Option<&Asset> {
        self.assets.iter().find(|asset| asset.id == id)
    }

    pub fn check(&self) -> Result<(), String> {
        let mut ids = HashSet::new();
        for node in &self.nodes {
            if !ids.insert(&node.id) {
                return Err(format!("Nœud en double : {}", node.id));
            }
        }
        ids.clear();
        for asset in &self.assets {
            if !ids.insert(&asset.id)
                || asset
                    .terminals
                    .iter()
                    .any(|terminal| self.node(&terminal.node).is_none())
                || asset.line.as_ref().is_some_and(|line| line.len() < 2)
                || asset
                    .parent
                    .as_deref()
                    .is_some_and(|id| self.asset(id).is_none())
            {
                return Err(format!("Ouvrage incomplet ou en double : {}", asset.id));
            }
        }
        Ok(())
    }

    pub fn candidates(&self, asset: &Asset, index: usize) -> Vec<&Node> {
        let Some(terminal) = asset.terminals.get(index) else {
            return vec![];
        };
        let Some(current) = self.node(&terminal.node) else {
            return vec![];
        };
        let parent = asset.parent.as_deref().and_then(|id| self.asset(id));
        if self.assets.iter().any(|child| {
            child.parent.as_deref() == Some(&asset.id)
                && child
                    .terminals
                    .iter()
                    .any(|child_terminal| child_terminal.node == current.id)
        }) {
            return vec![current];
        }
        self.nodes
            .iter()
            .filter(|node| {
                node.voltage == current.voltage
                    && (node.scope == asset.parent
                        || (node.scope.is_none()
                            && parent.is_some_and(|parent| {
                                parent
                                    .terminals
                                    .iter()
                                    .any(|boundary| boundary.node == node.id)
                            })))
                    && !asset
                        .terminals
                        .iter()
                        .enumerate()
                        .any(|(i, t)| i != index && t.node == node.id)
            })
            .collect()
    }

    pub fn reconnect(&mut self, id: &str, index: usize, node: &str) -> Result<(), String> {
        let asset = self.asset(id).ok_or("Ouvrage inconnu.")?;
        let target = self
            .candidates(asset, index)
            .into_iter()
            .find(|candidate| candidate.id == node)
            .ok_or("Nœud incompatible avec la borne.")?;
        let mut asset = asset.clone();
        asset.terminals[index].node = node.into();
        if let Some(line) = &mut asset.line {
            let last = line.len() - 1;
            line[if index == 0 { 0 } else { last }] = target.xy.ok_or("Nœud sans coordonnées.")?;
            check_line(line)?;
        }
        *self.assets.iter_mut().find(|asset| asset.id == id).unwrap() = asset;
        Ok(())
    }
}

pub fn check_line(line: &[Xy]) -> Result<(), String> {
    if line.len() < 2
        || line.iter().flatten().any(|value| !value.is_finite())
        || line.windows(2).any(|pair| pair[0] == pair[1])
    {
        return Err(
            "Le tracé doit avoir des coordonnées finies et des sommets consécutifs distincts."
                .into(),
        );
    }
    Ok(())
}

#[derive(Deserialize, Serialize)]
pub struct Draft {
    pub server: String,
    pub base: String,
    original: Network,
    pub working: Network,
}

impl Draft {
    pub fn new(server: String, snapshot: Network) -> Result<Self, String> {
        snapshot.check()?;
        let content = serde_json::to_vec(&snapshot).map_err(|error| error.to_string())?;
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let base = Sha256::digest(content)
            .iter()
            .flat_map(|byte| {
                [
                    HEX[(byte >> 4) as usize] as char,
                    HEX[(byte & 15) as usize] as char,
                ]
            })
            .collect();
        Ok(Self {
            server,
            base,
            original: snapshot.clone(),
            working: snapshot,
        })
    }

    pub fn changed(&self) -> usize {
        self.original
            .assets
            .iter()
            .zip(&self.working.assets)
            .filter(|(original, working)| original != working)
            .count()
    }

    pub fn read(path: &Path) -> Result<Option<Self>, String> {
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.to_string()),
        };
        let draft: Self = serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
        draft.original.check()?;
        draft.working.check()?;
        Ok(Some(draft))
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let directory = path
            .parent()
            .ok_or("Dossier local du brouillon introuvable.")?;
        fs::create_dir_all(directory).map_err(|error| error.to_string())?;
        let mut temp =
            tempfile::NamedTempFile::new_in(directory).map_err(|error| error.to_string())?;
        serde_json::to_writer(&mut temp, self).map_err(|error| error.to_string())?;
        temp.flush().map_err(|error| error.to_string())?;
        temp.as_file()
            .sync_all()
            .map_err(|error| error.to_string())?;
        temp.persist(path).map_err(|error| error.to_string())?;
        Ok(())
    }
}

pub fn workspace_path() -> Option<PathBuf> {
    let path = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .map(|path| path.join("SIGnal"))
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share"))
            })
            .map(|path| path.join("signal"))
    };
    path.map(|path| path.join("draft.json"))
}

pub fn kind_label(kind: &str) -> &str {
    match kind {
        "poste_source" => "Poste source",
        "poste_hta_bt" => "Poste HTA/BT",
        "troncon_hta_aerien" => "Tronçon HTA aérien",
        "troncon_hta_souterrain" => "Tronçon HTA souterrain",
        "troncon_bt_aerien" => "Tronçon BT aérien",
        "troncon_bt_souterrain" => "Tronçon BT souterrain",
        "interrupteur_hta_aerien" | "interrupteur_hta_interne" => "Interrupteur",
        "boite_jonction_hta" => "Boîte de jonction",
        "emergence_bt" => "Émergence BT",
        "colonne_montante" => "Colonne montante",
        "liaison_colonne_bt" => "Liaison de colonne",
        "transformateur_hta_bt" => "Transformateur HTA/BT",
        "tableau_hta" => "Tableau HTA",
        "tableau_bt" => "Tableau BT",
        "point_raccordement" => "Point de raccordement",
        _ => kind,
    }
}
