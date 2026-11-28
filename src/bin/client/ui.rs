use std::{collections::BTreeMap, path::PathBuf, sync::mpsc, thread};

use eframe::egui::{
    self, Align2, Color32, FontId, Frame, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2,
};
use egui::pos2;

use crate::{
    model::{Asset, Draft, Network, Xy, check_line, kind_label, workspace_path},
    network::{self, SqlConnection, SqlResults},
};

const HTA: Color32 = Color32::from_rgb(166, 75, 20);
const BT: Color32 = Color32::from_rgb(0, 112, 113);
const INK: Color32 = Color32::from_rgb(31, 62, 66);
const MAP: Color32 = Color32::from_rgb(236, 243, 237);
const ACCENT: Color32 = Color32::from_rgb(133, 47, 120);

enum Job {
    Snapshot(Result<Draft, String>),
    Sql(Result<SqlResults, String>),
}

struct Properties {
    name: String,
    state: Option<String>,
    prm: String,
}

pub struct App {
    address: String,
    path: Option<PathBuf>,
    draft: Option<Draft>,
    status: String,
    error: bool,
    pending: Option<mpsc::Receiver<Job>>,
    replace: bool,
    search: String,
    selected: Option<String>,
    properties: Option<Properties>,
    diagram: Option<String>,
    add_vertex: bool,
    visible: [bool; 4],
    map_center: Xy,
    map_resolution: f64,
    map_size: Vec2,
    sql_tab: bool,
    sql: String,
    connection: SqlConnection,
    results: Option<SqlResults>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        cc.egui_ctx.set_visuals(egui::Visuals::light());
        let path = workspace_path();
        let mut app = Self {
            address: "http://127.0.0.1:3000".into(),
            path,
            draft: None,
            status: "Récupérez le réseau auprès du serveur SIGnal.".into(),
            error: false,
            pending: None,
            replace: false,
            search: String::new(),
            selected: None,
            properties: None,
            diagram: None,
            add_vertex: false,
            visible: [true, true, true, false],
            map_center: [700350.0, 6600100.0],
            map_resolution: 1.6,
            map_size: egui::vec2(700.0, 600.0),
            sql_tab: false,
            sql: "SELECT id, name, ST_Length(geom) AS longueur_m\nFROM signal_read.spans\nORDER BY id;".into(),
            connection: SqlConnection {
                port: 5432,
                database: "signal_pilot".into(),
                user: "signal_integration".into(),
                password: String::new(),
            },
            results: None,
        };
        if let Some(path) = &app.path {
            match Draft::read(path) {
                Ok(Some(draft)) => {
                    app.address = draft.server.clone();
                    app.draft = Some(draft);
                    app.fit();
                    app.notice("Copie locale rouverte.", false);
                }
                Err(error) => app.notice(format!("Copie locale illisible : {error}"), true),
                Ok(None) => {}
            }
        }
        app
    }

    fn notice(&mut self, message: impl Into<String>, error: bool) {
        self.status = message.into();
        self.error = error;
    }

    fn save(&mut self, message: &str) {
        let result = self
            .path
            .as_deref()
            .zip(self.draft.as_ref())
            .ok_or_else(|| "Dossier de données local indisponible.".to_owned())
            .and_then(|(path, draft)| draft.save(path));
        match result {
            Ok(()) => self.notice(message, false),
            Err(error) => self.notice(
                format!("Copie conservée en mémoire. Enregistrement impossible : {error}"),
                true,
            ),
        }
    }

    fn start(&mut self, ctx: &egui::Context, operation: impl FnOnce() -> Job + Send + 'static) {
        let (send, receive) = mpsc::channel();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let _ = send.send(operation());
            ctx.request_repaint();
        });
        self.pending = Some(receive);
    }

    fn select(&mut self, id: String) {
        if self.selected.as_deref() != Some(&id) {
            self.add_vertex = false;
            self.properties = None;
        }
        self.selected = Some(id);
    }

    fn fit(&mut self) {
        let Some(draft) = &self.draft else { return };
        let points = draft.working.nodes.iter().filter_map(|node| node.xy).chain(
            draft
                .working
                .assets
                .iter()
                .filter_map(|a| a.line.as_ref())
                .flatten()
                .copied(),
        );
        let mut min = [f64::INFINITY; 2];
        let mut max = [f64::NEG_INFINITY; 2];
        for xy in points {
            for axis in 0..2 {
                min[axis] = min[axis].min(xy[axis]);
                max[axis] = max[axis].max(xy[axis]);
            }
        }
        if min[0].is_finite() {
            self.map_center = [(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0];
            self.map_resolution = ((max[0] - min[0])
                / f64::from((self.map_size.x - 145.0).max(100.0)))
            .max((max[1] - min[1]) / f64::from((self.map_size.y - 115.0).max(100.0)))
            .max(0.1);
        }
    }

    fn header(&mut self, ui: &mut egui::Ui) {
        Frame::new().fill(INK).inner_margin(12).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new("SIGnal")
                        .strong()
                        .size(23.0)
                        .color(Color32::WHITE),
                );
                ui.label(RichText::new("Client de bureau").color(Color32::from_rgb(200, 230, 218)));
                ui.separator();
                for (sql, label) in [(false, "Réseau"), (true, "Console SQL")] {
                    let active = sql == self.sql_tab;
                    let text =
                        RichText::new(label).color(if active { INK } else { Color32::WHITE });
                    let fill = if active {
                        Color32::from_rgb(213, 238, 224)
                    } else {
                        Color32::from_rgb(48, 81, 85)
                    };
                    if ui
                        .add(egui::Button::new(text).fill(fill).selected(active))
                        .clicked()
                    {
                        self.sql_tab = sql;
                    }
                }
            });
        });
        ui.add_space(6.0);
        if !self.sql_tab {
            let changed = self.draft.as_ref().map_or(0, Draft::changed);
            ui.horizontal_wrapped(|ui| {
                ui.label("Serveur");
                ui.add(egui::TextEdit::singleline(&mut self.address).desired_width(210.0));
                if ui
                    .add_enabled(
                        self.pending.is_none() && (changed == 0 || self.replace),
                        egui::Button::new("Récupérer le réseau"),
                    )
                    .clicked()
                {
                    let address = self.address.clone();
                    self.notice("Récupération du réseau…", false);
                    self.start(ui.ctx(), move || Job::Snapshot(network::fetch(address)));
                }
                if changed > 0 {
                    ui.checkbox(
                        &mut self.replace,
                        "Remplacer le brouillon lors de la récupération",
                    );
                }
                if let Some(draft) = &self.draft {
                    ui.separator();
                    ui.label(format!(
                        "Base locale {} · {changed} ouvrage(s) modifié(s)",
                        &draft.base[..draft.base.len().min(8)]
                    ));
                }
            });
        }
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.heading("Ouvrages");
        ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Nom, identifiant, PRM"));
        ui.separator();
        for (index, label) in ["Tronçons HTA", "Tronçons BT", "Ouvrages", "Nœuds"]
            .into_iter()
            .enumerate()
        {
            ui.checkbox(&mut self.visible[index], label);
        }
        ui.separator();
        let Some(draft) = &self.draft else { return };
        let query = self.search.to_lowercase();
        let mut picked = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            for asset in &draft.working.assets {
                if (query.is_empty() && asset.parent.is_some())
                    || (!query.is_empty()
                        && !format!(
                            "{} {} {}",
                            asset.id,
                            asset.name,
                            asset.prm.as_deref().unwrap_or("")
                        )
                        .to_lowercase()
                        .contains(&query))
                {
                    continue;
                }
                if ui
                    .selectable_label(self.selected.as_deref() == Some(&asset.id), &asset.name)
                    .on_hover_text(format!("{} · {}", kind_label(&asset.kind), asset.id))
                    .clicked()
                {
                    picked = Some((asset.id.clone(), asset.parent.clone()));
                }
            }
        });
        if let Some((id, parent)) = picked {
            self.diagram = parent;
            self.select(id);
        }
    }

    fn inspector(&mut self, ui: &mut egui::Ui) {
        ui.heading("Fiche ouvrage");
        let Some(draft) = &mut self.draft else { return };
        let Some(id) = self.selected.clone() else {
            ui.label("Sélectionnez un ouvrage sur la carte ou dans la liste.");
            return;
        };
        let data = &mut draft.working;
        let Some(asset) = data.asset(&id) else { return };
        let properties = self.properties.get_or_insert_with(|| Properties {
            name: asset.name.clone(),
            state: asset.state.clone(),
            prm: asset.prm.clone().unwrap_or_default(),
        });
        let mut edited = asset.clone();
        let mut reconnect = None;
        let mut modified = false;
        let mut warning = None;
        egui::ScrollArea::vertical().id_salt(&id).show(ui, |ui| {
            ui.label(RichText::new(kind_label(&asset.kind)).color(BT).strong());
            ui.label(RichText::new(&asset.name).size(17.0).strong());
            ui.monospace(&asset.id);
            ui.separator();
            ui.label("Nom");
            ui.text_edit_singleline(&mut properties.name);
            if let Some(state) = &mut properties.state {
                ui.horizontal(|ui| {
                    ui.label("État");
                    ui.selectable_value(state, "ouvert".into(), "Ouvert");
                    ui.selectable_value(state, "ferme".into(), "Fermé");
                });
            }
            if asset.kind == "point_raccordement" {
                ui.label("Référence PRM");
                ui.text_edit_singleline(&mut properties.prm);
            }
            if ui.button("Appliquer la fiche").clicked() {
                let name = properties.name.trim();
                let prm = properties.prm.trim();
                if name.is_empty() || name.chars().count() > 160 || prm.chars().count() > 40 {
                    warning = Some("Nom ou référence PRM invalide.".into());
                } else if !prm.is_empty()
                    && data
                        .assets
                        .iter()
                        .any(|other| other.id != asset.id && other.prm.as_deref() == Some(prm))
                {
                    warning = Some("Cette référence PRM existe déjà dans le brouillon.".into());
                } else {
                    edited.name = name.into();
                    edited.prm = (!prm.is_empty()).then(|| prm.to_owned());
                    edited.state.clone_from(&properties.state);
                }
            }
            ui.separator();
            ui.strong("Raccordements");
            for (index, terminal) in asset.terminals.iter().enumerate() {
                let mut value = terminal.node.clone();
                let candidates = data.candidates(asset, index);
                let voltage = data.node(&value).map_or("", |node| node.voltage.as_str());
                ui.label(format!("{} · {voltage}", terminal.role.to_uppercase()));
                ui.add_enabled_ui(candidates.len() > 1, |ui| {
                    egui::ComboBox::from_id_salt((&id, index))
                        .width(170.0)
                        .selected_text(&value)
                        .show_ui(ui, |ui| {
                            for node in candidates {
                                ui.selectable_value(&mut value, node.id.clone(), &node.id);
                            }
                        });
                });
                if value != terminal.node {
                    reconnect = Some((index, value));
                }
            }
            if let Some(line) = &mut edited.line {
                ui.separator();
                ui.strong("Tracé");
                ui.toggle_value(&mut self.add_vertex, "Ajouter des sommets depuis la carte");
                if self.add_vertex {
                    ui.label("Cliquez sur la carte dans l’ordre du tracé.");
                }
                let mut remove = None;
                for (index, [x, y]) in line.iter().enumerate().skip(1).take(line.len() - 2) {
                    ui.horizontal(|ui| {
                        ui.monospace(format!("{x:.1} / {y:.1}"));
                        if ui.small_button("Retirer").clicked() {
                            remove = Some(index);
                        }
                    });
                }
                if let Some(index) = remove {
                    let removed = line.remove(index);
                    if let Err(error) = check_line(line) {
                        line.insert(index, removed);
                        warning = Some(error);
                    }
                }
            }
            if let Some(parent) = asset.parent.as_deref().and_then(|id| data.asset(id)) {
                ui.separator();
                ui.strong("Position dans le schéma");
                let initial = diagram_position(asset, &components(data, parent));
                let mut position = initial;
                ui.horizontal(|ui| {
                    ui.label("X %");
                    ui.add(
                        egui::DragValue::new(&mut position[0])
                            .range(5.0..=95.0)
                            .speed(0.25)
                            .max_decimals(1),
                    );
                    ui.label("Y %");
                    ui.add(
                        egui::DragValue::new(&mut position[1])
                            .range(5.0..=95.0)
                            .speed(0.25)
                            .max_decimals(1),
                    );
                });
                if position != initial {
                    edited.diagram = Some(position);
                }
            } else if is_container(asset) && ui.button("Ouvrir le schéma interne").clicked() {
                self.diagram = Some(id.clone());
                self.add_vertex = false;
            }
            if ui.button("Enregistrer la copie locale").clicked() {
                modified = true;
            }
        });
        if edited != *asset {
            *data.assets.iter_mut().find(|asset| asset.id == id).unwrap() = edited;
            modified = true;
        }
        if let Some((index, node)) = reconnect {
            match data.reconnect(&id, index, &node) {
                Ok(()) => modified = true,
                Err(error) => warning = Some(error),
            }
        }
        if modified {
            self.save("Brouillon enregistré sur ce poste.");
        }
        if let Some(error) = warning {
            self.notice(error, true);
        }
    }

    fn map(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading("Carte du réseau");
            ui.label("Lambert-93");
            if ui.button("Recentrer").clicked() {
                self.fit();
            }
            if ui.small_button("−").clicked() {
                self.map_resolution = (self.map_resolution * 1.35).min(200.0);
            }
            if ui.small_button("+").clicked() {
                self.map_resolution = (self.map_resolution / 1.35).max(0.05);
            }
        });
        let size = ui.available_size();
        self.map_size = size;
        let (response, painter) = ui.allocate_painter(size, Sense::click_and_drag());
        let rect = response.rect;
        painter.rect_filled(rect, 8, MAP);
        if response.dragged() {
            let delta = ui.input(|input| input.pointer.delta());
            self.map_center[0] -= f64::from(delta.x) * self.map_resolution;
            self.map_center[1] += f64::from(delta.y) * self.map_resolution;
        }
        if response.hovered() {
            let scroll = ui.input(|input| input.smooth_scroll_delta.y);
            if scroll != 0.0 {
                self.map_resolution =
                    (self.map_resolution * (-f64::from(scroll) / 380.0).exp()).clamp(0.05, 200.0);
            }
        }
        let center = self.map_center;
        let resolution = self.map_resolution;
        let origin = rect.center();
        let project = |[x, y]: Xy| {
            pos2(
                origin.x + ((x - center[0]) / resolution) as f32,
                origin.y - ((y - center[1]) / resolution) as f32,
            )
        };
        let unproject = |point: Pos2| {
            [
                center[0] + f64::from(point.x - origin.x) * resolution,
                center[1] - f64::from(point.y - origin.y) * resolution,
            ]
        };
        let grid = if resolution < 3.0 { 100.0 } else { 500.0 };
        let [left, top] = unproject(rect.left_top());
        let [right, bottom] = unproject(rect.right_bottom());
        if (right - left) / grid < 100.0 && (top - bottom) / grid < 100.0 {
            let stroke = Stroke::new(1.0, Color32::from_rgb(211, 225, 214));
            let mut x = (left / grid).ceil() * grid;
            while x < right {
                let pixel = project([x, top]).x;
                painter.vline(pixel, rect.y_range(), stroke);
                x += grid;
            }
            let mut y = (bottom / grid).ceil() * grid;
            while y < top {
                let pixel = project([left, y]).y;
                painter.hline(rect.x_range(), pixel, stroke);
                y += grid;
            }
        }
        let Some(draft) = &mut self.draft else {
            painter.text(
                origin,
                Align2::CENTER_CENTER,
                "Aucun réseau chargé",
                FontId::proportional(18.0),
                INK,
            );
            return;
        };
        let selected = self.selected.as_deref();
        let click = if response.clicked() {
            response.interact_pointer_pos()
        } else {
            None
        };
        let data = &mut draft.working;
        let mut hit: Option<(f32, String)> = None;
        let mut consider = |distance: f32, id: &str| {
            if distance < 10.0 && hit.as_ref().is_none_or(|(best, _)| distance < *best) {
                hit = Some((distance, id.into()));
            }
        };
        for asset in &data.assets {
            let Some(line) = &asset.line else { continue };
            let hta = asset.kind.starts_with("troncon_hta");
            if !self.visible[usize::from(!hta)] {
                continue;
            }
            let active = selected == Some(&asset.id);
            let color = if active {
                ACCENT
            } else if hta {
                HTA
            } else {
                BT
            };
            let stroke = Stroke::new(if active { 4.5 } else { 3.0 }, color);
            for pair in line.windows(2) {
                let ends = [project(pair[0]), project(pair[1])];
                if asset.kind.ends_with("souterrain") {
                    painter.extend(egui::Shape::dashed_line(&ends, stroke, 8.0, 5.0));
                } else {
                    painter.line_segment(ends, stroke);
                }
                if let Some(click) = click {
                    consider(segment_distance(click, ends), &asset.id);
                }
            }
            if active {
                for point in &line[1..line.len() - 1] {
                    painter.circle_filled(project(*point), 4.0, ACCENT);
                }
            }
        }
        if self.visible[2] {
            for asset in data
                .assets
                .iter()
                .filter(|asset| asset.parent.is_none() && asset.line.is_none())
            {
                let Some(xy) = asset
                    .terminals
                    .first()
                    .and_then(|term| data.node(&term.node))
                    .and_then(|node| node.xy)
                else {
                    continue;
                };
                let point = project(xy);
                let active = selected == Some(&asset.id);
                let station = asset.kind.starts_with("poste_");
                let color = if active {
                    ACCENT
                } else if asset.state.as_deref() == Some("ouvert") {
                    HTA
                } else {
                    INK
                };
                if station {
                    painter.rect_filled(Rect::from_center_size(point, Vec2::splat(13.0)), 2, color);
                    painter.text(
                        point + egui::vec2(0.0, -12.0),
                        Align2::CENTER_BOTTOM,
                        &asset.name,
                        FontId::proportional(12.5),
                        INK,
                    );
                } else {
                    painter.circle(point, 5.0, Color32::WHITE, Stroke::new(2.0, color));
                }
                if let Some(click) = click {
                    consider((click.distance(point) - 5.0).max(0.0), &asset.id);
                }
            }
        }
        if self.visible[3] {
            for xy in data.nodes.iter().filter_map(|node| node.xy) {
                painter.circle(project(xy), 2.5, Color32::WHITE, Stroke::new(1.0, INK));
            }
        }
        if let Some(pointer) = response.hover_pos() {
            let [x, y] = unproject(pointer);
            painter.text(
                rect.right_bottom() - egui::vec2(10.0, 12.0),
                Align2::RIGHT_BOTTOM,
                format!("X {x:.1} · Y {y:.1} m"),
                FontId::monospace(12.0),
                INK,
            );
        }
        if let Some(click) = click {
            if self.add_vertex
                && self.pending.is_none()
                && let Some(asset) = data
                    .assets
                    .iter_mut()
                    .find(|asset| selected == Some(&asset.id))
                && let Some(line) = &mut asset.line
            {
                let index = line.len() - 1;
                if index > 1000 {
                    self.notice(
                        "Le tracé accepte jusqu’à 1 000 sommets intermédiaires.",
                        true,
                    );
                    return;
                }
                line.insert(
                    index,
                    unproject(click).map(|value| (value * 100.0).round() / 100.0),
                );
                if let Err(error) = check_line(line) {
                    line.remove(index);
                    self.notice(error, true);
                } else {
                    self.save("Tracé enregistré dans le brouillon.");
                }
            } else if let Some((_, id)) = hit {
                self.select(id);
            }
        }
    }

    fn diagram(&mut self, ui: &mut egui::Ui) {
        let Some(parent) = self.diagram.clone() else {
            return;
        };
        let Some(data) = self.draft.as_ref().map(|draft| &draft.working) else {
            return;
        };
        let Some(asset) = data.asset(&parent) else {
            return;
        };
        let mut back = false;
        ui.horizontal(|ui| {
            back = ui.button("Revenir à la carte").clicked();
            ui.heading(&asset.name);
        });
        if back {
            self.diagram = None;
            self.select(parent);
            return;
        }
        let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::click());
        let rect = response.rect;
        painter.rect_filled(rect, 8, MAP);
        let project = |[x, y]: Xy| {
            pos2(
                rect.left() + rect.width() * (x as f32 / 100.0),
                rect.top() + rect.height() * (y as f32 / 100.0),
            )
        };
        let children = components(data, asset);
        let mut nodes = BTreeMap::<&str, Vec<Pos2>>::new();
        let mut boxes = Vec::new();
        for child in &children {
            let point = project(diagram_position(child, &children));
            for terminal in &child.terminals {
                nodes.entry(&terminal.node).or_default().push(point);
            }
            boxes.push((
                child,
                Rect::from_center_size(point, egui::vec2(108.0, 47.0)),
            ));
        }
        let mut boundary = Vec::new();
        for (index, terminal) in asset.terminals.iter().enumerate() {
            let point = project([if index == 0 { 5.0 } else { 95.0 }, 48.0]);
            nodes.entry(&terminal.node).or_default().push(point);
            boundary.push((point, terminal.role.to_uppercase()));
        }
        for (id, points) in nodes {
            if points.len() < 2 {
                continue;
            }
            let color = if data.node(id).is_some_and(|node| node.voltage == "HTA") {
                HTA
            } else {
                BT
            };
            let junction = pos2(
                points.iter().map(|p| p.x).sum::<f32>() / points.len() as f32,
                points.iter().map(|p| p.y).sum::<f32>() / points.len() as f32,
            );
            for &point in &points {
                painter.line_segment([point, junction], Stroke::new(2.5, color));
            }
            if points.len() > 2 {
                painter.circle_filled(junction, 4.0, color);
            }
        }
        for (point, label) in boundary {
            painter.rect_filled(
                Rect::from_center_size(point, egui::vec2(46.0, 24.0)),
                4,
                INK,
            );
            painter.text(
                point,
                Align2::CENTER_CENTER,
                label,
                FontId::monospace(11.0),
                Color32::WHITE,
            );
        }
        let mut picked = None;
        for (child, bounds) in boxes {
            let active = self.selected.as_deref() == Some(&child.id);
            painter.rect(
                bounds,
                7,
                Color32::WHITE,
                Stroke::new(
                    if active { 2.5 } else { 1.0 },
                    if active { ACCENT } else { BT },
                ),
                StrokeKind::Inside,
            );
            painter.text(
                bounds.center() - egui::vec2(0.0, 6.0),
                Align2::CENTER_CENTER,
                &child.id,
                FontId::monospace(12.0),
                INK,
            );
            painter.text(
                bounds.center() + egui::vec2(0.0, 9.0),
                Align2::CENTER_CENTER,
                short_kind(&child.kind),
                FontId::proportional(11.0),
                INK,
            );
            if ui
                .interact(bounds, ui.scope_id().with(&child.id), Sense::click())
                .on_hover_text(&child.name)
                .clicked()
            {
                picked = Some(child.id.clone());
            }
        }
        if let Some(id) = picked {
            self.select(id);
        }
    }

    fn sql_console(&mut self, ui: &mut egui::Ui) {
        ui.heading("Requêtes SQL");
        ui.label(
            "Connexion PostgreSQL sur le port local ou transféré. Utilisez un compte de lecture.",
        );
        ui.horizontal_wrapped(|ui| {
            ui.label("Port");
            ui.add(egui::DragValue::new(&mut self.connection.port).range(1..=65535));
            ui.label("Base");
            ui.add(egui::TextEdit::singleline(&mut self.connection.database).desired_width(120.0));
            ui.label("Compte");
            ui.add(egui::TextEdit::singleline(&mut self.connection.user).desired_width(145.0));
            ui.label("Mot de passe");
            ui.add(
                egui::TextEdit::singleline(&mut self.connection.password)
                    .password(true)
                    .desired_width(115.0),
            );
        });
        ui.add(
            egui::TextEdit::multiline(&mut self.sql)
                .font(egui::TextStyle::Monospace)
                .code_editor()
                .desired_rows(6)
                .desired_width(f32::INFINITY),
        );
        if ui
            .add_enabled(
                self.pending.is_none() && !self.sql.trim().is_empty(),
                egui::Button::new("Exécuter"),
            )
            .clicked()
        {
            let connection = self.connection.clone();
            let sql = self.sql.clone();
            self.results = None;
            self.notice("Requête en cours…", false);
            self.start(ui.ctx(), move || Job::Sql(network::query(connection, sql)));
        }
        if let Some(results) = &self.results {
            ui.separator();
            ui.label(if results.truncated {
                "500 premières lignes".into()
            } else {
                format!("{} ligne(s)", results.rows.len())
            });
            egui::ScrollArea::both().show(ui, |ui| {
                egui::Grid::new("sql-results").striped(true).show(ui, |ui| {
                    for column in &results.columns {
                        ui.strong(column);
                    }
                    ui.end_row();
                    for row in &results.rows {
                        for value in row {
                            ui.monospace(value.as_deref().unwrap_or("NULL"));
                        }
                        ui.end_row();
                    }
                });
            });
        }
    }
}

