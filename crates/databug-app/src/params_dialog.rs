//! Modal dialog prompting for unbound query parameter values before execution.

use crate::theme::{bold, Palette};
use eframe::egui::{self, Color32, FontId, RichText};
use std::collections::HashMap;
use std::ops::Range;

pub struct ParamsDialog {
    pub tab_id: u64,
    /// `(param_name, value)` in order of first appearance.
    pub entries: Vec<(String, String)>,
    pub stmts: Vec<(String, Range<usize>)>,
    pub explain: Option<bool>,
    pub edit_refresh: Option<usize>,
    focused: bool,
}

pub enum ParamsOutcome {
    Open,
    Cancel,
    Run,
    RunAsIs,
}

impl ParamsDialog {
    pub fn new(
        tab_id: u64,
        params: Vec<String>,
        previous: &HashMap<String, String>,
        stmts: Vec<(String, Range<usize>)>,
        explain: Option<bool>,
        edit_refresh: Option<usize>,
    ) -> Self {
        let entries = params
            .into_iter()
            .map(|name| {
                let val = previous.get(&name).cloned().unwrap_or_default();
                (name, val)
            })
            .collect();
        ParamsDialog {
            tab_id,
            entries,
            stmts,
            explain,
            edit_refresh,
            focused: false,
        }
    }

    pub fn values_map(&self) -> HashMap<String, String> {
        self.entries.iter().cloned().collect()
    }

    pub fn show(&mut self, ctx: &egui::Context, p: &Palette) -> ParamsOutcome {
        let mut outcome = ParamsOutcome::Open;
        let mut open = true;
        let mut enter_in_field = false;
        egui::Window::new(RichText::new("Query parameters").font(bold(15.0)))
            .id(egui::Id::new("query-params"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .fixed_size([440.0, 0.0])
            .anchor(egui::Align2::CENTER_CENTER, [0.0, -60.0])
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .max_height(300.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        egui::Grid::new("query-params-grid")
                            .num_columns(2)
                            .spacing([12.0, 8.0])
                            .show(ui, |ui| {
                                for (idx, (name, value)) in self.entries.iter_mut().enumerate() {
                                    ui.label(
                                        RichText::new(name.as_str())
                                            .font(FontId::monospace(12.5))
                                            .color(p.syn_param),
                                    );
                                    let resp = crate::theme::text_field(
                                        ui,
                                        p,
                                        egui::TextEdit::singleline(value)
                                            .font(FontId::monospace(12.5))
                                            .hint_text("value or NULL"),
                                        290.0,
                                        crate::theme::FIELD_H,
                                    );
                                    if idx == 0 && !self.focused {
                                        resp.request_focus();
                                        self.focused = true;
                                    }
                                    if (resp.has_focus() || resp.lost_focus())
                                        && ui.input(|i| i.key_pressed(egui::Key::Enter))
                                    {
                                        enter_in_field = true;
                                    }
                                    ui.end_row();
                                }
                            });
                    });
                ui.add_space(6.0);
                ui.label(
                    RichText::new("Numbers, true/false and NULL are used as-is; other values are quoted safely.")
                        .size(11.5)
                        .color(p.faint),
                );
                ui.add_space(8.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Run").color(Color32::WHITE))
                                .fill(p.accent),
                        )
                        .clicked()
                        || enter_in_field
                    {
                        outcome = ParamsOutcome::Run;
                    }
                    if ui
                        .button("Run as-is")
                        .on_hover_text("Execute the original SQL without parameter substitution")
                        .clicked()
                    {
                        outcome = ParamsOutcome::RunAsIs;
                    }
                    if ui.button("Cancel").clicked() {
                        outcome = ParamsOutcome::Cancel;
                    }
                });
            });
        if !open || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            outcome = ParamsOutcome::Cancel;
        }
        outcome
    }
}
