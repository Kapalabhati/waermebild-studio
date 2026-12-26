//! Keyboard shortcuts and the help window.

use super::*;
use egui::{Key, Modifiers};

const KEYS: &[(&str, &str)] = &[
    (txt("Leertaste"), txt("Standbild an/aus; bei Aufnahmen: abspielen/anhalten")),
    ("F", txt("Foto")),
    ("V", txt("Video starten/stoppen")),
    ("I", txt("Intervall-Fotos starten/stoppen")),
    ("R", txt("Rohdaten-Aufzeichnung starten/stoppen")),
    ("P", txt("Messwert-Protokoll starten/stoppen")),
    ("M", txt("Marke mit Text im Verlauf setzen")),
    ("1 · 2 · 3 · 4", txt("Auswählen · Punkt · Bereich · Linie")),
    (txt("Pfeiltasten"), txt("angeklicktes Messwerkzeug um 1 Pixel verschieben, mit Umschalt um 10")),
    (txt("Strg+C · Strg+V"), txt("angeklicktes Messwerkzeug kopieren · einfügen")),
    (txt("Entf"), txt("angeklicktes Messwerkzeug löschen")),
    (txt("Esc"), txt("zurück zum Auswählen")),
    (txt("Strg+Z · Strg+Y"), txt("rückgängig · wiederherstellen")),
    (txt("Strg+O"), txt("Aufnahme öffnen")),
    (txt("Mausrad · + · −"), txt("Bild vergrößern und verkleinern")),
    ("0", txt("ganzes Bild zeigen")),
    ("F11", txt("Vollbild an/aus, auch mit Esc beenden")),
    ("F1", txt("diese Hilfe")),
];

const TOPICS: &[(&str, &str)] = &[
    (txt("Messen"), txt("Links ein Werkzeug wählen und ins Bild klicken oder ziehen. Rechts stehen die Werte. Ein angeklicktes Werkzeug lässt sich verschieben und an den weißen Griffen in der Größe ändern, ein Rechtsklick löscht es.")),
    (txt("Bild vergrößern"), txt("Das Mausrad vergrößert das Bild an der Mausposition. Zum Verschieben neben den Werkzeugen oder mit der mittleren Maustaste ziehen. Alle Werkzeuge treffen auch dann genau; Fotos und Videos zeigen immer das ganze Bild.")),
    (txt("Differenz ΔT"), txt("Unter „Messwerte“ zwei Werkzeuge wählen: Das Programm zeigt den Unterschied ihrer Hauptwerte, auch im Verlauf (Skala rechts) und mit Alarmgrenzen.")),
    (txt("Emissionsgrad"), txt("Blanke Metalle strahlen wenig und erscheinen sonst viel zu kalt. Den Wert stellen Sie unter „Emission“ für das ganze Bild ein; für ein anderes Material im selben Bild unter „eigener Emissionsgrad“ am Werkzeug.")),
    (txt("Alarme"), txt("Am Werkzeug eine Grenze einschalten; bei Bereichen und Linien daneben wählen, ob Max, Mittel oder Min zählt. Unter „Alarme“ Ton, Foto und Protokoll wählen. Alarme laufen auch hinter einem Standbild weiter.")),
    (txt("Verlauf"), txt("Mausrad vergrößert die Zeitachse an der Mausposition, Ziehen verschiebt sie, Doppelklick zeigt wieder alles. Bei geöffneten Aufnahmen springt ein Klick zu diesem Bild.")),
    (txt("Bericht, Vergleich, Vorlagen"), txt("Unter „Auswertung“ gibt es den druckbaren Messbericht und den Vergleich mit einer anderen Aufnahme. Unter „Messwerte“ speichern Sie Messwerkzeuge und Emissionswerte als Vorlage.")),
    (txt("Aufnehmen"), txt("Rohdaten (.tcraw) sind die beste Wahl: Sie lassen sich später mit anderen Werkzeugen und Emissionswerten auswerten. Videos und Fotos sind nur Bilder.")),
];

