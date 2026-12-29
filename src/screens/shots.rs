/*
 * This file is part of Khipu.
 *
 * Copyright (C) 2026 Alex Palacios
 *
 * Khipu is free software: you can redistribute it and/or modify
 * it under the terms of the GNU General Public License as published by
 * the Free Software Foundation, either version 3 of the License, or
 * (at your option) any later version.
 *
 * Khipu is distributed in the hope that it will be useful,
 * but WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 * GNU General Public License for more details.
 *
 * You should have received a copy of the GNU General Public License
 * along with Khipu.  If not, see <https://www.gnu.org/licenses/>.
 */

//! The screens over a model of their own, in the studio of the kit (`khipu_kit::studio`), which says
//! what can be done to them: no window opens on the desktop. With the variable `SHOTS` set to a
//! folder, each picture that is saved stays there to be looked at.

use std::time::Duration;

use gpui::{Context, Render, TestAppContext, Window};
use khipu_kit::{Palette, Theme};
use khipu_kit::studio::{self, FRAME, SCALES, Stage, TEXT_SIZES, put_on, save, themes};

use super::{Khipu, keys, main_window::MainWindow};
use crate::app::{AppState, PendingTransfer, TransferDirection, TransferGroup, View, sample};
use crate::display::{DEFAULT_SIZE, MIN_SIZE};
use crate::i18n::Lang;
use crate::transfer::{Export, ImportIssue};
use crate::yaml::model::MatchFile;

pub const WINDOW: (f32, f32) = (900.0, 600.0);

/// A screen in a window of its own, in the light theme. What it is over is changed with
/// `cx.update(|cx| khipu.change(cx, ..))`.
pub fn open<V: Render>(
    state: AppState,
    size: (f32, f32),
    scale: f32,
    build: impl FnOnce(&Khipu, &mut Window, &mut Context<V>) -> V + 'static,
) -> (TestAppContext, Khipu, Stage<V>) {
    let mut cx = studio::app();
    let khipu = cx.update(|cx| {
        keys::bind(cx);
        keys::speak(state.settings.lang, cx);
        Khipu::new(state, cx)
    });
    let own = khipu.clone();
    let stage = Stage::open(&mut cx, size, scale, move |window, cx| build(&own, window, cx));
    (cx, khipu, stage)
}

/// Invented expansions of every kind: with a name, a date, questions, starred, off and filed.
pub fn library(name: &str) -> AppState {
    let mut state = sample(name, &[]);
    let texts = r#"matches:
- {trigger: ";firma", label: Firma de correo, replace: "Saludos, Equipo de Atención · Norte"}
- {trigger: ";hoy", replace: "{{d}}", vars: [{name: d, type: date, params: {format: "%Y-%m-%d"}}]}
- trigger: ";pedido"
  replace: "{{khipu}}"
  vars:
    - name: khipu
      type: khipu.questions
      params:
        template: "Hola, [[nombre]]: tu pedido sale el [[día]]."
        fields: {nombre: {type: text}, día: {type: text}}
- {trigger: ";gracias", replace: "Muchas gracias por responder tan rápido 😊"}
- {trigger: ";seguimiento", label: Segundo aviso, replace: "Te escribo de nuevo por el mensaje de la semana pasada. ¿Necesitas algo más de mi parte para seguir adelante con la propuesta que te envié?"}
- {trigger: ";fuera", replace: "Estoy fuera de la oficina hasta el lunes y respondo en cuanto vuelva."}
- {trigger: ";dir", replace: "Calle del Puerto 42, oficina 7"}
- {trigger: ";sala", label: Sala de reuniones, replace: "Este es el enlace de la llamada: https://example.com/sala"}
- {trigger: ";horario", replace: "De lunes a viernes, de 9 a 18 h"}
- {trigger: ";una-abreviatura-larguisima-de-las-que-no-caben-enteras", label: Condiciones generales del servicio de mantenimiento, replace: "Aplican las condiciones del contrato vigente."}
- {trigger: ";banco", label: Datos de pago, replace: "Los datos están en la factura."}
- {trigger: ";vieja", label: Tarifa anterior, replace: "La tarifa del año pasado."}
"#;
    state.match_file = MatchFile::from_str(texts).unwrap_or_default();
    state.settings.grid_view = false;
    state.match_file.off.insert(";vieja".into());
    state.settings.favorites.extend([";firma".to_owned(), ";hoy".to_owned()]);
    for (trigger, folder) in [(";pedido", "Clientes"), (";gracias", "Clientes"), (";seguimiento", "Clientes"), (";sala", "Reuniones")] {
        state.settings.folder_by_trigger.insert(trigger.into(), folder.into());
    }
    state
}

