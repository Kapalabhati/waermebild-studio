//! Full screen: only the picture and the measured values, readable from a distance.

use super::*;

impl ThermoApp {
    pub(super) fn set_full(&mut self, on: bool) {
        self.full = on;
        self.egui_ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(on));
    }

    /// Name, value and colour of everything shown beside the picture.
    fn big_values(&self) -> Vec<(String, String, Color32)> {
        let u = self.unit;
        let mut v = Vec::new();
        for (on, name, t, col) in [
            (self.show_max, tr("▲ Maximum"), self.stats.max, colors().hot),
            (self.show_min, tr("▼ Minimum"), self.stats.min, colors().cold),
            (self.show_center, tr("⊕ Bildmitte"), self.stats.center, colors().strong),
        ] {
            if on {
                v.push((name.to_string(), fmt_t(t, u), col));
            }
        }
        for t in &self.tools {
            let value = t.fmt(tool_value(t), u);
            v.push((t.name.clone(), value, if t.in_alarm { colors().error } else { colors().strong }));
        }
        v
    }

    /// The whole window in full screen.
    pub(super) fn full_ui(&mut self, ui: &mut egui::Ui) {
        egui::Panel::right("full")
            .exact_size((ui.available_width() * 0.22).clamp(210.0, 420.0))
            .frame(egui::Frame::new().fill(colors().panel).inner_margin(egui::Margin::symmetric(12, 10)))
            .show(ui, |ui| {
                if ui.add_sized([ui.available_width(), 32.0], egui::Button::new(tr("🖥 Vollbild beenden (Esc)"))).clicked() {
                    self.set_full(false);
                }
                ui.add_space(6.0);
                let values = self.big_values();
                if values.is_empty() {
                    return;
                }
                // as large as they fit, all below each other
                let row = (ui.available_height() / values.len() as f32).clamp(28.0, 110.0);
                let w = ui.available_width();
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for (name, value, col) in values {
                        let (r, _) = ui.allocate_exact_size(Vec2::new(w, row), Sense::hover());
                        let p = ui.painter();
                        let fit = |text: &str, size: f32, col: Color32, width: f32| {
                            let g = p.layout_no_wrap(text.to_string(), FontId::proportional(size), col);
                            if g.size().x <= width {
                                return g;
                            }
                            p.layout_no_wrap(text.to_string(), FontId::proportional(size * width / g.size().x), col)
                        };
                        // name above the value, or beside it when there are many
                        if row >= 56.0 {
                            let small = fit(&name, row * 0.2, colors().muted, w);
                            let big = fit(&value, row * 0.5, col, w);
                            let y = r.top() + row * 0.06;
                            p.galley(Pos2::new(r.left(), y), small.clone(), colors().muted);
                            p.galley(Pos2::new(r.left(), y + small.size().y), big, col);
                        } else {
                            let big = fit(&value, row * 0.62, col, w * 0.62);
                            let small = fit(&name, row * 0.42, colors().muted, w - big.size().x - 8.0);
                            p.galley(Pos2::new(r.left(), r.center().y - small.size().y / 2.0), small, colors().muted);
                            p.galley(Pos2::new(r.right() - big.size().x, r.center().y - big.size().y / 2.0), big, col);
                        }
                    }
                });
            });
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(colors().bg).inner_margin(10))
            .show(ui, |ui| self.image_view(ui));
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::measuring_app;
    use super::*;

    #[test]
    fn full_screen_shows_the_values_of_the_window() {
        let (mut app, dir) = measuring_app("vollbild");
        let v = app.big_values();
        assert_eq!(v.len(), 3 + app.tools.len());
        assert_eq!(v[0].1, fmt_t(app.stats.max, app.unit));
        assert_eq!(v[3], ("Lager".to_string(), fmt_t(tool_value(&app.tools[0]), app.unit), colors().strong));
        assert!(v[6].1.contains('K'), "eine Differenz ist kein °C-Wert: {}", v[6].1);
        app.show_min = false;
        app.tools[0].in_alarm = true;
        let v = app.big_values();
        assert!(v.len() == 2 + app.tools.len() && v[2].2 == colors().error);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn full_screen_is_left_by_button_and_key() {
        let (mut app, dir) = measuring_app("vollbild_ende");
        let ctx = app.egui_ctx.clone();
        let key = |key| egui::RawInput { events: vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }], ..Default::default() };
        let press = |app: &mut ThermoApp, k| {
            let out = ctx.run_ui(key(k), |_| app.shortcuts(&ctx));
            out.viewport_output[&egui::ViewportId::ROOT].commands.clone()
        };
        let cmd = press(&mut app, egui::Key::F11);
        assert!(app.full && cmd.contains(&egui::ViewportCommand::Fullscreen(true)));
        app.selected_tool = Some(app.tools[0].id);
        let cmd = press(&mut app, egui::Key::Escape);
        assert!(!app.full && cmd.contains(&egui::ViewportCommand::Fullscreen(false)));
        assert!(app.selected_tool.is_some(), "Esc beendet nur das Vollbild");
        press(&mut app, egui::Key::F11);
        press(&mut app, egui::Key::F11);
        assert!(!app.full);
        let _ = std::fs::remove_dir_all(dir);
    }
}
