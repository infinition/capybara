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
    souris: crate::touches::Souris,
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
    let facteur = souris.facteur_molette();
    let pas = (molette.height() * 0.14).max(6.0) / facteur.abs();
    let (geste, tourne, reste) = ui.ctx().data_mut(|d| {
        let g = d.get_temp_mut_or_default::<crate::molette::Geste>(egui::Id::new(
            "capybara_geste_molette",
        ));
        (g.avancer(entree, pas), g.tourne(), g.reste(pas))
    });
    commandes.molette_tournee += geste.crans * facteur.signum() as i32;
    commandes.molette_reste = reste * facteur.signum();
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
    let crans = crans_defilement(ui.ctx(), survol, souris);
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
fn rect_norm(dessin: Rect, norm: Rect) -> Rect {
    Rect::from_min_max(
        pos2(
            dessin.min.x + dessin.width() * norm.min.x,
            dessin.min.y + dessin.height() * norm.min.y,
        ),
        pos2(
            dessin.min.x + dessin.width() * norm.max.x,
            dessin.min.y + dessin.height() * norm.max.y,
        ),
    )
}

pub(crate) fn coque_png(
    ui: &mut Ui,
    zone: Rect,
    illustration: &crate::app::illustrations::Illustration,
    ecran: Option<&TextureHandle>,
    angle_molette: f32,
    habits: &Habits<'_>,
    souris: crate::touches::Souris,
    enfonces: Enfonces,
) -> Commandes {
    let uv = Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
    let mut c = Commandes::default();
    if let Some(anim) = &illustration.animee {
        let dim = anim.corps.size_vec2();
        let facteur = (zone.width() / dim.x).min(zone.height() / dim.y).max(0.);
        let dessin = Rect::from_center_size(zone.center(), dim * facteur);
        let lcd = rect_norm(dessin, anim.lcd_rect);

        // 1. Faceplate derriere le corps (Paradise) : remplacable directement par
        //    un papier personnalise (`habits.papier`) dans l'Atelier.
        if let Some((ref face_tex, face_norm)) = anim.faceplate {
            if let Some(papier) = habits.papier {
                let zone_face = rect_norm(dessin, face_norm);
                ui.painter().image(papier.id(), zone_face, uv, Color32::WHITE);
            } else {
                ui.painter().image(face_tex.id(), dessin, uv, Color32::WHITE);
            }
        }

        // 2. Corps + calotte d'origine + logements de boutons.
        ui.painter().image(anim.corps.id(), dessin, uv, Color32::WHITE);

        // 3. Ecran LCD au premier plan avec un fond debordant de 2 px (zero jour).
        ui.painter()
            .rect_filled(lcd.expand(2.0), 3.0, Color32::from_rgb(24, 22, 42));
        if let Some(texture) = ecran {
            ui.painter().image(texture.id(), lcd, uv, Color32::WHITE);
        }
        ui.painter().rect_stroke(
            lcd.expand(1.0),
            2.0,
            Stroke::new(1.2_f32, Color32::from_rgba_unmultiplied(18, 20, 38, 190)),
            egui::StrokeKind::Outside,
        );

        // 4. Titre au dessus de la dalle, abaisse pour ne jamais mordre la coque.
        let habillage = habits.reglages;
        if habillage.titre_visible && !habillage.titre.trim().is_empty() {
            let titre_col = habillage
                .titre_couleur
                .map(|[r, v, b]| Color32::from_rgb(r, v, b))
                .unwrap_or(anim.couleur_titre);
            let alpha = (habillage.titre_opacite.clamp(0.0, 1.0) * 255.0).round() as u8;
            let couleur = Color32::from_rgba_unmultiplied(
                titre_col.r(),
                titre_col.g(),
                titre_col.b(),
                alpha,
            );
            let taille = (lcd.width() * 0.112 * habillage.titre_taille.clamp(0.3, 3.0))
                .clamp(6.0, 38.0);
            let decalage_defaut = if anim.molette.is_some() { -0.005 } else { -0.025 };
            let pos = pos2(
                lcd.center().x,
                lcd.min.y
                    - taille * 0.56
                    + dessin.height() * (decalage_defaut + habillage.titre_dy.clamp(-0.2, 0.2)),
            );
            let texte = habillage.titre.trim();
            let fonte = egui::FontId::new(taille, egui::FontFamily::Name("titre".into()));
            let ombre = Color32::from_rgba_unmultiplied(18, 20, 42, (alpha as u32 * 185 / 255) as u8);
            for d in [vec2(0., 1.4), vec2(-0.9, 0.4), vec2(0.9, 0.4), vec2(0., -0.7)] {
                ui.painter()
                    .text(pos + d, egui::Align2::CENTER_CENTER, texte, fonte.clone(), ombre);
            }
            ui.painter()
                .text(pos, egui::Align2::CENTER_CENTER, texte, fonte, couleur);
        }

        // 5. Commandes tactiles de l'ecran.
        commandes_ecran(ui, lcd, souris, &mut c);
        if anim.molette.is_none() {
            c.molette = EtatBouton::default();
        }

        // 6. Les 3 boutons illustres A, B, C animes a l'appui.
        for (((sprite, norm_rect), touche), bas) in anim
            .boutons
            .iter()
            .zip([&mut c.bouton_a, &mut c.bouton_b, &mut c.bouton_c])
            .zip([enfonces.a, enfonces.b, enfonces.c])
        {
            let base_rect = rect_norm(dessin, *norm_rect);
            let rep = ui.allocate_rect(
                base_rect.expand(base_rect.width() * 0.14),
                Sense::click_and_drag(),
            );
            touche.clique |= rep.clicked();
            touche.maintenu |= rep.is_pointer_button_down_on();
            let appuye = bas || touche.maintenu;
            let dest = if appuye {
                let centre = base_rect.center() + vec2(0.0, base_rect.height() * 0.065);
                Rect::from_center_size(centre, base_rect.size() * 0.94)
            } else {
                base_rect
            };
            let teinte = if appuye {
                Color32::from_gray(214)
            } else {
                Color32::WHITE
            };
            ui.painter().image(sprite.id(), dest, uv, teinte);
            if !appuye && rep.hovered() {
                ui.painter().circle_filled(
                    dest.center(),
                    dest.width() * 0.44,
                    Color32::from_white_alpha(30),
                );
            }
        }

        // 7. Molette illustree animee (uniquement sur Paradise ; absente sur My Lab).
        if let Some((ref frames, roue_norm)) = anim.molette {
            let roue_base = rect_norm(dessin, roue_norm);
            let _ = commandes_roue(ui, dessin, roue_base, roue_base, souris, &mut c);
            let n_frames = frames.len().max(1);
            let idx = ((angle_molette.rem_euclid(1.0) * n_frames as f32).round() as usize)
                % n_frames;
            let tex_roue = &frames[idx];
            // Le déplacement du dessin ne modifie pas la zone de saisie.
            let course = enfonces.profondeur;
            let dest_roue = roue_base.translate(vec2(-roue_base.width() * 0.098 * course, 0.0));
            let teinte_roue = Color32::from_gray((255.0 - 22.0 * course).round() as u8);
            ui.painter().image(tex_roue.id(), dest_roue, uv, teinte_roue);
            c.antenne = roue_base;
        } else {
            c.antenne = Rect::NOTHING;
        }
        c.contour = contour_rectangle_arrondi(dessin, 0., 4);
    } else {
        let g = Gabarit::ajuster(zone);
        ui.painter()
            .rect_filled(g.lcd, 0, Color32::from_rgb(35, 31, 60));
        if let Some(texture) = ecran {
            ui.painter().image(texture.id(), g.lcd, uv, Color32::WHITE);
        }
        // Repli pour un PNG importe qui ne suit pas le gabarit a 7 ilots.
        ui.painter()
            .image(illustration.apercu.id(), g.dessin, uv, Color32::WHITE);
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
        let (_, r) = commandes_roue(ui, g.dessin, g.roue, g.roue, souris, &mut c);
        if enfonces.molette || r.is_pointer_button_down_on() {
            ui.painter()
                .rect_filled(g.roue, 12, Color32::from_black_alpha(40));
        }
        c.contour = contour_rectangle_arrondi(g.dessin, 0., 4);
    }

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
