//! The confirmation for the explorer's *Drop…*: what will be dropped, from
//! where, the exact SQL, and (for a whole folder, a schema, or anything on a
//! production connection) the name typed back before Drop is enabled.

use crate::theme::{bold, Palette};
use databug_core::{DbObject, Dialect};
use databug_sql::ddl::{self, Stmt};
use databug_sql::drop as dr;
use eframe::egui::{self, Color32, RichText};

pub enum DropTarget {
    /// Objects of one schema, in drop order.
    Objects(Vec<DbObject>),
    Schema,
}

pub struct DropDialog {
    pub conn_id: String,
    conn_name: String,
    production: bool,
    pub dialect: Dialect,
    pub schema: String,
    pub target: DropTarget,
    /// Tables staying behind whose foreign keys point at what's dropped.
    references: Vec<String>,
    cascade: bool,
    typed: String,
    focused: bool,
}

pub enum DropOutcome {
    Open,
    Cancel,
    /// Run the statements.
    Drop,
    /// Open them in a query console instead, to edit or run by hand.
    Script,
}

impl DropDialog {
    pub fn new(conn_id: String, conn_name: String, production: bool, dialect: Dialect, schema: String, target: DropTarget, references: Vec<String>) -> Self {
        DropDialog { conn_id, conn_name, production, dialect, schema, target, references, cascade: false, typed: String::new(), focused: false }
    }

    /// "table orders", "4 tables", "schema sales".
    pub fn what(&self) -> String {
        match &self.target {
            DropTarget::Schema => format!("{} {}", dr::schema_word(self.dialect), self.schema),
            DropTarget::Objects(v) if v.len() == 1 => format!("{} {}", v[0].kind.label(), v[0].name),
            DropTarget::Objects(v) => {
                let kinds: Vec<_> = v.iter().map(|o| o.kind).collect();
                if kinds.iter().all(|k| *k == kinds[0]) {
                    format!("{} {}", v.len(), kinds[0].group_label())
                } else {
                    format!("{} objects", v.len())
                }
            }
        }
    }