impl ThermoApp {
    /// Keys work only while nothing is being typed.
    pub(super) fn shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        // a key held down counts once
        let hit = |m: Modifiers, k: Key| {
            ctx.input_mut(|i| {
                let fresh = i.events.iter().any(|e| matches!(e, egui::Event::Key { key, repeat: false, pressed: true, .. } if *key == k));
                i.consume_key(m, k) && fresh
            })
        };
        let (none, ctrl) = (Modifiers::NONE, Modifiers::COMMAND);
        // copying and pasting arrive as events of their own, not as keys
        let (copy, paste) = ctx.input(|i| {
            let text = i.events.iter().find_map(|e| if let egui::Event::Paste(t) = e { Some(t.clone()) } else { None });
            (i.events.contains(&egui::Event::Copy), text)
        });
        if copy {
            if let Some(t) = self.copied_tool() {
                ctx.copy_text(t);
            }
        }
        if let Some(t) = paste {
            self.paste_tool(&t);
        }
        self.arrow_keys(ctx);
        // with Ctrl first: consume_key ignores additional keys such as Shift
        if hit(ctrl | Modifiers::SHIFT, Key::Z) || hit(ctrl, Key::Y) {
            self.undo_step(false);
        }
        if hit(ctrl, Key::Z) {
            self.undo_step(true);
        }
        if hit(ctrl, Key::O) {
            self.open_playback();
        }
        if ctx.input(|i| i.modifiers.any()) {
            return;
        }
        if hit(none, Key::F1) {
            self.show_help = !self.show_help;
        }
        if hit(none, Key::F11) {
            self.set_full(!self.full);
        }
        if hit(none, Key::F) {
            self.take_photo();
        }
        if hit(none, Key::V) {
            self.toggle_video();
        }
        if hit(none, Key::I) {
            self.toggle_interval();
        }
        if hit(none, Key::R) {
            self.toggle_raw();
        }
        if hit(none, Key::P) {
            self.toggle_logger();
        }
        if hit(none, Key::Plus) || hit(none, Key::Equals) {
            self.view.step(1.25);
        }
        if hit(none, Key::Minus) {
            self.view.step(0.8);
        }
        if hit(none, Key::Num0) {
            self.view.reset();
        }
        if hit(none, Key::M) {
            self.add_mark();
        }
        if hit(none, Key::Space) {
            if let Source::Playback(pb) = &mut self.source {
                pb.playing = !pb.playing && pb.store.frames() > 1;
            } else {
                self.set_frozen(!self.frozen);
            }
        }
        if hit(none, Key::Delete) {
            if let Some(id) = self.selected_tool {
                self.remove_tool(id);
            }
        }
        for (k, m) in [(Key::Num1, ToolMode::Select), (Key::Num2, ToolMode::Spot), (Key::Num3, ToolMode::Area), (Key::Num4, ToolMode::Line)] {
            if hit(none, k) {
                self.mode = m;
            }
        }
        // while a polygon is being drawn, Esc cancels that (see image_view)
        if self.poly_draft.is_empty() && hit(none, Key::Escape) {
            if self.show_help {
                self.show_help = false;
            } else if self.full {
                self.set_full(false);
            } else {
                self.mode = ToolMode::Select;
                self.selected_tool = None;
            }
        }
    }

    pub(super) fn help_window(&mut self, ctx: &egui::Context) {
        let mut open = self.show_help;
        egui::Window::new(tr("Hilfe")).open(&mut open).default_width(540.0).default_pos([330.0, 80.0]).collapsible(false).show(ctx, |ui| {
            egui::ScrollArea::vertical().max_height(520.0).min_scrolled_height(420.0).show(ui, |ui| {
                ui.label(RichText::new(tr("Tastenkürzel")).strong().size(15.0));
                egui::Grid::new("keys").num_columns(2).spacing([18.0, 4.0]).striped(true).show(ui, |ui| {
                    for (k, what) in KEYS {
                        ui.label(RichText::new(tr(k)).monospace().color(colors().accent));
                        ui.label(tr(what));
                        ui.end_row();
                    }
                });
                for (title, text) in TOPICS {
                    ui.add_space(8.0);
                    ui.label(RichText::new(tr(title)).strong().size(15.0));
                    ui.label(tr(text));
                }
                ui.add_space(8.0);
                ui.label(RichText::new(tr("Ausführlich steht alles im Handbuch (docs/HANDBUCH.md).")).color(colors().muted));
            });
        });
        self.show_help = open;
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::test_app;
    use super::*;

    fn press(app: &mut ThermoApp, key: Key, modifiers: Modifiers) {
        let ctx = app.egui_ctx.clone();
        let input = egui::RawInput {
            events: vec![egui::Event::ModifiersChanged(modifiers), egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }, egui::Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers }],
            ..Default::default()
        };
        let _ = ctx.run_ui(input, |_| app.shortcuts(&ctx));
    }

    #[test]
    fn keys_do_what_the_help_says() {
        let (mut app, _cmds, dir) = test_app("tasten");
        let none = Modifiers::NONE;
        let ctrl = Modifiers { ctrl: true, command: true, ..none };
        app.tools.clear();
        app.undo.reset(app.snapshot());
        press(&mut app, Key::Num4, none);
        assert!(app.mode == ToolMode::Line);
        let id = app.add_tool(Shape::Spot { x: 1.0, y: 1.0 });
        app.selected_tool = Some(id);
        press(&mut app, Key::Delete, none);
        assert!(app.tools.is_empty());
        press(&mut app, Key::Z, none);
        assert!(app.tools.is_empty(), "Z allein tut nichts");
        app.add_tool(Shape::Spot { x: 1.0, y: 1.0 });
        press(&mut app, Key::Z, ctrl);
        assert!(app.tools.is_empty());
        press(&mut app, Key::Y, ctrl);
        assert_eq!(app.tools.len(), 1);
        press(&mut app, Key::Escape, none);
        assert!(app.mode == ToolMode::Select);
        press(&mut app, Key::Space, none);
        assert!(app.frozen);
        press(&mut app, Key::V, ctrl); // paste, not video
        assert!(app.video.is_none());
        press(&mut app, Key::F1, none);
        assert!(app.show_help);
        let _ = std::fs::remove_dir_all(dir);
    }

    fn events(app: &mut ThermoApp, events: Vec<egui::Event>) -> Vec<egui::OutputCommand> {
        let ctx = app.egui_ctx.clone();
        let out = ctx.run_ui(egui::RawInput { events, ..Default::default() }, |_| {
            app.shortcuts(&ctx);
            app.undo_tick(&ctx);
        });
        out.platform_output.commands
    }

    fn key(key: Key, pressed: bool, repeat: bool, modifiers: Modifiers) -> egui::Event {
        egui::Event::Key { key, physical_key: None, pressed, repeat, modifiers }
    }

    #[test]
    fn arrows_move_and_ctrl_c_v_copies() {
        let (mut app, _cmds, dir) = test_app("tasten_werkzeug");
        app.tools.clear();
        let id = app.add_tool(Shape::Spot { x: 100.0, y: 50.0 });
        app.undo.reset(app.snapshot());
        let (none, shift) = (Modifiers::NONE, Modifiers::SHIFT);
        events(&mut app, vec![key(Key::ArrowLeft, true, false, none), key(Key::ArrowLeft, false, false, none)]);
        assert_eq!(app.tools[0].shape, Shape::Spot { x: 100.0, y: 50.0 }, "nichts angeklickt");
        app.selected_tool = Some(id);
        // held down: goes on, and is one single step to undo
        events(&mut app, vec![key(Key::ArrowRight, true, false, none)]);
        for _ in 0..4 {
            events(&mut app, vec![key(Key::ArrowRight, true, true, none)]);
        }
        events(&mut app, vec![key(Key::ArrowRight, false, false, none)]);
        assert_eq!(app.tools[0].shape, Shape::Spot { x: 105.0, y: 50.0 });
        events(&mut app, vec![egui::Event::ModifiersChanged(shift), key(Key::ArrowUp, true, false, shift), key(Key::ArrowUp, false, false, shift), egui::Event::ModifiersChanged(none)]);
        assert_eq!(app.tools[0].shape, Shape::Spot { x: 105.0, y: 40.0 });
        app.undo_step(true);
        assert_eq!(app.tools[0].shape, Shape::Spot { x: 105.0, y: 50.0 });
        app.undo_step(true);
        assert_eq!(app.tools[0].shape, Shape::Spot { x: 100.0, y: 50.0 });

        let out = events(&mut app, vec![egui::Event::Copy]);
        let Some(egui::OutputCommand::CopyText(text)) = out.first() else { panic!("{out:?}") };
        events(&mut app, vec![egui::Event::Paste(text.clone())]);
        assert_eq!((app.tools.len(), app.selected_tool), (2, Some(app.tools[1].id)));
        events(&mut app, vec![egui::Event::Paste("etwas anderes".into())]);
        assert_eq!(app.tools.len(), 2);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn no_shortcuts_while_typing() {
        let (mut app, _cmds, dir) = test_app("tasten_text");
        let ctx = app.egui_ctx.clone();
        app.selected_tool = Some(app.tools[0].id);
        let tools = tool_to_text(&app.tools[0], &app.tools);
        let copy = app.copied_tool().unwrap();
        let mut text = String::new();
        for _ in 0..2 {
            let _ = ctx.run_ui(Default::default(), |ui| {
                ui.text_edit_singleline(&mut text).request_focus();
            });
        }
        press(&mut app, Key::Space, Modifiers::NONE);
        assert!(!app.frozen);
        // the field keeps its focus only while it is drawn
        let n = app.tools.len();
        for e in [key(Key::ArrowLeft, true, false, Modifiers::NONE), egui::Event::Copy, egui::Event::Paste(copy)] {
            let out = ctx.run_ui(egui::RawInput { events: vec![e], ..Default::default() }, |ui| {
                ui.text_edit_singleline(&mut text).request_focus();
                app.shortcuts(&ctx);
            });
            assert!(out.platform_output.commands.is_empty());
        }
        assert_eq!((app.tools.len(), tool_to_text(&app.tools[0], &app.tools)), (n, tools));
        let _ = std::fs::remove_dir_all(dir);
    }
}