/// A message on any screen but the list comes down at the top and pushes the page; on the list it
/// is the island's, and nothing is said twice.
#[test]
fn a_message_is_said_at_the_top_only_away_from_the_list() {
    for scale in SCALES {
        let (mut cx, khipu, stage) = open(sample("bar", &[";a"]), WINDOW, scale, MainWindow::new);
        // Once the list has come in.
        stage.settle(&mut cx);
        let quiet = stage.shoot(&mut cx);
        cx.update(|cx| khipu.change(cx, |model| model.set_info_banner("Se copió la carpeta.")));
        stage.settle(&mut cx);
        let said = stage.shoot(&mut cx);
        // All but its foot, where the island is.
        let page = |shot: &image::RgbaImage| image::imageops::crop_imm(shot, 0, 0, shot.width(), shot.height() * 3 / 4).to_image();
        assert!(said != quiet, "the island says it");
        assert!(page(&said) == page(&quiet), "and nothing else does");
        cx.update(|cx| khipu.change(cx, |model| model.view = View::Tips));
        assert!(stage.settle(&mut cx) > FRAME, "it comes down");
        let said = stage.shoot(&mut cx);
        save(&said, &format!("window-message-{scale}"));
        assert!(said != quiet);
    }
}

#[test]
fn the_window_draws_in_every_theme_and_language() {
    let (mut cx, khipu, stage) = open(sample("themes", &[";a"]), WINDOW, 1.0, MainWindow::new);
    for (name, palette) in themes() {
        cx.update(|cx| put_on(palette, cx));
        stage.draw(&mut cx);
        let shot = stage.shoot(&mut cx);
        save(&shot, &format!("window-{name}"));
        // The icon and the name are there, on a bar of one colour.
        let bar = shot.get_pixel(450, 4);
        assert!((0..200).any(|x| shot.get_pixel(x, 16) != bar), "{name}");
    }
    let mut said = Vec::new();
    for lang in [Lang::Es, Lang::En, Lang::Fil, Lang::Hi] {
        cx.update(|cx| {
            khipu.change(cx, |model| {
                model.settings.lang = lang;
                model.view = View::Tips;
                model.set_info_banner(lang.strings().expansion_saved);
            })
        });
        stage.settle(&mut cx);
        let shot = stage.shoot(&mut cx);
        save(&shot, &format!("window-{lang:?}"));
        assert!(!said.contains(&shot), "{lang:?} looks like another language");
        said.push(shot);
    }
}

