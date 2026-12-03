//! SQL Server assemblies: *New assembly…* (name, owner, permission set and
//! the .dll's path) and an assembly's *Properties…* (owner and permission
//! set; its name and file stay as they are). The statements run in a query
//! console of their own, or open there unrun with *Open as script*.

use crate::theme::{bold, Palette};
use databug_sql::assembly::{self, PermissionSet};
use eframe::egui::{self, Color32, RichText};

pub struct AssemblyDialog {
    pub conn_id: String,
    conn_name: String,
    /// Properties of an existing assembly: its owner and permission set as
    /// loaded. `None` for a new one.
    existing: Option<(String, Option<PermissionSet>)>,
    pub name: String,
    owner: String,
    perm: PermissionSet,
    path: String,
    focused: bool,
}

pub enum AssemblyOutcome {
    Open,
    Cancel,
    /// Run the statements.
    Apply,
    /// Open them in a query console without running them.
    Script,
}

impl AssemblyDialog {
    pub fn new_assembly(conn_id: String, conn_name: String) -> Self {
        AssemblyDialog { conn_id, conn_name, existing: None, name: String::new(), owner: "dbo".into(), perm: PermissionSet::Safe, path: String::new(), focused: false }
    }

    /// `detail`, `owner` and `file` as the explorer has them (the
    /// permission set as "safe access", say).
    pub fn properties(conn_id: String, conn_name: String, name: String, detail: &str, owner: String, file: String) -> Self {
        let perm = PermissionSet::parse(detail);
        AssemblyDialog { conn_id, conn_name, existing: Some((owner.clone(), perm)), name, owner, perm: perm.unwrap_or(PermissionSet::Safe), path: file, focused: false }
    }

    pub fn is_new(&self) -> bool {
        self.existing.is_none()
    }

    /// The statements to run: nothing for properties that didn't change.
    pub fn statements(&self) -> Vec<String> {
        match &self.existing {
            None => vec![assembly::create(&self.name, &self.owner, &self.path, self.perm)],
            Some((owner, perm)) => assembly::alter(&self.name, owner, &self.owner, *perm, self.perm),
        }
    }

    pub fn script(&self) -> String {
        self.statements().join("\n") + "\n"
    }

    pub fn title(&self) -> String {
        if self.is_new() {
            "New assembly".into()
        } else {
            format!("Assembly {}", self.name)
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, p: &Palette) -> AssemblyOutcome {
        let mut outcome = AssemblyOutcome::Open;
        let mut open = true;
        let is_new = self.is_new();
        egui::Window::new(RichText::new(if is_new { "New assembly".to_string() } else { format!("{} properties", self.name) }).font(bold(15.0)))
            .id(egui::Id::new("assembly-dialog"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .fixed_size([500.0, 0.0])
            .anchor(egui::Align2::CENTER_CENTER, [0.0, -40.0])
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(RichText::new("On").color(p.muted));
                    ui.label(RichText::new(&self.conn_name).strong());
                });
                ui.add_space(8.0);
                let field_w = 330.0;
                egui::Grid::new("assembly-grid").num_columns(2).spacing([14.0, 10.0]).striped(false).show(ui, |ui| {
                    // a read-only value (Properties' name and file): plain text, not a field
                    let fixed = |ui: &mut egui::Ui, v: &str| {
                        ui.allocate_ui_with_layout(egui::vec2(field_w, crate::theme::FIELD_H), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.add_space(1.0);
                            ui.add(egui::Label::new(RichText::new(if v.is_empty() { "—" } else { v }).color(p.muted)).truncate());
                        });
                    };
                    ui.label("Assembly name");
                    if is_new {
                        let resp = crate::theme::text_field(ui, p, egui::TextEdit::singleline(&mut self.name).hint_text("MyTools"), field_w, crate::theme::FIELD_H);
                        if !self.focused {
                            resp.request_focus();
                            self.focused = true;
                        }
                    } else {
                        fixed(ui, &self.name);
                    }
                    ui.end_row();

                    ui.label("Assembly owner");
                    crate::theme::text_field(ui, p, egui::TextEdit::singleline(&mut self.owner).hint_text("dbo"), field_w, crate::theme::FIELD_H).on_hover_text("A user or role in this database");
                    ui.end_row();

                    ui.label("Path to assembly");
                    if is_new {
                        crate::theme::text_field(ui, p, egui::TextEdit::singleline(&mut self.path).hint_text(r"C:\clr\MyTools.dll"), field_w, crate::theme::FIELD_H).on_hover_text("Read by the server: a path on the server, or a share it can reach");
                    } else {
                        fixed(ui, &self.path);
                    }
                    ui.end_row();

                    ui.vertical(|ui| {
                        ui.add_space(3.0);
                        ui.label("Permission set").on_hover_text("What the assembly's code may do");
                    });
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        for ps in PermissionSet::ALL {
                            ui.radio_value(&mut self.perm, ps, ps.label());
                            ui.horizontal(|ui| {
                                ui.add_space(26.0);
                                ui.label(RichText::new(ps.help()).size(11.5).color(p.faint));
                            });
                            ui.add_space(6.0);
                        }
                    });
                    ui.end_row();
                });
                if is_new {
                    ui.label(RichText::new("The server reads the file at that path, so it must be on the server or a share it can reach.").size(12.0).color(p.faint));
                } else {
                    ui.label(RichText::new("The name and file can't be changed here. To load a new build of the .dll, use ALTER ASSEMBLY … FROM.").size(12.0).color(p.faint));
                }
                if self.perm != PermissionSet::Safe {
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("⚠").color(p.warning));
                        ui.label("Outside Safe, the server needs the assembly signed with a trusted key, or the database set TRUSTWORTHY ON.");
                    });
                }
                let stmts = self.statements();
                if !stmts.is_empty() {
                    ui.add_space(6.0);
                    egui::CollapsingHeader::new(RichText::new("SQL").color(p.muted)).id_salt("assembly-sql").default_open(false).show(ui, |ui| {
                        let mut text = self.script();
                        ui.add(egui::TextEdit::multiline(&mut text).font(egui::FontId::monospace(12.5)).desired_width(f32::INFINITY).desired_rows(1).interactive(false));
                    });
                }
                let ready = if is_new { !self.name.trim().is_empty() && !self.path.trim().is_empty() } else { !stmts.is_empty() };
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.add_enabled(ready, egui::Button::new("Open as script")).on_hover_text("Put the statements in a query console without running them").clicked() {
                        outcome = AssemblyOutcome::Script;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let label = if is_new { "Create assembly" } else { "Save" };
                        if ui.add_enabled(ready, egui::Button::new(RichText::new(label).color(Color32::WHITE)).fill(p.accent)).clicked() {
                            outcome = AssemblyOutcome::Apply;
                        }
                        if ui.button("Cancel").clicked() {
                            outcome = AssemblyOutcome::Cancel;
                        }
                    });
                });
            });
        if !open || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            outcome = AssemblyOutcome::Cancel;
        }
        outcome
    }
}
