//! Context Board: background-only read access and explicit configuration changes.
use super::{
    presentation::{self, CardPresentation},
    theme,
};
use crate::{
    config::Config,
    memory::{self, Card, State, Summary},
    registry::Workspace,
};
use eframe::egui::{self, Color32, RichText};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
};

const PAPER: [Color32; 6] = [
    Color32::from_rgb(245, 230, 168),
    Color32::from_rgb(189, 221, 244),
    Color32::from_rgb(200, 230, 201),
    Color32::from_rgb(220, 204, 244),
    Color32::from_rgb(245, 206, 181),
    Color32::from_rgb(242, 197, 207),
];
#[derive(Clone)]
struct Project {
    name: String,
    count: Option<i64>,
    date: Option<String>,
}
struct Data {
    cards: Vec<Card>,
    presentations: BTreeMap<String, CardPresentation>,
    projects: Vec<Project>,
    provider: State,
    history: Vec<Summary>,
    detail: Option<Summary>,
    selection: Option<String>,
}
pub enum Event {
    Open(String),
    Favorite(String),
    SaveMappings(BTreeMap<String, String>),
    SaveColor(String, u8),
}
#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Filter {
    #[default]
    All,
    Ready,
    Favorite,
    Unmapped,
    Empty,
    Problem,
}
#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Sort {
    #[default]
    Recent,
    Name,
    Favorites,
}
pub struct Board {
    generation: u64,
    #[cfg(test)]
    note_rect: Option<egui::Rect>,
    #[cfg(test)]
    open_rect: Option<egui::Rect>,
    #[cfg(test)]
    star_rect: Option<egui::Rect>,
    #[cfg(test)]
    save_rect: Option<egui::Rect>,
    #[cfg(test)]
    privacy_rect: Option<egui::Rect>,
    #[cfg(test)]
    history_rects: BTreeMap<i64, egui::Rect>,
    #[cfg(test)]
    selector_rects: BTreeMap<String, egui::Rect>,
    #[cfg(test)]
    candidate_rects: BTreeMap<String, egui::Rect>,
    pending: bool,
    rx: Option<Receiver<(u64, Data)>>,
    cards: Vec<Card>,
    presentations: BTreeMap<String, CardPresentation>,
    projects: Vec<Project>,
    provider: Option<State>,
    privacy: bool,
    filter: Filter,
    sort: Sort,
    selected: Option<String>,
    selected_id: Option<i64>,
    history: Vec<Summary>,
    detail: Option<Summary>,
    link_open: bool,
    link_search: String,
    candidate_search: String,
    show_temporary: bool,
    drafts: BTreeMap<String, String>,
    allow_duplicates: bool,
    settings: Option<crate::config::EngramConfig>,
}
impl Default for Board {
    fn default() -> Self {
        Self {
            generation: 0,
            #[cfg(test)]
            note_rect: None,
            #[cfg(test)]
            open_rect: None,
            #[cfg(test)]
            star_rect: None,
            #[cfg(test)]
            save_rect: None,
            #[cfg(test)]
            privacy_rect: None,
            #[cfg(test)]
            history_rects: BTreeMap::new(),
            #[cfg(test)]
            selector_rects: BTreeMap::new(),
            #[cfg(test)]
            candidate_rects: BTreeMap::new(),
            pending: false,
            rx: None,
            cards: vec![],
            presentations: BTreeMap::new(),
            projects: vec![],
            provider: None,
            privacy: true,
            filter: Filter::All,
            sort: Sort::Recent,
            selected: None,
            selected_id: None,
            history: vec![],
            detail: None,
            link_open: false,
            link_search: String::new(),
            candidate_search: String::new(),
            show_temporary: false,
            drafts: BTreeMap::new(),
            allow_duplicates: false,
            settings: None,
        }
    }
}
impl Board {
    #[cfg(debug_assertions)]
    pub fn enable_synthetic_preview(&mut self) {
        let mode = std::env::var("WSX_SYNTHETIC_BOARD_PREVIEW").unwrap_or_default();
        self.privacy = mode == "private";
        self.link_open = mode == "mapping" || mode.starts_with("mapping:");
        if let Some(query) = mode.strip_prefix("mapping:") {
            self.link_search = query.to_owned();
        }
        self.selected = mode.strip_prefix("history:").map(str::to_owned);
    }
    pub fn is_running(&self) -> bool {
        self.rx.is_some()
    }
    pub fn invalidate(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.pending = true;
        self.cards.clear();
        self.presentations.clear();
        self.history.clear();
        self.detail = None;
        self.provider = None;
    }
    pub fn poll(
        &mut self,
        ctx: &egui::Context,
        cfg: &Config,
        workspaces: &[Workspace],
        discovery_ready: bool,
    ) {
        if self.settings.as_ref() != Some(&cfg.engram) {
            self.settings = Some(cfg.engram.clone());
            if self.link_open && self.drafts.is_empty() {
                self.drafts = cfg.engram.projects.clone();
                self.allow_duplicates = false;
            }
            self.invalidate();
        }
        if let Some(rx) = self.rx.take() {
            match rx.try_recv() {
                Ok((g, data)) => {
                    if g == self.generation {
                        self.cards = data.cards;
                        self.presentations = data.presentations;
                        self.projects = data.projects;
                        self.provider = Some(data.provider);
                        if data.selection == self.selected {
                            self.history = data.history;
                            self.detail = data.detail;
                        }
                    }
                }
                Err(TryRecvError::Empty) => self.rx = Some(rx),
                Err(TryRecvError::Disconnected) => self.provider = Some(State::ProviderError),
            }
        }
        if self.pending && self.rx.is_none() && discovery_ready {
            self.pending = false;
            let cfg = cfg.clone();
            let ws = workspaces.to_vec();
            let generation = self.generation;
            let private = self.privacy;
            let selection = self.selected.clone();
            let id = self.selected_id;
            let projects = self.link_open;
            let (tx, rx) = mpsc::channel();
            self.rx = Some(rx);
            let repaint = ctx.clone();
            thread::spawn(move || {
                let data = load(&cfg, &ws, private, selection, id, projects);
                let _ = tx.send((generation, data));
                repaint.request_repaint();
            });
        }
        if self.rx.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }
    fn choose(&mut self, name: String) {
        self.selected = Some(name);
        self.selected_id = None;
        self.invalidate();
    }
    pub fn render(
        &mut self,
        ui: &mut egui::Ui,
        cfg: &Config,
        workspaces: &[Workspace],
        search: &str,
    ) -> Option<Event> {
        let mut event = None;
        ui.horizontal_wrapped(|ui| {
            ui.heading("Context Board");
            ui.label(RichText::new("Memoria histórica - Engram").color(theme::TEXT_MUTED));
            ui.add_space(10.0);
            if ui.button("Actualizar").clicked() {
                self.invalidate();
            }
            let privacy_button = ui
                .button(if self.privacy {
                    "Privacidad: activada"
                } else {
                    "Privacidad: desactivada"
                })
                .on_hover_text("En privacidad solo se consultan metadatos");
            #[cfg(test)]
            {
                self.privacy_rect = Some(privacy_button.rect);
            }
            if privacy_button.clicked() {
                self.privacy = !self.privacy;
                self.invalidate();
            }
            if ui.button("Vincular proyectos").clicked() {
                self.drafts = cfg.engram.projects.clone();
                self.allow_duplicates = false;
                self.link_open = true;
                self.invalidate();
            }
        });
        let ready = self
            .cards
            .iter()
            .filter(|c| c.provider_status == State::Ready)
            .count();
        let empty = self
            .cards
            .iter()
            .filter(|c| c.provider_status == State::NoSummary)
            .count();
        let unmapped = workspaces
            .iter()
            .filter(|w| {
                !cfg.engram
                    .projects
                    .keys()
                    .any(|k| k.eq_ignore_ascii_case(&w.name))
            })
            .count();
        ui.label(
            RichText::new(format!(
                "{} proyectos   -   {} con contexto   -   {} sin resumen   -   {} sin vincular",
                workspaces.len(),
                if self.provider == Some(State::Ready) {
                    ready.to_string()
                } else {
                    "-".into()
                },
                if self.provider == Some(State::Ready) {
                    empty.to_string()
                } else {
                    "-".into()
                },
                unmapped
            ))
            .color(theme::TEXT_MUTED),
        );
        if let Some(state) = self.provider {
            if !matches!(state, State::Ready) {
                ui.colored_label(theme::WARN, format!("Engram: {}", label(state)));
            }
        } else {
            ui.label("Cargando memoria...");
        }
        ui.horizontal_wrapped(|ui| {
            egui::ComboBox::from_id_salt("board_filter")
                .selected_text(match self.filter {
                    Filter::All => "Todos",
                    Filter::Ready => "Con contexto",
                    Filter::Favorite => "Favoritos",
                    Filter::Unmapped => "Sin vincular",
                    Filter::Empty => "Sin resúmenes",
                    Filter::Problem => "Problemas",
                })
                .show_ui(ui, |ui| {
                    for (v, l) in [
                        (Filter::All, "Todos"),
                        (Filter::Ready, "Con contexto"),
                        (Filter::Favorite, "Favoritos"),
                        (Filter::Unmapped, "Sin vincular"),
                        (Filter::Empty, "Sin resúmenes"),
                        (Filter::Problem, "Problemas"),
                    ] {
                        ui.selectable_value(&mut self.filter, v, l);
                    }
                });
            egui::ComboBox::from_id_salt("board_sort")
                .selected_text(match self.sort {
                    Sort::Recent => "Contexto reciente",
                    Sort::Name => "Nombre",
                    Sort::Favorites => "Favoritos primero",
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.sort, Sort::Recent, "Contexto reciente");
                    ui.selectable_value(&mut self.sort, Sort::Name, "Nombre");
                    ui.selectable_value(&mut self.sort, Sort::Favorites, "Favoritos primero");
                });
            ui.label(
                RichText::new("Buscar: barra superior - fechas absolutas")
                    .small()
                    .color(theme::TEXT_MUTED),
            );
        });
        ui.add_space(8.0);
        let mut visible: Vec<_> = workspaces
            .iter()
            .filter(|w| {
                let c = self.cards.iter().find(|c| c.workspace == w.name);
                let fav = cfg
                    .favorites
                    .iter()
                    .any(|x| x.eq_ignore_ascii_case(&w.name));
                let matches = search.is_empty()
                    || w.name.to_lowercase().contains(&search.to_lowercase())
                    || w.alias
                        .as_ref()
                        .is_some_and(|a| a.to_lowercase().contains(&search.to_lowercase()));
                matches
                    && matches_filter(
                        self.filter,
                        c.map(|x| x.provider_status),
                        memory::resolve(cfg, w).is_some(),
                        fav,
                    )
            })
            .collect();
        visible.sort_by(|a, b| {
            let fav = |w: &Workspace| {
                cfg.favorites
                    .iter()
                    .any(|x| x.eq_ignore_ascii_case(&w.name))
            };
            let date = |w: &Workspace| {
                self.cards
                    .iter()
                    .find(|c| c.workspace == w.name)
                    .and_then(|c| c.summary_created_at.as_deref())
                    .unwrap_or("")
            };
            compare_sort(
                self.sort,
                &a.name,
                &b.name,
                date(a),
                date(b),
                fav(a),
                fav(b),
            )
        });
        let mut contextual = Vec::new();
        let mut empty = Vec::new();
        let mut unmapped = Vec::new();
        let mut problems = Vec::new();
        for w in visible {
            let state = self
                .cards
                .iter()
                .find(|c| c.workspace == w.name)
                .map(|c| c.provider_status);
            match state {
                Some(State::Ready) => contextual.push(w),
                Some(State::NoSummary) => empty.push(w),
                Some(State::MappingUnresolved) => unmapped.push(w),
                Some(_) => problems.push(w),
                None if memory::resolve(cfg, w).is_none() => unmapped.push(w),
                None => contextual.push(w),
            }
        }
        egui::ScrollArea::vertical()
            .id_salt("board_grid")
            .show(ui, |ui| {
                if !problems.is_empty() {
                    ui.colored_label(
                        theme::WARN,
                        format!("Problemas de proveedor o proyecto ({})", problems.len()),
                    );
                    self.draw_grid(ui, cfg, &problems, &mut event);
                }
                ui.heading(format!("Proyectos con contexto ({})", contextual.len()));
                self.draw_grid(ui, cfg, &contextual, &mut event);
                if self.filter == Filter::Empty {
                    ui.heading(format!("Sin res\u{fa}menes ({})", empty.len()));
                    self.draw_grid(ui, cfg, &empty, &mut event);
                } else {
                    egui::CollapsingHeader::new(format!("Sin res\u{fa}menes ({})", empty.len()))
                        .id_salt("board_empty_group")
                        .default_open(false)
                        .show(ui, |ui| self.draw_grid(ui, cfg, &empty, &mut event));
                }
                if self.filter == Filter::Unmapped {
                    ui.heading(format!(
                        "Pendientes de vinculaci\u{f3}n ({})",
                        unmapped.len()
                    ));
                    self.draw_grid(ui, cfg, &unmapped, &mut event);
                } else {
                    egui::CollapsingHeader::new(format!(
                        "Pendientes de vinculaci\u{f3}n ({})",
                        unmapped.len()
                    ))
                    .id_salt("board_unmapped_group")
                    .default_open(false)
                    .show(ui, |ui| self.draw_grid(ui, cfg, &unmapped, &mut event));
                }
            });
        self.link_window(ui.ctx(), cfg, workspaces, &mut event);
        self.detail_window(ui.ctx(), cfg, workspaces, &mut event);
        event
    }
    fn draw_grid(
        &mut self,
        ui: &mut egui::Ui,
        cfg: &Config,
        workspaces: &[&Workspace],
        event: &mut Option<Event>,
    ) {
        let columns = column_count(ui.available_width());
        let width =
            ((ui.available_width() - (columns - 1) as f32 * 10.0) / columns as f32).max(100.0);
        for row in workspaces.chunks(columns) {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                for ws in row {
                    self.draw_note(ui, cfg, ws, width, event);
                }
            });
            ui.add_space(10.0);
        }
    }
    fn draw_note(
        &mut self,
        ui: &mut egui::Ui,
        cfg: &Config,
        ws: &Workspace,
        width: f32,
        event: &mut Option<Event>,
    ) {
        let card = self.cards.iter().find(|c| c.workspace == ws.name).cloned();
        let present = self.presentations.get(&ws.name).cloned();
        let color = cfg
            .engram
            .board_colors
            .get(&ws.name)
            .copied()
            .unwrap_or_else(|| stable_color(&ws.name));
        let favorite = cfg
            .favorites
            .iter()
            .any(|x| x.eq_ignore_ascii_case(&ws.name));
        let text = Color32::from_rgb(34, 39, 48);
        let muted = Color32::from_rgb(70, 74, 80);
        let mut secondary = false;
        let mut body_clicked = false;
        egui::Frame::new()
            .fill(PAPER[color as usize % PAPER.len()])
            .corner_radius(8)
            .inner_margin(12)
            .show(ui, |ui| {
                ui.set_width((width - 24.0).max(70.0));
                ui.vertical(|ui| {
                    let height = if self.privacy
                        || card
                            .as_ref()
                            .is_none_or(|c| c.provider_status != State::Ready)
                    {
                        125.0
                    } else {
                        220.0
                    };
                    ui.set_min_height(height);
                    let content_top = ui.cursor().top();
                    ui.horizontal(|ui| {
                        let title = ws.alias.as_deref().unwrap_or(&ws.name);
                        ui.label(
                            RichText::new(presentation::compact(title, 28))
                                .strong()
                                .color(text),
                        )
                        .on_hover_text(title);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let menu = ui.menu_button("...", |ui| {
                                if ui.button("Vincular con Engram").clicked() {
                                    self.drafts = cfg.engram.projects.clone();
                                    self.allow_duplicates = false;
                                    self.link_open = true;
                                    self.invalidate();
                                    ui.close();
                                }
                                ui.label("Color de nota");
                                ui.horizontal(|ui| {
                                    for (i, color) in PAPER.iter().enumerate() {
                                        if ui.add(egui::Button::new("  ").fill(*color)).clicked() {
                                            *event =
                                                Some(Event::SaveColor(ws.name.clone(), i as u8));
                                            ui.close();
                                        }
                                    }
                                });
                            });
                            if menu.response.clicked() {
                                secondary = true;
                            }
                            let star = ui
                                .add(egui::Button::new("").min_size(egui::vec2(24.0, 24.0)))
                                .on_hover_text(if favorite {
                                    "Quitar de favoritos"
                                } else {
                                    "Fijar como favorito"
                                });
                            #[cfg(test)]
                            {
                                self.star_rect = Some(star.rect);
                            }
                            super::icons::paint_filled(
                                ui.painter(),
                                star.rect.shrink(5.0),
                                super::icons::Icon::Star,
                                Color32::from_rgb(230, 233, 240),
                                favorite,
                            );
                            if star.clicked() {
                                secondary = true;
                                *event = Some(Event::Favorite(ws.name.clone()));
                            }
                        });
                    });
                    let body_top = ui.cursor().top();
                    let body_rect = egui::Rect::from_min_max(
                        egui::pos2(ui.min_rect().left(), body_top),
                        egui::pos2(
                            ui.min_rect().left() + (width - 24.0).max(70.0),
                            (content_top + height - 32.0).max(body_top + 20.0),
                        ),
                    );
                    #[cfg(test)]
                    {
                        self.note_rect = Some(body_rect);
                    }
                    body_clicked = ui
                        .interact(
                            body_rect,
                            ui.scope_id().with(("note-body", &ws.name)),
                            egui::Sense::click(),
                        )
                        .clicked();
                    if let Some(c) = &card {
                        if c.provider_status != State::Ready {
                            ui.label(RichText::new(label(c.provider_status)).small().color(muted));
                        }
                        if let Some(date) = &c.summary_created_at {
                            ui.label(
                                RichText::new(format!(
                                    "{}  \u{b7}  {} {}",
                                    presentation::date(date),
                                    c.summary_count.unwrap_or(0),
                                    if c.summary_count == Some(1) {
                                        "resumen"
                                    } else {
                                        "res\u{fa}menes"
                                    }
                                ))
                                .small()
                                .color(muted),
                            )
                            .on_hover_text(date);
                        }
                        if !self.privacy {
                            if let Some(p) = &present {
                                if let Some(head) = &p.headline {
                                    ui.label(
                                        RichText::new(presentation::compact(head, 95))
                                            .strong()
                                            .color(text),
                                    )
                                    .on_hover_text(head);
                                }
                                if let Some(work) = &p.accomplishment {
                                    ui.label(
                                        RichText::new(presentation::compact(work, 145)).color(text),
                                    )
                                    .on_hover_text(work);
                                }
                                if let Some(next) = &p.next_step {
                                    ui.label(
                                        RichText::new(
                                            if next == "Sin pr\u{f3}ximos pasos registrados" {
                                                next.clone()
                                            } else {
                                                format!(
                                                    "Pr\u{f3}ximo: {}",
                                                    presentation::compact(next, 100)
                                                )
                                            },
                                        )
                                        .small()
                                        .strong()
                                        .color(muted),
                                    )
                                    .on_hover_text(next);
                                }
                            }
                        }
                    } else {
                        ui.label(RichText::new("Cargando...").small().color(muted));
                    }
                    let padding = (content_top + height - ui.cursor().top() - 28.0).max(0.0);
                    ui.add_space(padding);
                    ui.horizontal_wrapped(|ui| {
                        if ui.small_button("Historial").clicked() {
                            secondary = true;
                            self.choose(ws.name.clone());
                        }
                        let open_response = ui.small_button("Abrir workspace");
                        #[cfg(test)]
                        {
                            self.open_rect = Some(open_response.rect);
                        }
                        if open_response.clicked() {
                            secondary = true;
                            *event = Some(Event::Open(ws.name.clone()));
                        }
                    });
                });
            });
        if body_clicked && !secondary {
            self.choose(ws.name.clone());
        }
    }
    fn link_window(
        &mut self,
        ctx: &egui::Context,
        cfg: &Config,
        workspaces: &[Workspace],
        event: &mut Option<Event>,
    ) {
        if !self.link_open {
            return;
        }
        let mut open = true;
        egui::Window::new("Vincular proyectos con Engram")
            .open(&mut open).resizable(true).default_width(1040.0).default_height(590.0)
            .show(ctx, |ui| {
                ui.label("Las sugerencias son borradores; guardar exige confirmaci\u{f3}n y no modifica memorias.");
                ui.horizontal_wrapped(|ui| {
                    ui.label("Buscar workspace o proyecto:");
                    ui.add(egui::TextEdit::singleline(&mut self.link_search).desired_width(240.0));
                    ui.checkbox(&mut self.show_temporary, "Mostrar proyectos temporales");
                });
                let rows:Vec<_>=workspaces.iter().filter(|w| mapping_row_matches(w,&self.link_search,&self.projects,&self.drafts)).collect();
                ui.horizontal_wrapped(|ui| {
                    ui.label(format!("{} de {} workspaces", rows.len(),workspaces.len()));
                    if ui.button("Seleccionar coincidencias inequ\u{ed}vocas").on_hover_text("Prepara un borrador; no lo guarda").clicked(){
                        prepare_unambiguous(workspaces,&self.projects,&mut self.drafts,self.show_temporary);
                        self.allow_duplicates=false;
                    }
                });
                ui.label(RichText::new("Asociaci\u{f3}n actual y sugerencia son distintas. La igualdad de remote no prueba worktree.").small().color(theme::TEXT_MUTED));
                ui.separator();
                egui::ScrollArea::vertical().max_height(400.0).show(ui, |ui| {
                    ui.columns(5,|col| {for (c,title) in col.iter_mut().zip(["Workspace","Actual / borrador","Sugerencia y evidencia","Res\u{fa}menes / fecha","Acci\u{f3}n"]) {c.label(RichText::new(title).strong().small());}});
                    ui.separator();
                    for ws in rows {
                        let current=cfg.engram.projects.iter().find(|(k,_)|k.eq_ignore_ascii_case(&ws.name)).map(|(_,v)|v.as_str());
                        let draft=self.drafts.iter().find(|(k,_)|k.eq_ignore_ascii_case(&ws.name)).map(|(_,v)|v.clone());
                        let ranked=ranked_candidates(ws,&self.projects,current,draft.as_deref(),self.show_temporary);
                        let best=ranked.iter().find(|(_,score,_)|*score>0).map(|(p,score,why)|((*p).clone(),*score,why.clone()));
                        let info=draft.as_ref().and_then(|x|self.projects.iter().find(|p|p.name==*x)).or_else(||best.as_ref().map(|x|&x.0));
                        ui.push_id(&ws.name,|ui| {ui.columns(5,|col| {
                            col[0].label(RichText::new(presentation::compact(&ws.name,22)).strong()).on_hover_text(format!("{}\n{}\n{}",ws.name,ws.path.display(),ws.remote.as_deref().map(safe_remote).unwrap_or_default()));
                            if let Some(a)=&ws.alias {col[0].label(RichText::new(presentation::compact(a,20)).small());}
                            col[1].label(format!("Actual: {}",current.unwrap_or("Sin v\u{ed}nculo")));
                            if draft.as_deref()!=current {col[1].label(format!("Borrador: {}",draft.as_deref().unwrap_or("Sin v\u{ed}nculo")));}
                            if let Some((p,_,why))=&best {col[2].label(presentation::compact(&p.name,24)).on_hover_text(&p.name);col[2].label(RichText::new(why).small().color(theme::TEXT_MUTED));} else {col[2].label("Sin sugerencia");}
                            if let Some(p)=info {col[3].label(p.count.map(|n|n.to_string()).unwrap_or_else(||"?".into()));col[3].label(p.date.as_deref().map(presentation::date).unwrap_or_else(||"Sin fecha".into()));}else{col[3].label("-");}
                            let selector=egui::ComboBox::from_id_salt("selector").selected_text(draft.as_deref().unwrap_or("Elegir")).show_ui(&mut col[4],|ui| {
                                ui.label("Buscar candidato:");ui.text_edit_singleline(&mut self.candidate_search);
                                if ui.selectable_label(draft.is_none(),"Sin v\u{ed}nculo").clicked(){set_draft(&mut self.drafts,&ws.name,None);self.allow_duplicates=false;}
                                for (p,_,why) in &ranked {if !self.candidate_search.is_empty()&&!p.name.to_lowercase().contains(&self.candidate_search.to_lowercase()){continue;}
                                    let text=format!("{}  \u{b7} {}  \u{b7} {}",p.name,p.count.map(|x|x.to_string()).unwrap_or_else(||"?".into()),why);
                                    let candidate=ui.selectable_label(draft.as_deref()==Some(p.name.as_str()),text);
                                    #[cfg(test)] { self.candidate_rects.insert(p.name.clone(),candidate.rect); }
                                    if candidate.clicked(){set_draft(&mut self.drafts,&ws.name,Some(&p.name));self.allow_duplicates=false;}
                                }
                            });
                            #[cfg(test)] { self.selector_rects.insert(ws.name.clone(),selector.response.rect); }
                            #[cfg(not(test))] let _ = selector;
                        });});
                        ui.separator();
                    }
                });
                let shared=duplicates(&self.drafts);
                if shared {ui.colored_label(theme::WARN,"Varios workspaces comparten proyecto; no se atribuye memoria a un worktree.");ui.checkbox(&mut self.allow_duplicates,"Entiendo y confirmo la asociaci\u{f3}n compartida");}
                let save=ui.add_enabled(!shared||self.allow_duplicates,egui::Button::new("Confirmar y guardar asociaciones"));
                #[cfg(test)] { self.save_rect=Some(save.rect); }
                if save.clicked(){*event=Some(Event::SaveMappings(self.drafts.clone()));self.link_open=false;}
            });
        if !open {
            self.link_open = false;
        }
    }

    fn detail_window(
        &mut self,
        ctx: &egui::Context,
        cfg: &Config,
        workspaces: &[Workspace],
        event: &mut Option<Event>,
    ) {
        let Some(name) = self.selected.clone() else {
            return;
        };
        let mut open = true;
        egui::Window::new(format!("Contexto - {name}")).open(&mut open).resizable(true).default_width(650.0).show(ctx,|ui|{
            let project=workspaces.iter().find(|w|w.name==name).and_then(|w|memory::resolve(cfg,w)).unwrap_or("Sin vincular");
            ui.label(format!("Proyecto Engram: {project}"));ui.label(RichText::new("Memoria hist\u{f3}rica: no autoriza acciones ni certifica el estado actual.").small().color(theme::TEXT_MUTED));
            if self.privacy {ui.label("Privacidad activada: contenido oculto.");}
            if let Some(d)=&self.detail {
                ui.label(format!("Observaci\u{f3}n #{}  \u{b7}  {}",d.id,presentation::date(&d.created_at))).on_hover_text(&d.created_at);
                let p=presentation::present(d,&name,None);
                if let Some(title)=p.headline.as_ref(){ui.heading(title);}
                egui::ScrollArea::vertical().id_salt("memory_detail_scroll").max_height(260.0).show(ui,|ui|{
                    let sections=&p.sections;
                    for (heading,value) in [("Objetivo",&sections.goal),("Trabajo realizado",&sections.accomplished),("Descubrimientos",&sections.discoveries),("Pr\u{f3}ximos pasos",&sections.next),("Bloqueos",&sections.blockers),("Archivos relevantes",&sections.files),("Instrucciones hist\u{f3}ricas",&sections.instructions)] {
                        if let Some(value)=value{ui.label(RichText::new(heading).strong());ui.label(value);}
                    }
                    if let Some(raw)=&d.full_content {egui::CollapsingHeader::new("Ver memoria original").id_salt(("original",d.id)).default_open(false).show(ui,|ui|{ui.label(raw);});}
                });
            }
            ui.separator();ui.label(RichText::new("Historial reciente").strong());
            let active=self.selected_id.or_else(||self.detail.as_ref().map(|d|d.id));
            egui::ScrollArea::vertical().id_salt("memory_history_scroll").max_height(160.0).show(ui,|ui|{
                for item in self.history.clone(){
                    let title=presentation::present(&item,&name,None).headline.unwrap_or_else(||"Resumen registrado".into());
                    let text=format!("{}  \u{b7}  {}   #{}",presentation::date(&item.created_at),presentation::compact(&title,75),item.id);
                    let entry=ui.selectable_label(active==Some(item.id),text).on_hover_text(&item.created_at);
                    #[cfg(test)] { self.history_rects.insert(item.id,entry.rect); }
                    if entry.clicked(){self.selected_id=Some(item.id);self.invalidate();}
                }
            });
            if workspaces.iter().any(|w|w.name==name) && ui.button("Abrir workspace").clicked(){*event=Some(Event::Open(name.clone()));}
        });
        if !open {
            self.selected = None;
            self.selected_id = None;
            self.invalidate();
        }
    }
}