/// Wherever the keyboard is: on nothing, on the message at the top, on the page. Under a dialog, and
/// with one open, a page hears nothing.
#[test]
fn a_shortcut_is_the_pages_from_anywhere_in_the_window() {
    let (mut cx, khipu, stage) = open(sample("shortcuts", &[";a"]), WINDOW, 1.0, MainWindow::new);
    let in_front = |cx: &TestAppContext| khipu.model.read_with(cx, |model, _| std::mem::discriminant(&model.view));
    let list = std::mem::discriminant(&View::List);

    stage.keys(&mut cx, "ctrl-n");
    assert_ne!(in_front(&cx), list, "with the keyboard on nothing");

    // From the cross of the message, over a page that never had the keyboard.
    cx.update(|cx| {
        khipu.change(cx, |model| {
            model.view = View::Tips;
            model.set_error_banner("No se pudo leer el archivo.");
        })
    });
    stage.settle(&mut cx);
    let close = khipu.model.read_with(&cx, |model, _| model.t().banner_close_tip);
    stage.tab_to(&mut cx, close);
    stage.keys(&mut cx, "escape");
    assert_eq!(in_front(&cx), list);

    // A click on the page puts the keyboard in it.
    stage.click(&mut cx, 450.0, 400.0);
    cx.update(|cx| khipu.change(cx, |model| model.open_settings()));
    stage.play(&mut cx, Duration::from_millis(400));
    stage.with(&mut cx, |window, cx| window.blur(cx));
    stage.keys(&mut cx, "ctrl-n");
    assert_eq!(in_front(&cx), list, "Ajustes is over it");
    cx.update(|cx| khipu.change(cx, |model| model.close_settings()));
    stage.settle(&mut cx);
    stage.click(&mut cx, 450.0, 400.0);
    stage.keys(&mut cx, "ctrl-n");
    assert_ne!(in_front(&cx), list, "with the keyboard on the page");
}

/// Even with the keyboard on it: whatever covers it is what is being used.
#[test]
fn no_page_hears_a_shortcut_while_something_covers_it() {
    let (mut cx, khipu, stage) = open(sample("covered", &[";a", ";b"]), WINDOW, 1.0, MainWindow::new);
    let pages: [fn(&mut AppState); 4] = [
        |model| model.show_folder(None),
        |model| model.start_creating(None),
        |model| model.view = View::Tips,
        |model| {
            model.settings.folder_by_trigger.insert(";b".into(), "Clientes".into());
            model.view = View::FolderOptions("Clientes".into());
        },
    ];
    for page in pages {
        cx.update(|cx| khipu.change(cx, page));
        stage.settle(&mut cx);
        let before = khipu.model.read_with(&cx, |model, _| (std::mem::discriminant(&model.view), model.match_file.entries.len()));
        cx.update(|cx| khipu.change(cx, |model| model.open_settings()));
        stage.settle(&mut cx);
        stage.change(&mut cx, |main, window, cx| main.enter_page(window, cx));
        stage.keys(&mut cx, "ctrl-n ctrl-a delete ctrl-s escape");
        let after = khipu.model.read_with(&cx, |model, _| (std::mem::discriminant(&model.view), model.match_file.entries.len()));
        assert_eq!(before, after);
        cx.update(|cx| khipu.change(cx, |model| model.close_settings()));
        stage.settle(&mut cx);
    }
}

/// One theme turns into the other, and nothing stays behind in the colours it had: it ends as if the
/// new one had been on from the start.
#[test]
fn every_page_turns_with_the_theme() {
    type Change = fn(&mut AppState);
    let pages: [(&str, Change); 4] = [
        ("list", |_| ()),
        ("grid", |model| model.settings.grid_view = true),
        ("editor", |model| model.start_editing(";pedido")),
        ("settings", |model| {
            model.view = View::List;
            model.open_settings();
        }),
    ];
    let [(_, light), (_, dark), ..] = themes();
    let (mut cx, khipu, stage) = open(library("turn"), WINDOW, 1.0, MainWindow::new);
    for (name, page) in pages {
        cx.update(|cx| khipu.change(cx, page));
        stage.settle(&mut cx);
        for (to, from, palette) in [("dark", light, dark), ("light", dark, light)] {
            cx.update(|cx| put_on(palette, cx));
            stage.settle(&mut cx);
            let there = stage.shoot(&mut cx);
            cx.update(|cx| put_on(from, cx));
            stage.settle(&mut cx);
            cx.update(|cx| Theme { palette, ..Theme::of(cx) }.turn(cx));
            save(&stage.film(&mut cx, [0.0, 0.0, WINDOW.0, WINDOW.1], 12, 4), &format!("turn-{name}-{to}"));
            stage.settle(&mut cx);
            assert!(stage.shoot(&mut cx) == there, "{name}: something is left behind going {to}");
        }
    }
}