impl eframe::App for App {
    fn logic(&mut self, _ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let Some(receiver) = &self.pending else {
            return;
        };
        let result = match receiver.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.pending = None;
                self.notice("La tâche en cours a été interrompue.", true);
                return;
            }
        };
        self.pending = None;
        match result {
            Job::Snapshot(Ok(draft)) => {
                self.draft = Some(draft);
                self.replace = false;
                self.selected = None;
                self.properties = None;
                self.diagram = None;
                self.add_vertex = false;
                self.fit();
                self.save("Réseau récupéré et copie locale enregistrée.");
            }
            Job::Sql(Ok(results)) => {
                self.results = Some(results);
                self.notice("Requête terminée.", false);
            }
            Job::Sql(Err(error)) | Job::Snapshot(Err(error)) => self.notice(error, true),
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::Panel::top("header").show(ui, |ui| self.header(ui));
        egui::Panel::bottom("status").show(ui, |ui| {
            ui.label(RichText::new(&self.status).color(if self.error {
                Color32::DARK_RED
            } else {
                INK
            }));
        });
        if self.sql_tab {
            egui::CentralPanel::default().show(ui, |ui| self.sql_console(ui));
            return;
        }
        egui::Panel::left("layers")
            .default_size(215.0)
            .show(ui, |ui| self.sidebar(ui));
        egui::Panel::right("details")
            .default_size(265.0)
            .size_range(225.0..=345.0)
            .resizable(true)
            .show(ui, |ui| {
                ui.add_enabled_ui(self.pending.is_none(), |ui| self.inspector(ui));
            });
        egui::CentralPanel::default().show(ui, |ui| {
            if self.diagram.is_some() {
                self.diagram(ui);
            } else {
                self.map(ui);
            }
        });
    }
}