fn load(
    cfg: &Config,
    ws: &[Workspace],
    private: bool,
    selection: Option<String>,
    id: Option<i64>,
    want_projects: bool,
) -> Data {
    let result = memory::provider(cfg);
    let (provider, err) = match &result {
        Ok(p) => (Some(p), None),
        Err(e) => (None, Some(*e)),
    };
    let mut cards: Vec<_> = ws
        .iter()
        .map(|w| memory::card(cfg, provider, err, w, private))
        .collect();
    let mut projects = vec![];
    let mut presentations = BTreeMap::new();
    let mut history = vec![];
    let mut detail = None;
    if let Some(p) = provider {
        if !private {
            for card in &mut cards {
                if let (Some(project), Some(id)) = (&card.engram_project, card.summary_id) {
                    if let Ok(Some(summary)) = p.get_summary(project, id, false) {
                        presentations.insert(
                            card.workspace.clone(),
                            presentation::present(&summary, &card.workspace, card.summary_count),
                        );
                    }
                }
            }
        }
        if want_projects {
            if let Ok(names) = p.list_projects() {
                projects = names
                    .into_iter()
                    .map(|name| {
                        let stats = p.project_summary_stats(&name).ok();
                        Project {
                            name,
                            count: stats.as_ref().map(|x| x.summary_count),
                            date: stats.and_then(|x| x.latest_created_at),
                        }
                    })
                    .collect();
            }
        }
        if let Some(name) = &selection {
            if let Some(project) = ws
                .iter()
                .find(|w| &w.name == name)
                .and_then(|w| memory::resolve(cfg, w))
            {
                history = p.recent_summaries(project, 10, private).unwrap_or_default();
                let wanted = id.or_else(|| history.first().map(|x| x.id));
                if let Some(id) = wanted {
                    detail = p.get_summary(project, id, private).ok().flatten();
                }
            }
        }
    }
    Data {
        cards,
        presentations,
        projects,
        provider: err.unwrap_or(State::Ready),
        history,
        detail,
        selection,
    }
}
fn set_draft(drafts: &mut BTreeMap<String, String>, workspace: &str, project: Option<&str>) {
    drafts.retain(|k, _| !k.eq_ignore_ascii_case(workspace));
    if let Some(project) = project {
        drafts.insert(workspace.to_owned(), project.to_owned());
    }
}
fn temporary_project(name: &str) -> bool {
    let n = name.to_lowercase().replace('\\', "/");
    n.contains("/temp/")
        || n.contains("/tmp/")
        || n.contains("worktree")
        || n.contains("independent-audit")
        || n.starts_with("audit-")
        || n.starts_with("review-")
}
fn candidate_score(w: &Workspace, name: &str, confirmed: Option<&str>) -> (u16, String) {
    if confirmed.is_some_and(|x| x == name) {
        return (1000, "Vinculo confirmado".into());
    }
    let target = norm(name);
    if target.is_empty() {
        return (0, String::new());
    }
    let remote = w.remote.as_deref().map(safe_remote).unwrap_or_default();
    let repo = remote
        .rsplit(['/', ':'])
        .next()
        .unwrap_or("")
        .trim_end_matches(".git");
    let alias = w.alias.as_deref().unwrap_or("");
    if w.name.eq_ignore_ascii_case(name) {
        return (100, "Nombre exacto".into());
    }
    if !repo.is_empty() && norm(repo) == target && !alias.is_empty() && norm(alias) == target {
        return (95, "Remote y alias concordantes".into());
    }
    if !repo.is_empty() && norm(repo) == target {
        return (90, "Nombre de remote".into());
    }
    if !alias.is_empty() && alias.eq_ignore_ascii_case(name) {
        return (85, "Alias exacto".into());
    }
    if norm(&w.name) == target || (!alias.is_empty() && norm(alias) == target) {
        return (80, "Nombre normalizado".into());
    }
    if target.len() >= 4 && (norm(&w.name).contains(&target) || target.contains(&norm(&w.name))) {
        return (30, "Coincidencia parcial".into());
    }
    (0, String::new())
}
fn ranked_candidates<'a>(
    w: &Workspace,
    projects: &'a [Project],
    confirmed: Option<&str>,
    draft: Option<&str>,
    show_temporary: bool,
) -> Vec<(&'a Project, u16, String)> {
    let mut v: Vec<_> = projects
        .iter()
        .filter(|p| {
            show_temporary
                || !temporary_project(&p.name)
                || confirmed == Some(p.name.as_str())
                || draft == Some(p.name.as_str())
        })
        .map(|p| {
            let (n, why) = candidate_score(w, &p.name, confirmed);
            (
                p,
                n,
                if why.is_empty() {
                    "Seleccion manual".into()
                } else {
                    why
                },
            )
        })
        .collect();
    v.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then_with(|| b.0.count.unwrap_or(-1).cmp(&a.0.count.unwrap_or(-1)))
            .then_with(|| b.0.date.cmp(&a.0.date))
            .then_with(|| a.0.name.cmp(&b.0.name))
    });
    v
}
fn mapping_row_matches(
    w: &Workspace,
    search: &str,
    projects: &[Project],
    drafts: &BTreeMap<String, String>,
) -> bool {
    let q = search.trim().to_lowercase();
    if q.is_empty() {
        return true;
    }
    if w.name.to_lowercase().contains(&q)
        || w.alias
            .as_ref()
            .is_some_and(|a| a.to_lowercase().contains(&q))
        || w.remote
            .as_deref()
            .map(safe_remote)
            .unwrap_or_default()
            .to_lowercase()
            .contains(&q)
        || drafts
            .iter()
            .any(|(k, p)| k.eq_ignore_ascii_case(&w.name) && p.to_lowercase().contains(&q))
    {
        return true;
    }
    projects
        .iter()
        .any(|p| p.name.to_lowercase().contains(&q) && candidate_score(w, &p.name, None).0 > 0)
}
fn prepare_unambiguous(
    workspaces: &[Workspace],
    projects: &[Project],
    drafts: &mut BTreeMap<String, String>,
    show_temporary: bool,
) {
    let mut proposed = Vec::new();
    for w in workspaces {
        if drafts.keys().any(|x| x.eq_ignore_ascii_case(&w.name)) {
            continue;
        }
        let ranked = ranked_candidates(w, projects, None, None, show_temporary);
        if let Some((best, score, _)) = ranked.first() {
            if *score >= 80
                && ranked.get(1).is_none_or(|x| x.1 < *score)
                && !drafts.values().any(|x| x == &best.name)
            {
                proposed.push((w.name.clone(), best.name.clone()));
            }
        }
    }
    for (workspace, project) in &proposed {
        if proposed.iter().filter(|(_, p)| p == project).count() == 1 {
            drafts.insert(workspace.clone(), project.clone());
        }
    }
}
fn matches_filter(filter: Filter, state: Option<State>, mapped: bool, favorite: bool) -> bool {
    match filter {
        Filter::All => true,
        Filter::Ready => state == Some(State::Ready),
        Filter::Favorite => favorite,
        Filter::Unmapped => !mapped,
        Filter::Empty => state == Some(State::NoSummary),
        Filter::Problem => state.is_some_and(|s| {
            !matches!(
                s,
                State::Ready | State::NoSummary | State::MappingUnresolved
            )
        }),
    }
}
fn compare_sort(
    sort: Sort,
    a: &str,
    b: &str,
    ad: &str,
    bd: &str,
    af: bool,
    bf: bool,
) -> std::cmp::Ordering {
    match sort {
        Sort::Name => a.to_lowercase().cmp(&b.to_lowercase()),
        Sort::Favorites => bf.cmp(&af).then_with(|| a.cmp(b)),
        Sort::Recent => bd.cmp(ad).then_with(|| a.cmp(b)),
    }
}
fn label(s: State) -> &'static str {
    match s {
        State::Ready => "Contexto disponible",
        State::MappingUnresolved => "Vincular con Engram",
        State::ProjectNotFound => "Proyecto vinculado no encontrado",
        State::NoSummary => "Sin resúmenes registrados",
        State::DatabaseMissing => "Base de memoria no disponible",
        State::DatabaseBusy => "Memoria ocupada",
        State::PermissionDenied => "Acceso denegado",
        State::UnsupportedSchema => "El esquema de Engram requiere revisión",
        State::InvalidTimestamp => "Fecha de resumen invalida",
        State::ProviderError => "No se pudo acceder a la memoria",
        State::Disabled => "Engram deshabilitado",
    }
}
#[cfg(test)]
fn short(s: &str, n: usize) -> String {
    let mut out: String = s.chars().take(n).collect();
    if s.chars().count() > n {
        out.push('\u{2026}');
    }
    out
}
fn stable_color(s: &str) -> u8 {
    (s.bytes()
        .fold(0u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32))
        % 6) as u8
}
fn column_count(w: f32) -> usize {
    ((w + 10.0) / 290.0).floor().max(1.0) as usize
}
fn norm(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}
fn safe_remote(s: &str) -> String {
    let base = s
        .split('?')
        .next()
        .unwrap_or("")
        .split('#')
        .next()
        .unwrap_or("");
    if let Some((scheme, rest)) = base.split_once("://") {
        if let Some((_, host)) = rest.rsplit_once('@') {
            return format!("{scheme}://{host}");
        }
    }
    if let Some((_, host)) = base.split_once('@') {
        return host.to_string();
    }
    base.to_string()
}
#[cfg(test)]
fn suggestion(ws: &Workspace, p: &str) -> String {
    let target = norm(p);
    let remote = ws.remote.as_deref().map(safe_remote).unwrap_or_default();
    let repo = remote
        .rsplit(['/', ':'])
        .next()
        .unwrap_or("")
        .trim_end_matches(".git");
    let choices = [
        ("nombre", ws.name.as_str()),
        ("alias", ws.alias.as_deref().unwrap_or("")),
        ("remote", repo),
    ];
    let result = choices
        .iter()
        .find(|(_, v)| !v.is_empty() && norm(v) == target)
        .map(|(k, _)| (*k).to_owned())
        .unwrap_or_default();
    result
}
fn duplicates(m: &BTreeMap<String, String>) -> bool {
    let mut seen = BTreeSet::new();
    m.values().any(|v| !seen.insert(v.to_lowercase()))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn columns() {
        assert_eq!(column_count(250.0), 1);
        assert_eq!(column_count(900.0), 3);
    }
    #[test]
    fn duplicate_mapping() {
        let mut m = BTreeMap::new();
        m.insert("a".into(), "x".into());
        m.insert("b".into(), "x".into());
        assert!(duplicates(&m));
    }
    #[test]
    fn safe_and_unicode() {
        assert_eq!(
            safe_remote("https://token@example.com/repo.git?x=1"),
            "https://example.com/repo.git"
        );
        assert_eq!(short("\u{e1}\u{6f22}z", 2), "\u{e1}\u{6f22}\u{2026}");
    }
    #[test]
    fn generation_invalidates() {
        let mut b = Board::default();
        let old = b.generation;
        b.invalidate();
        assert_ne!(old, b.generation);
        assert!(b.cards.is_empty());
    }
    fn ws(name: &str) -> Workspace {
        Workspace {
            name: name.into(),
            path: std::path::PathBuf::from(name),
            alias: None,
            branch: "main".into(),
            remote: None,
            dirty: false,
            stack: vec![],
            worktrees: 0,
        }
    }
    #[test]
    fn suggestions_are_only_candidates() {
        let mut w = ws("alpha-ui");
        w.alias = Some("Cliente".into());
        w.remote = Some("https://user:secret@example.invalid/team/repo.git".into());
        assert_eq!(suggestion(&w, "alpha_ui"), "nombre");
        assert_eq!(suggestion(&w, "cliente"), "alias");
        assert_eq!(suggestion(&w, "repo"), "remote");
        assert!(suggestion(&w, "unrelated").is_empty());
    }
    #[test]
    fn stale_private_result_cannot_repopulate_board() {
        let cfg = Config::default();
        let (tx, rx) = mpsc::channel();
        let mut b = Board {
            settings: Some(cfg.engram.clone()),
            rx: Some(rx),
            ..Board::default()
        };
        let stale = b.generation;
        b.invalidate();
        tx.send((
            stale,
            Data {
                cards: vec![],
                presentations: BTreeMap::new(),
                projects: vec![Project {
                    name: "stale".into(),
                    count: None,
                    date: None,
                }],
                provider: State::Ready,
                history: vec![],
                detail: None,
                selection: None,
            },
        ))
        .unwrap();
        b.poll(&egui::Context::default(), &cfg, &[], false);
        assert!(b.projects.is_empty());
        assert!(b.privacy);
    }
    #[test]
    fn provider_data_is_scoped_and_private_mode_omits_content() {
        let dir = std::env::temp_dir().join(format!(
            "wsx-board-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("memory.db");
        let c = rusqlite::Connection::open(&path).unwrap();
        c.execute_batch("CREATE TABLE sessions(id TEXT PRIMARY KEY,project TEXT NOT NULL); CREATE TABLE observations(id INTEGER PRIMARY KEY,session_id TEXT NOT NULL,type TEXT NOT NULL,title TEXT NOT NULL,content TEXT NOT NULL,project TEXT,scope TEXT NOT NULL,created_at TEXT NOT NULL,deleted_at TEXT); INSERT INTO sessions VALUES('s','alpha'); INSERT INTO observations VALUES(1,'s','session_summary','Synthetic','## Goal
Synthetic only','alpha','project','2026-01-01 00:00:00',NULL);").unwrap();
        c.execute("INSERT INTO observations VALUES (2,'s','session_summary','Older','Old synthetic','alpha','project','2025-01-01 00:00:00',NULL)",[]).unwrap();
        drop(c);
        let mut cfg = Config::default();
        cfg.engram.database_path = path;
        cfg.engram.projects.insert("A".into(), "alpha".into());
        let workspaces = vec![ws("A"), ws("B")];
        let private = load(&cfg, &workspaces, true, Some("A".into()), None, false);
        assert_eq!(private.cards.len(), 2);
        assert_eq!(private.cards[0].provider_status, State::Ready);
        assert_eq!(private.cards[1].provider_status, State::MappingUnresolved);
        assert!(private.cards[0].summary_preview.is_none());
        assert!(private.detail.unwrap().full_content.is_none());
        let visible = load(&cfg, &workspaces, false, Some("A".into()), Some(1), false);
        assert_eq!(
            visible.detail.unwrap().full_content.as_deref(),
            Some(
                "## Goal
Synthetic only"
            )
        );
        let older = load(&cfg, &workspaces, false, Some("A".into()), Some(2), false);
        assert_eq!(older.history.len(), 2);
        assert_eq!(
            older.detail.unwrap().full_content.as_deref(),
            Some("Old synthetic")
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn filters_and_sorting_respect_explicit_state() {
        assert!(matches_filter(Filter::Unmapped, None, false, false));
        assert!(!matches_filter(Filter::Empty, None, false, false));
        assert!(matches_filter(
            Filter::Empty,
            Some(State::NoSummary),
            true,
            false
        ));
        assert!(matches_filter(
            Filter::Problem,
            Some(State::DatabaseBusy),
            true,
            false
        ));
        assert!(compare_sort(
            Sort::Recent,
            "a",
            "b",
            "2026-02-01",
            "2026-01-01",
            false,
            false
        )
        .is_lt());
        assert!(compare_sort(Sort::Favorites, "b", "a", "", "", true, false).is_lt());
        assert!(compare_sort(Sort::Name, "a", "B", "", "", false, false).is_lt());
    }
    #[test]
    fn ranking_search_and_temporary_visibility() {
        let mut w = ws("demo-api");
        w.remote = Some("https://example.invalid/owner/demo-api.git".into());
        let projects = vec![
            Project {
                name: "c:/tmp/audit-demo".into(),
                count: Some(999),
                date: None,
            },
            Project {
                name: "demo-api".into(),
                count: Some(4),
                date: None,
            },
            Project {
                name: "demo-api-extra".into(),
                count: Some(99),
                date: None,
            },
        ];
        let ranked = ranked_candidates(&w, &projects, None, None, false);
        assert_eq!(ranked[0].0.name, "demo-api");
        assert!(!ranked.iter().any(|x| x.0.name.contains("tmp")));
        let visible = ranked_candidates(&w, &projects, Some("c:/tmp/audit-demo"), None, false);
        assert_eq!(visible[0].0.name, "c:/tmp/audit-demo");
        assert!(mapping_row_matches(&w, "demo-api", &projects, &BTreeMap::new()));
        assert!(!mapping_row_matches(
            &ws("unrelated"),
            "demo-api",
            &projects,
            &BTreeMap::new()
        ));
        assert!(mapping_row_matches(
            &ws("UPPER"),
            "special",
            &projects,
            &BTreeMap::from([("upper".into(), "special-project".into())])
        ));
    }
    #[test]
    fn draft_batch_preserves_existing_and_rejects_ambiguity() {
        let a = ws("alpha");
        let b = ws("beta");
        let projects = vec![
            Project {
                name: "alpha".into(),
                count: Some(1),
                date: None,
            },
            Project {
                name: "beta".into(),
                count: Some(1),
                date: None,
            },
        ];
        let mut draft = BTreeMap::from([("alpha".into(), "existing".into())]);
        prepare_unambiguous(&[a, b], &projects, &mut draft, false);
        assert_eq!(draft.get("alpha").map(String::as_str), Some("existing"));
        assert_eq!(draft.get("beta").map(String::as_str), Some("beta"));
        let duplicates = vec![ws("alpha"), ws("ALPHA")];
        let mut ambiguous = BTreeMap::new();
        prepare_unambiguous(&duplicates, &projects, &mut ambiguous, false);
        assert!(ambiguous.is_empty());
    }
    #[test]
    fn synthetic_mapping_lifecycle_roundtrip() {
        let dir = std::env::temp_dir().join(format!(
            "wsx-mapping-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(dir.join("root")).unwrap();
        std::fs::create_dir_all(dir.join("skills")).unwrap();
        let path = dir.join("config.toml");
        let mut cfg = Config {
            root: dir.join("root"),
            skills_dir: dir.join("skills"),
            state_dir: dir.join("state"),
            ..Config::default()
        };
        cfg.favorites.push("keep".into());
        cfg.engram
            .projects
            .insert("alpha".into(), "project-a".into());
        crate::config::save_to(&path, &cfg).unwrap();
        let mut reloaded = crate::config::load_from(&path).unwrap();
        assert_eq!(
            reloaded.engram.projects.get("alpha").map(String::as_str),
            Some("project-a")
        );
        reloaded
            .engram
            .projects
            .insert("alpha".into(), "project-b".into());
        reloaded
            .engram
            .projects
            .insert("beta".into(), "project-c".into());
        crate::config::save_to(&path, &reloaded).unwrap();
        let mut again = crate::config::load_from(&path).unwrap();
        assert_eq!(
            again.engram.projects.get("alpha").map(String::as_str),
            Some("project-b")
        );
        assert_eq!(again.favorites, vec!["keep"]);
        again.engram.projects.remove("alpha");
        crate::config::save_to(&path, &again).unwrap();
        assert!(!crate::config::load_from(&path)
            .unwrap()
            .engram
            .projects
            .contains_key("alpha"));
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn draft_unlink_is_case_insensitive() {
        let mut m = BTreeMap::from([("demo".into(), "a".into())]);
        set_draft(&mut m, "DEMO", None);
        assert!(m.is_empty());
        set_draft(&mut m, "DEMO", Some("b"));
        assert_eq!(m.get("DEMO").map(String::as_str), Some("b"));
    }
    #[test]
    fn egui_pointer_harness_opens_card_and_workspace_without_crossing_actions() {
        let ctx = egui::Context::default();
        let cfg = Config::default();
        let workspace = ws("target-workspace");
        let mut b = Board::default();
        fn frame(
            ctx: &egui::Context,
            b: &mut Board,
            cfg: &Config,
            w: &Workspace,
            events: Vec<egui::Event>,
        ) -> Option<Event> {
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(700.0, 500.0),
                )),
                events,
                ..Default::default()
            };
            let mut event = None;
            let mut output = ctx.run_ui(raw, |ui| {
                b.draw_note(ui, cfg, w, 320.0, &mut event);
            });
            output.textures_delta.clear();
            event
        }
        fn pointer(pos: egui::Pos2, pressed: bool) -> Vec<egui::Event> {
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]
        }
        frame(&ctx, &mut b, &cfg, &workspace, vec![]);
        let rect = b.note_rect.unwrap();
        let body = rect.center();
        frame(&ctx, &mut b, &cfg, &workspace, pointer(body, true));
        frame(&ctx, &mut b, &cfg, &workspace, pointer(body, false));
        assert_eq!(b.selected.as_deref(), Some("target-workspace"));
        b.selected = None;
        frame(&ctx, &mut b, &cfg, &workspace, vec![]);
        let open = b.open_rect.unwrap().center();
        frame(&ctx, &mut b, &cfg, &workspace, pointer(open, true));
        let event = frame(&ctx, &mut b, &cfg, &workspace, pointer(open, false));
        assert!(matches!(event,Some(Event::Open(ref name)) if name=="target-workspace"));
        assert!(b.selected.is_none());
        frame(&ctx, &mut b, &cfg, &workspace, vec![]);
        let star = b.star_rect.unwrap().center();
        frame(&ctx, &mut b, &cfg, &workspace, pointer(star, true));
        let event = frame(&ctx, &mut b, &cfg, &workspace, pointer(star, false));
        assert!(matches!(event,Some(Event::Favorite(ref name)) if name=="target-workspace"));
        assert!(b.selected.is_none());
    }
    #[test]
    fn egui_mapping_confirm_emits_explicit_batch_without_writing() {
        let ctx = egui::Context::default();
        let cfg = Config::default();
        let workspaces = vec![ws("alpha"), ws("beta")];
        let mut b = Board {
            link_open: true,
            drafts: BTreeMap::from([
                ("alpha".into(), "project-a".into()),
                ("beta".into(), "project-b".into()),
            ]),
            ..Board::default()
        };
        fn frame(
            ctx: &egui::Context,
            b: &mut Board,
            cfg: &Config,
            ws: &[Workspace],
            events: Vec<egui::Event>,
        ) -> Option<Event> {
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1200.0, 800.0),
                )),
                events,
                ..Default::default()
            };
            let mut event = None;
            let mut output = ctx.run_ui(raw, |ui| b.link_window(ui.ctx(), cfg, ws, &mut event));
            output.textures_delta.clear();
            event
        }
        fn ptr(pos: egui::Pos2, pressed: bool) -> Vec<egui::Event> {
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]
        }
        frame(&ctx, &mut b, &cfg, &workspaces, vec![]);
        frame(&ctx, &mut b, &cfg, &workspaces, vec![]);
        let pos = b.save_rect.unwrap().center();
        frame(&ctx, &mut b, &cfg, &workspaces, ptr(pos, true));
        let event = frame(&ctx, &mut b, &cfg, &workspaces, ptr(pos, false));
        match event {
            Some(Event::SaveMappings(m)) => {
                assert_eq!(m.len(), 2);
                assert_eq!(m["alpha"], "project-a");
            }
            _ => panic!("confirmation did not emit a batch"),
        }
        assert!(cfg.engram.projects.is_empty());
    }
    #[test]
    fn egui_privacy_toggle_invalidates_inflight_generation() {
        let ctx = egui::Context::default();
        let cfg = Config::default();
        let (_tx, rx) = mpsc::channel();
        let mut b = Board {
            privacy: false,
            rx: Some(rx),
            ..Board::default()
        };
        b.presentations.insert(
            "a".into(),
            CardPresentation {
                headline: Some("synthetic secret".into()),
                ..CardPresentation::default()
            },
        );
        fn frame(ctx: &egui::Context, b: &mut Board, cfg: &Config, events: Vec<egui::Event>) {
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, 700.0),
                )),
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(raw, |ui| {
                b.render(ui, cfg, &[], "");
            });
            out.textures_delta.clear();
        }
        fn ptr(pos: egui::Pos2, pressed: bool) -> Vec<egui::Event> {
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]
        }
        frame(&ctx, &mut b, &cfg, vec![]);
        let pos = b.privacy_rect.unwrap().center();
        let old = b.generation;
        frame(&ctx, &mut b, &cfg, ptr(pos, true));
        frame(&ctx, &mut b, &cfg, ptr(pos, false));
        assert!(b.privacy);
        assert!(b.presentations.is_empty());
        assert!(b.generation > old);
        assert!(b.rx.is_some());
    }
    #[test]
    fn egui_history_click_selects_older_reference() {
        let ctx = egui::Context::default();
        let cfg = Config::default();
        let item = |id| Summary {
            id,
            project: "alpha".into(),
            title: None,
            created_at: "2026-01-01 10:00:00".into(),
            preview: None,
            next_step: None,
            goal: None,
            accomplished: None,
            relevant_files: None,
            full_content: None,
        };
        let mut b = Board {
            selected: Some("alpha".into()),
            history: vec![item(2), item(1)],
            detail: Some(item(2)),
            ..Board::default()
        };
        let ws = vec![self::ws("alpha")];
        fn frame(
            ctx: &egui::Context,
            b: &mut Board,
            cfg: &Config,
            ws: &[Workspace],
            events: Vec<egui::Event>,
        ) {
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1000.0, 700.0),
                )),
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(raw, |ui| {
                let mut e = None;
                b.detail_window(ui.ctx(), cfg, ws, &mut e)
            });
            out.textures_delta.clear();
        }
        fn ptr(pos: egui::Pos2, pressed: bool) -> Vec<egui::Event> {
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]
        }
        frame(&ctx, &mut b, &cfg, &ws, vec![]);
        frame(&ctx, &mut b, &cfg, &ws, vec![]);
        let pos = b.history_rects[&1].center();
        frame(&ctx, &mut b, &cfg, &ws, ptr(pos, true));
        frame(&ctx, &mut b, &cfg, &ws, ptr(pos, false));
        assert_eq!(b.selected_id, Some(1));
        assert!(b.pending);
    }
    #[test]
    fn egui_mapping_selector_changes_only_draft() {
        let ctx = egui::Context::default();
        let cfg = Config::default();
        let workspaces = vec![ws("alpha")];
        let mut b = Board {
            link_open: true,
            projects: vec![Project {
                name: "project-a".into(),
                count: Some(1),
                date: None,
            }],
            ..Board::default()
        };
        fn frame(
            ctx: &egui::Context,
            b: &mut Board,
            cfg: &Config,
            ws: &[Workspace],
            events: Vec<egui::Event>,
        ) {
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1200.0, 800.0),
                )),
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(raw, |ui| {
                let mut event = None;
                b.link_window(ui.ctx(), cfg, ws, &mut event)
            });
            out.textures_delta.clear();
        }
        fn ptr(pos: egui::Pos2, pressed: bool) -> Vec<egui::Event> {
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]
        }
        frame(&ctx, &mut b, &cfg, &workspaces, vec![]);
        frame(&ctx, &mut b, &cfg, &workspaces, vec![]);
        let selector = b.selector_rects["alpha"].center();
        frame(&ctx, &mut b, &cfg, &workspaces, ptr(selector, true));
        frame(&ctx, &mut b, &cfg, &workspaces, ptr(selector, false));
        frame(&ctx, &mut b, &cfg, &workspaces, vec![]);
        let candidate = b.candidate_rects["project-a"].center();
        frame(&ctx, &mut b, &cfg, &workspaces, ptr(candidate, true));
        frame(&ctx, &mut b, &cfg, &workspaces, ptr(candidate, false));
        assert_eq!(b.drafts.get("alpha").map(String::as_str), Some("project-a"));
        assert!(cfg.engram.projects.is_empty());
    }
}
