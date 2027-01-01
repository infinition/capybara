use capybara::{
    i18n::{I18n, Language},
    touches::{Souris, Touches},
    ui::touches_panel,
};
use egui::{vec2, CentralPanel, Context, Event, PointerButton, Pos2, RawInput, Rect};

#[test]
fn commandes_molette_accessibles_aux_petites_et_grandes_largeurs() {
    for langue in [Language::Fr, Language::En, Language::Zh] {
        let i18n = I18n::new(langue);
        for largeur in [286., 600., 1024.] {
            let ctx = Context::default();
            let mut souris = Souris {
                sensibilite: 155,
                inverser: true,
                ..Default::default()
            };
            let mut touches = Touches::default();
            let mut capture = None;
            let mut clic = None;
            let mut change = false;
            for passe in 0..4 {
                let mut input = RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(largeur, 1800.))),
                    ..Default::default()
                };
                if passe >= 2 {
                    let pos = clic.expect("bouton de réinitialisation");
                    input.events.push(Event::PointerMoved(pos));
                    input.events.push(Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed: passe == 2,
                        modifiers: Default::default(),
                    });
                }
                let output = ctx.run(input, |ctx| {
                    CentralPanel::default().show(ctx, |ui| {
                        change |= touches_panel::dessiner(
                            ui,
                            &mut touches,
                            &mut souris,
                            &mut capture,
                            &i18n,
                        );
                    });
                });
                for forme in output.shapes {
                    if let egui::Shape::Text(texte) = forme.shape {
                        if texte.galley.text() == i18n.t("dial.reset") {
                            let rect = Rect::from_min_size(texte.pos, texte.galley.size());
                            assert!(rect.right() <= largeur, "{langue:?} {largeur} {rect:?}");
                            clic = Some(rect.center());
                        }
                    }
                }
            }
            assert!(change);
            assert_eq!(souris.facteur_molette(), 1.);
        }
    }
}