fn is_container(asset: &Asset) -> bool {
    matches!(asset.kind.as_str(), "poste_hta_bt" | "colonne_montante")
}

fn short_kind(kind: &str) -> &str {
    if kind == "transformateur_hta_bt" {
        "Transformateur"
    } else {
        kind_label(kind)
    }
}

fn components<'a>(network: &'a Network, parent: &Asset) -> Vec<&'a Asset> {
    let mut assets: Vec<_> = network
        .assets
        .iter()
        .filter(|child| child.parent.as_deref() == Some(&parent.id))
        .collect();
    let order = [
        "tableau_hta",
        "interrupteur_hta_interne",
        "transformateur_hta_bt",
        "tableau_bt",
    ];
    assets.sort_by_key(|child| {
        (
            order
                .iter()
                .position(|kind| *kind == child.kind)
                .unwrap_or(4),
            &child.id,
        )
    });
    assets
}

fn diagram_position(asset: &Asset, children: &[&Asset]) -> Xy {
    asset.diagram.unwrap_or_else(|| {
        let index = children
            .iter()
            .position(|child| child.id == asset.id)
            .unwrap_or_default();
        if children.len() <= 4 {
            return [
                17.0 + index as f64 * 66.0 / children.len().saturating_sub(1).max(1) as f64,
                48.0,
            ];
        }
        let rows = children.len().div_ceil(3);
        [
            22.0 + (index % 3) as f64 * 28.0,
            26.0 + (index / 3) as f64 * 52.0 / (rows - 1) as f64,
        ]
    })
}

fn segment_distance(point: Pos2, [start, end]: [Pos2; 2]) -> f32 {
    let edge = end - start;
    let position = ((point - start).dot(edge) / edge.length_sq().max(f32::EPSILON)).clamp(0.0, 1.0);
    point.distance(start + edge * position)
}