/// At every size of the letters of Windows, in the window it opens with and in the smallest: what each
/// page is for can still be reached.
#[test]
fn every_page_grows_with_the_text_of_windows() {
    type Change = fn(&mut AppState);
    let pages: [(&str, &[&str], Change); 7] = [
        ("list", &["Buscar expansiones", "Más opciones"], |_| ()),
        ("editor", &["Guardar"], |model| model.start_editing(";pedido")),
        ("editor-date", &["Nombre", "Guardar"], |model| {
            model.view = View::List;
            model.start_editing(";hoy");
        }),
        ("folder", &[], |model| model.view = View::FolderOptions("Clientes".into())),
        ("settings", &[], |model| {
            model.view = View::List;
            model.open_settings();
        }),
        ("prefix", &["Cambiarlas", "Cancelar"], |model| {
            model.set_prefix(":".into());
            model.offer_prefix_rename();
        }),
        ("import", &["Importar", "Cancelar"], |model| {
            model.decline_prefix_rename();
            model.close_settings();
            let export = Export { khipu_export: 1, expansions: vec![] };
            let group = |name: Option<&str>| TransferGroup { folder: name.map(str::to_owned), count: 4, selected: true };
            let groups = [None, Some("Clientes"), Some("Reuniones")].map(group).into();
            let issues = vec![(3, ";aviso".into(), ImportIssue::Duplicate), (8, ";clave".into(), ImportIssue::Command)];
            model.pending_transfer = Some(PendingTransfer { direction: TransferDirection::Import, export, groups, issues, left_out: 0 });
        }),
    ];
    for (of, size) in [("", DEFAULT_SIZE), ("small-", MIN_SIZE)] {
        let (width, height) = (f32::from(size.width), f32::from(size.height));
        for text_scale in TEXT_SIZES {
            let (mut cx, khipu, stage) = open(library("text"), (width, height), 1.0, MainWindow::new);
            cx.update(|cx| Theme { text_scale, ..Theme::of(cx) }.install(cx));
            for (name, needed, page) in pages {
                cx.update(|cx| khipu.change(cx, page));
                stage.settle(&mut cx);
                let shot = format!("text-{of}{}-{name}", text_scale * 100.0);
                save(&stage.shoot(&mut cx), &shot);
                for name in needed {
                    let place = stage.heard(&mut cx, name).and_then(|found| found.bounds());
                    let inside = |at: gpui::accesskit::Rect| at.x0 >= 0.0 && at.x1 <= width.into() && at.y1 <= height.into();
                    assert!(place.is_some_and(inside), "{shot}: {name} at {place:?}");
                }
            }
        }
    }
}