    /// "Delete" for assemblies (as SQL Server's own tools call it), "Drop"
    /// for everything else.
    pub fn verb(&self) -> &'static str {
        match &self.target {
            DropTarget::Objects(v) if !v.is_empty() && v.iter().all(|o| o.kind == databug_core::ObjectKind::Assembly) => "Delete",
            _ => "Drop",
        }
    }

    /// "Deleted" / "Dropped".
    pub fn verb_past(&self) -> &'static str {
        if self.verb() == "Delete" {
            "Deleted"
        } else {
            "Dropped"
        }
    }

    pub fn statements(&self) -> Vec<Stmt> {
        match &self.target {
            DropTarget::Schema => dr::drop_schema(self.dialect, &self.schema, self.cascade).into_iter().collect(),
            DropTarget::Objects(v) => dr::drop_statements(self.dialect, &self.schema, v, self.cascade),
        }
    }

    pub fn script(&self) -> String {
        ddl::script(self.dialect, &self.statements()).trim_end().to_string() + "\n"
    }

    /// The name to type before Drop is enabled: the schema's for a schema or
    /// several objects, the object's on a production connection.
    fn confirm_word(&self) -> Option<&str> {
        match &self.target {
            DropTarget::Schema => Some(&self.schema),
            DropTarget::Objects(v) if v.len() > 1 => Some(&self.schema),
            DropTarget::Objects(v) if self.production => v.first().map(|o| o.name.as_str()),
            DropTarget::Objects(_) => None,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, p: &Palette) -> DropOutcome {
        let mut outcome = DropOutcome::Open;
        let mut open = true;
        let what = self.what();
        let verb = self.verb();
        egui::Window::new(RichText::new(format!("{verb} {what}?")).font(bold(15.0)))
            .id(egui::Id::new("drop-confirm"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .fixed_size([520.0, 0.0])
            .anchor(egui::Align2::CENTER_CENTER, [0.0, -40.0])
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(RichText::new("On").color(p.muted));
                    ui.label(RichText::new(&self.conn_name).strong());
                    ui.label(RichText::new(format!("· {}", self.schema)).color(p.muted));
                    if self.production {
                        ui.label(RichText::new(" PRODUCTION ").small().strong().color(Color32::WHITE).background_color(p.danger));
                    }
                });
                ui.add_space(6.0);
                if let DropTarget::Objects(v) = &self.target {
                    if v.len() > 1 {
                        egui::Frame::new().fill(p.raised).stroke(egui::Stroke::new(1.0_f32, p.border)).corner_radius(6).inner_margin(8).show(ui, |ui| {
                            egui::ScrollArea::vertical().max_height(140.0).auto_shrink([false, true]).show(ui, |ui| {
                                for o in v {
                                    ui.label(RichText::new(&o.name).font(egui::FontId::monospace(12.5)));
                                }
                            });
                        });
                        ui.add_space(6.0);
                    }
                }
                let warning = match &self.target {
                    DropTarget::Schema => format!("This permanently deletes the {} and everything in it, data included. It can't be undone.", dr::schema_word(self.dialect)),
                    DropTarget::Objects(v) if v.iter().any(|o| o.kind == databug_core::ObjectKind::Table) => format!("This permanently deletes the data in {} as well. It can't be undone.", if v.len() == 1 { "it" } else { "them" }),
                    DropTarget::Objects(_) => "This can't be undone.".to_string(),
                };
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("⚠").color(p.danger));
                    ui.label(warning);
                });
                if !self.references.is_empty() {
                    ui.add_space(4.0);
                    let shown: Vec<&str> = self.references.iter().take(4).map(String::as_str).collect();
                    let more = self.references.len().saturating_sub(shown.len());
                    let list = shown.join(", ") + &if more > 0 { format!(" and {more} more") } else { String::new() };
                    let why = match self.dialect {
                        _ if dr::has_cascade(self.dialect) => "Without CASCADE the drop fails.",
                        Dialect::Sqlite => "They'll point at a table that no longer exists.",
                        _ => "The drop fails until those keys are removed.",
                    };
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("⚠").color(p.warning));
                        ui.label(format!("Foreign keys in other tables point here ({list}). {why}"));
                    });
                }
                if dr::has_cascade(self.dialect) {
                    ui.add_space(4.0);
                    ui.checkbox(&mut self.cascade, "CASCADE: also drop what depends on it (views, foreign keys)");
                }
                ui.add_space(6.0);
                egui::CollapsingHeader::new(RichText::new("SQL").color(p.muted)).id_salt("drop-sql").default_open(true).show(ui, |ui| {
                    let mut text = self.script();
                    egui::ScrollArea::vertical().max_height(120.0).show(ui, |ui| {
                        ui.add(egui::TextEdit::multiline(&mut text).font(egui::FontId::monospace(12.5)).desired_width(f32::INFINITY).desired_rows(1).interactive(false));
                    });
                });
                let word = self.confirm_word().map(str::to_string);
                if let Some(w) = &word {
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        ui.label("Type");
                        ui.label(RichText::new(w).font(egui::FontId::monospace(13.0)).strong());
                        ui.label("to confirm:");
                    });
                    let resp = crate::theme::text_field(ui, p, egui::TextEdit::singleline(&mut self.typed).hint_text(w.as_str()), f32::INFINITY, crate::theme::FIELD_H);
                    if !self.focused {
                        resp.request_focus();
                        self.focused = true;
                    }
                }
                let ready = word.as_deref().is_none_or(|w| self.typed.trim() == w);
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Open as script").on_hover_text("Put the statements in a query console without running them").clicked() {
                        outcome = DropOutcome::Script;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let label = RichText::new(format!("{verb} {what}")).color(Color32::WHITE);
                        // Enter never drops: only a click on the button does
                        if ui.add_enabled(ready, egui::Button::new(label).fill(p.danger)).clicked() {
                            outcome = DropOutcome::Drop;
                        }
                        if ui.button("Cancel").clicked() {
                            outcome = DropOutcome::Cancel;
                        }
                    });
                });
            });
        if !open || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            outcome = DropOutcome::Cancel;
        }
        outcome
    }
}
