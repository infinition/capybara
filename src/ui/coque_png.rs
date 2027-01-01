fn commandes_ecran(
    ui: &mut Ui,
    ecran_rect: Rect,
    souris: crate::touches::Souris,
    commandes: &mut Commandes,
) {
    let sur_ecran = ui.allocate_rect(ecran_rect, Sense::click_and_drag());
    let (gauche, droit, milieu) = if sur_ecran.is_pointer_button_down_on() {
        ui.input(|i| {
            (
                i.pointer.primary_down(),
                i.pointer.secondary_down(),
                i.pointer.middle_down(),
            )
        })
    } else {
        (false, false, false)
    };
    for (bouton, clique, tenu) in [
        (souris.primaire, sur_ecran.clicked(), gauche),
        (souris.secondaire, sur_ecran.secondary_clicked(), droit),
        (souris.milieu, sur_ecran.middle_clicked(), milieu),
    ] {
        let cible = match bouton {
            crate::touches::Bouton::Aucun => continue,
            crate::touches::Bouton::A => &mut commandes.bouton_a,
            crate::touches::Bouton::B => &mut commandes.bouton_b,
            crate::touches::Bouton::C => &mut commandes.bouton_c,
            crate::touches::Bouton::Molette => &mut commandes.molette,
        };
        cible.clique |= clique;
        cible.maintenu |= tenu;
    }
}

fn commandes_roue(
    ui: &mut Ui,
    coque: Rect,
    antenne: Rect,
    molette: Rect,
    commandes: &mut Commandes,
) -> (f32, egui::Response) {
    let reponse = ui.allocate_rect(molette, Sense::click_and_drag());
    // La fenetre transparente est aussi un bouton, comme sur la console :
    // maintenue elle ouvre le laboratoire, breve elle vaut B dans certains
    // menus. Le geste decide une fois pour toutes s'il s'agit d'un clic,
    // d'un maintien ou d'une rotation : une rotation n'appuie jamais, et
    // rien ne part vers la console avant que ce soit decide. Le nombre de
    // crans suit la course du pointeur, un cran par strie, et non plus le
    // nombre d'images ou il a bouge.
    let entree = lire_la_molette(ui, &reponse);
    let pas = (molette.height() * 0.14).max(6.0);
    let (geste, tourne) = ui.ctx().data_mut(|d| {
        let g = d.get_temp_mut_or_default::<crate::molette::Geste>(egui::Id::new(
            "capybara_geste_molette",
        ));
        (g.avancer(entree, pas), g.tourne())
    });
    commandes.molette_tournee += geste.crans;
    commandes.molette_glissement += geste.glissement;
    commandes.molette_saisie |= tourne;
    commandes.molette.maintenu |= geste.maintenu;
    commandes.molette.clique |= geste.clique;
    // La roue est ce qui deborde a droite de l'oeuf : c'est elle que la
    // decoupe de fenetre doit inclure, pas le rectangle d'accroche qui la
    // porte et qui est plus large qu'elle.
    commandes.antenne = molette;

    let survol = !egui::Popup::is_any_open(ui.ctx())
        && ui.input(|i| i.pointer.hover_pos()).is_some_and(|p| {
            (coque.contains(p) || antenne.contains(p))
                && ui.ctx().layer_id_at(p) == Some(ui.layer_id())
        });
    let crans = crans_defilement(ui.ctx(), survol);
    if crans != 0 {
        commandes.molette_tournee += crans;
    }

    (pas, reponse)
}

/// Coordonnées dans le canevas de référence des illustrations de la PR 20.
/// L'illustration et les zones tactiles suivent exactement la même transformation.
struct Gabarit {
    dessin: Rect,
    lcd: Rect,
    touches: [Pos2; 3],
    roue: Rect,
    rayon: f32,
}
impl Gabarit {
    fn ajuster(zone: Rect) -> Self {
        let facteur = (zone.width() / 1122.).min(zone.height() / 1072.).max(0.);
        let dessin = Rect::from_center_size(zone.center(), vec2(1122., 1072.) * facteur);
        let point = |x, y| dessin.min + vec2(x, y) * facteur;
        Self {
            dessin,
            lcd: Rect::from_min_max(point(279., 326.), point(694., 756.)),
            touches: [point(304., 886.), point(486., 936.), point(668., 886.)],
            roue: Rect::from_min_max(point(938., 398.), point(1051., 650.)),
            rayon: 54. * facteur,
        }
    }
}
pub(crate) fn coque_png(
    ui: &mut Ui,
    zone: Rect,
    image: &TextureHandle,
    ecran: Option<&TextureHandle>,
    souris: crate::touches::Souris,
    enfonces: Enfonces,
) -> Commandes {
    let g = Gabarit::ajuster(zone);
    let uv = Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
    ui.painter()
        .rect_filled(g.lcd, 0, Color32::from_rgb(35, 31, 60));
    if let Some(texture) = ecran {
        ui.painter().image(texture.id(), g.lcd, uv, Color32::WHITE);
    }
    ui.painter().image(image.id(), g.dessin, uv, Color32::WHITE);
    let mut c = Commandes::default();
    commandes_ecran(ui, g.lcd, souris, &mut c);
    for ((centre, touche), bas) in g
        .touches
        .into_iter()
        .zip([&mut c.bouton_a, &mut c.bouton_b, &mut c.bouton_c])
        .zip([enfonces.a, enfonces.b, enfonces.c])
    {
        let rep = ui.allocate_rect(
            Rect::from_center_size(centre, vec2(2., 2.) * g.rayon),
            Sense::click_and_drag(),
        );
        touche.clique |= rep.clicked();
        touche.maintenu |= rep.is_pointer_button_down_on();
        if bas || touche.maintenu || rep.hovered() {
            ui.painter().circle_filled(
                centre,
                g.rayon * 0.73,
                if bas || touche.maintenu {
                    Color32::from_black_alpha(65)
                } else {
                    Color32::from_white_alpha(60)
                },
            );
        }
    }
    let (_, r) = commandes_roue(ui, g.dessin, g.roue, g.roue, &mut c);
    if enfonces.molette || r.is_pointer_button_down_on() {
        ui.painter()
            .rect_filled(g.roue, 12, Color32::from_black_alpha(40));
    }
    c.contour = contour_rectangle_arrondi(g.dessin, 0., 4);
    c
}
#[cfg(test)]
#[test]
fn gabarit_illustration_reste_aligne() {
    for size in [vec2(1122., 1072.), vec2(280., 640.), vec2(1050., 360.)] {
        let zone = Rect::from_min_size(pos2(7., 45.), size);
        let g = Gabarit::ajuster(zone);
        assert!(zone.expand(0.01).contains_rect(g.dessin));
        assert!(g.dessin.contains_rect(g.roue));
        for p in g.touches {
            assert!(p.y - g.rayon > g.lcd.max.y && g.dessin.contains(p));
        }
        assert!((g.lcd.center().x - g.touches[1].x).abs() < 1.);
    }
}