/// Every page as it is met, one after another in the same window, in light and dark.
#[test]
fn a_tour_of_every_page() {
    type Change = fn(&mut AppState);
    let groups = |names: [Option<&str>; 3]| names.map(|name| TransferGroup { folder: name.map(str::to_owned), count: 4, selected: true }).into();
    let pages: [(&str, Change); 19] = [
        ("list", |_| ()),
        ("grid", |model| model.settings.grid_view = true),
        ("picking", |model| {
            model.settings.grid_view = false;
            model.start_picking();
            model.set_selection([";firma", ";hoy"].map(str::to_owned).into());
        }),
        ("move", |model| model.start_moving(vec![";firma".into(), ";hoy".into()])),
        ("message", |model| {
            model.moving = None;
            model.stop_picking();
            model.delete(3);
        }),
        ("folder", |model| model.show_folder(Some("Clientes".into()))),
        ("folder-options", |model| model.view = View::FolderOptions("Clientes".into())),
        ("editor-new", |model| model.start_creating(None)),
        ("editor-questions", |model| model.start_editing(";pedido")),
        ("editor-date", |model| model.start_editing(";hoy")),
        ("tips", |model| model.view = View::Tips),
        ("settings", |model| {
            model.view = View::List;
            model.show_folder(None);
            model.open_settings();
        }),
        ("prefix", |model| {
            model.set_prefix(":".into());
            model.offer_prefix_rename();
        }),
        ("import", |_| ()),
        ("review", |model| {
            model.pending_transfer = None;
            model.library_issues = vec![(3, ";aviso".into(), ImportIssue::Duplicate), (8, ";clave".into(), ImportIssue::Command)];
            model.review_open = true;
        }),
        ("news", |model| {
            model.review_open = false;
            model.whats_new_open = true;
        }),
        ("stopped", |model| {
            model.dismiss_whats_new();
            model.watch.failed = true;
        }),
        ("empty-search", |model| {
            model.watch.failed = false;
            model.show_favorites(true);
            model.show_folder(Some("Reuniones".into()));
        }),
        ("empty", |model| {
            model.show_favorites(false);
            model.show_folder(None);
            (0..model.match_file.entries.len()).for_each(|_| model.delete(0));
        }),
    ];
    for (theme, palette) in themes().into_iter().take(2) {
        let (mut cx, khipu, stage) = open(library(&format!("tour-{theme}")), WINDOW, 1.5, MainWindow::new);
        cx.update(|cx| put_on(palette, cx));
        for (name, page) in pages {
            // Every draft is opened from the list.
            if name.starts_with("editor") {
                cx.update(|cx| khipu.change(cx, |model| model.view = View::List));
            }
            cx.update(|cx| {
                khipu.change(cx, |model| {
                    page(model);
                    if name == "import" {
                        model.decline_prefix_rename();
                        model.close_settings();
                        let export = Export { khipu_export: 1, expansions: vec![] };
                        let groups = groups([None, Some("Clientes"), Some("Reuniones")]);
                        model.pending_transfer = Some(PendingTransfer { direction: TransferDirection::Import, export, groups, issues: vec![], left_out: 0 });
                    }
                });
            });
            // Consejos plays for as long as it is looked at.
            stage.play(&mut cx, Duration::from_millis(1200));
            save(&stage.shoot(&mut cx), &format!("tour-{theme}-{name}"));
            // The message of the one that was deleted waits for the list: taking it back would close the form.
            if name.starts_with("editor") {
                assert!(stage.heard(&mut cx, "Deshacer").is_none(), "{name}");
            }
        }
    }
}

/// The two pictures of the README: `SHOTS=docs`, and this test alone.
#[test]
fn the_pictures_of_the_readme() {
    let texts = r#"matches:
- {trigger: ";sig", label: Email signature, replace: "Best regards, Jamie Rivera · Customer Success, Northwind"}
- {trigger: ";today", replace: "{{d}}", vars: [{name: d, type: date, params: {format: "%B %-d, %Y", locale: en-US}}]}
- trigger: ";order"
  replace: "{{khipu}}"
  vars:
    - name: khipu
      type: khipu.questions
      params:
        template: "Hi [[name]], your order ships on [[day]]."
        fields: {name: {type: text}, day: {type: text}}
- {trigger: ";thanks", replace: "Thanks so much for getting back to me so quickly 😊"}
- {trigger: ";followup", label: Second reminder, replace: "Just following up on my note from last week. Is there anything else you need from me?"}
- {trigger: ";ooo", replace: "I'm out of the office until Monday and will reply as soon as I'm back."}
"#;
    let mut state = sample("readme", &[]);
    state.match_file = MatchFile::from_str(texts).unwrap_or_default();
    state.settings.lang = Lang::En;
    state.settings.grid_view = false;
    state.settings.favorites.extend([";sig".to_owned(), ";today".to_owned()]);
    let (mut cx, _khipu, stage) = open(state, WINDOW, 2.0, MainWindow::new);
    for (name, palette) in [("light", Palette::light([0x6B, 0x69, 0xD6])), ("dark", Palette::dark([0xC9, 0xC2, 0xEE]))] {
        cx.update(|cx| put_on(palette, cx));
        stage.settle(&mut cx);
        let shot = stage.shoot(&mut cx);
        assert_eq!(shot.dimensions(), (1800, 1200));
        save(&shot, &format!("screenshot-{name}"));
    }
}
