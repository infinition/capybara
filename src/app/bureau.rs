use super::*;
use crate::emulator::{sauvegarde, Edition};
use egui::{pos2, vec2, Align2, CornerRadius, FontId, Frame, Rect, RichText, Sense, Stroke, Ui};
use std::path::{Path, PathBuf};
use Onglet::*;

pub(super) const ENCRE: Color32 = Color32::from_rgb(245, 244, 255);
pub(super) const VIOLET: Color32 = Color32::from_rgb(192, 170, 255);
pub(super) const GRIS: Color32 = Color32::from_rgb(184, 183, 212);
const FOND: Color32 = Color32::from_rgb(19, 20, 34);
const PALE: Color32 = Color32::from_rgb(54, 51, 83);
const MENTHE: Color32 = Color32::from_rgb(28, 67, 68);
const TRAIT: Color32 = Color32::from_rgb(59, 59, 84);
const SURFACE: Color32 = Color32::from_rgb(32, 33, 53);
const VERT: Color32 = Color32::from_rgb(122, 236, 201);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FamilleConsole {
    Paradise,
    MyLab,
    Autre,
}

impl FamilleConsole {
    const ORDRE: [Self; 3] = [Self::Paradise, Self::MyLab, Self::Autre];

    fn cle(self) -> &'static str {
        match self {
            Self::Paradise => "home.family_paradise",
            Self::MyLab => "home.family_mylab",
            Self::Autre => "home.family_other",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ActionBonus {
    Ressusciter { etoile: Option<usize> },
    Echanger { champ: usize, slot: usize, id: u16, nom_champ: &'static str },
    Deplacer { de_champ: usize, de_slot: usize, vers_champ: usize, id: u16 },
    RetirerResident { champ: usize, slot: usize, id: u16 },
    SupprimerEtoile { slot: usize, id: u16 },
}

#[derive(Default)]
pub(super) struct AtelierArc2 {
    pub ouvert: bool,
    pub slot_cible: Option<usize>,
    pub base_octets: Vec<u8>,
    pub nom: String,
    pub prix_achat: u16,
    pub prix_vente: u16,
    pub sprites_info: Vec<crate::emulator::catalogue::SpriteArc2Info>,
    pub sprites_remplaces: std::collections::HashMap<usize, image::RgbaImage>,
    pub textures_sprites: std::collections::HashMap<usize, egui::TextureHandle>,
}

#[derive(Default)]
pub(super) struct EditeurGenes {
    pub ouvert: bool,
    pub espece_cible: Option<(u16, u8)>,
    pub yeux_cible: Option<Option<u16>>, // Some(None)=origine, Some(Some(id))=yeux du perso id
    pub couleur_cible: Option<u8>,
    pub filtre_espece: String,
    pub filtre_stade: u16, // 0=tous, 2..5
    pub filtre_yeux: String,
    pub apercu_cle: (u16, Option<u16>, u8),
    pub apercu_tex: Option<egui::TextureHandle>,
    pub nuances_cle: u16,
    pub nuances: Vec<[u8; 3]>,
}

#[derive(Default)]
pub(super) struct Espace {
    pub apercu: Option<String>,
    pub survol: Option<String>,
    pub credit: Option<(u32, u32)>,
    pub saisie_gp: String,
    pub action_bonus: Option<ActionBonus>,
    pub bonus_onglet: usize,
    pub objets_sous_onglet: usize,
    pub missions_sous_onglet: usize,
    pub filtre_carnet_champ: usize,
    pub filtre_objets: String,
    pub categorie_objets: u8,
    pub sac_seulement: bool,
    pub filtre_arc2: String,
    pub source_arc2: String,
    pub atelier_arc2: AtelierArc2,
    pub editeur_genes: EditeurGenes,
    pub champ_visite: usize,
    pub catalogue_cle: String,
    pub catalogue: crate::emulator::catalogue::CatalogueRom,
    pub portraits: std::collections::HashMap<(u16, usize), egui::TextureHandle>,
    pub icones_objets: std::collections::HashMap<u16, Option<egui::TextureHandle>>,
    pub icones_arc2: std::collections::HashMap<(usize, u16), Option<egui::TextureHandle>>,
    pub arc2_locaux_cle: String,
    pub arc2_locaux: Vec<crate::emulator::catalogue::ObjetArc2Local>,
    pub icones_arc2_locaux: std::collections::HashMap<u32, Option<egui::TextureHandle>>,
    pub partenaires_cle: String,
    pub partenaires_locaux: Vec<super::liaison::SauvegardePartenaire>,
    pub portraits_partenaires: std::collections::HashMap<String, Option<egui::TextureHandle>>,
    pub resumes_slots: std::collections::HashMap<
        PathBuf,
        (Option<std::time::SystemTime>, Option<crate::emulator::compagnon::ResumeTama>),
    >,
    pub filtre_famille: Option<FamilleConsole>,
    pub survol_moniteur_depuis: Option<f64>,
    pub information: Option<String>,
    pub taille: Option<egui::Vec2>,
    pub avant: Option<(ShellColor, crate::gui::fond::Habillage)>,
    pub vues: std::collections::HashMap<PathBuf, super::parties::Vue>,
    pub confirmation: Option<(String, bool)>,
    pub sync_confirmation: bool,
    pub secours: bool,
    pub images: bool,
    pub filtre_proteges: bool,
    pub filtre_jour: Option<chrono::NaiveDate>,
    pub calendrier_ouvert: bool,
    pub calendrier_mois: Option<(i32, u32)>,
    pub volet: usize,

    pub liste: Vec<PathBuf>,
    pub styles: std::collections::HashMap<PathBuf, crate::gui::fond::Habillage>,
    ouverture: Option<bool>,
    pub erreur: Option<String>,
}
impl Espace {
    pub fn actualiser(&mut self) {
        self.liste = sauvegarde::firmwares_connus();
        self.styles.clear();
        for chemin in &self.liste {
            if let Some(dossier) = sauvegarde::dossier_style_pour_dump(chemin) {
                self.styles
                    .insert(chemin.clone(), crate::gui::fond::Habillage::lire(&dossier));
            }
        }
    }
}
pub(super) fn style(ctx: &Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.style_mut(|s| {
        let mut v = egui::Visuals::dark();
        v.override_text_color = Some(ENCRE);
        v.panel_fill = FOND;
        v.window_fill = SURFACE;
        v.extreme_bg_color = FOND;
        v.selection.bg_fill = Color32::from_rgb(77, 61, 123);
        v.selection.stroke = Stroke::new(1.5f32, VIOLET);
        v.hyperlink_color = VIOLET;
        v.widgets.active.fg_stroke = Stroke::new(1.6f32, ENCRE);
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0f32, TRAIT);
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0f32, ENCRE);
        for (mode, bg) in [
            (&mut v.widgets.inactive, PALE),
            (&mut v.widgets.hovered, Color32::from_rgb(72, 65, 110)),
            (&mut v.widgets.active, Color32::from_rgb(90, 75, 141)),
            (&mut v.widgets.open, PALE),
        ] {
            mode.bg_fill = bg;
            mode.weak_bg_fill = bg;
            mode.bg_stroke = Stroke::NONE;
            mode.fg_stroke = Stroke::new(1.6f32, VIOLET);
            mode.corner_radius = CornerRadius::same(9);
        }
        v.window_corner_radius = CornerRadius::same(16);
        v.menu_corner_radius = CornerRadius::same(12);
        s.visuals = v;
        s.spacing.item_spacing = vec2(9., 10.);
        s.spacing.button_padding = vec2(13., 8.);
        s.spacing.interact_size.y = 30.;
        for (role, size) in [
            (egui::TextStyle::Body, 15.),
            (egui::TextStyle::Button, 15.),
            (egui::TextStyle::Heading, 22.),
            (egui::TextStyle::Small, 13.),
        ] {
            s.text_styles.insert(role, FontId::proportional(size));
        }
    });
}
pub(super) fn carte(ui: &mut Ui, contenu: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(SURFACE)
        .stroke((1., TRAIT))
        .corner_radius(18)
        .inner_margin(if ui.available_width() < 380. { 12 } else { 18 })
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            contenu(ui);
        });
}
pub(super) fn bouton(ui: &mut Ui, t: String) -> bool {
    ui.add(
        egui::Button::new(
            RichText::new(t)
                .size(16.)
                .family(egui::FontFamily::Name("titre".into()))
                .color(FOND),
        )
        .fill(VIOLET)
        .corner_radius(12)
        .min_size(vec2(124., 41.)),
    )
    .clicked()
}
pub(super) fn titre(ui: &mut Ui, t: String) {
    ui.label(
        RichText::new(t)
            .size(19.)
            .family(egui::FontFamily::Name("titre".into()))
            .color(ENCRE),
    );
}
pub(super) fn info(ui: &mut Ui, t: String) {
    ui.label(RichText::new(t).color(GRIS).size(14.));
}
pub(super) fn badge(ui: &mut Ui, t: String) {
    Frame::new()
        .corner_radius(9)
        .fill(MENTHE)
        .inner_margin(egui::Margin::symmetric(10, 5))
        .show(ui, |ui| {
            ui.label(
                RichText::new(t)
                    .family(egui::FontFamily::Name("titre".into()))
                    .color(ENCRE)
                    .color(VERT)
                    .size(13.),
            );
        });
}
fn etoile(p: &egui::Painter, c: egui::Pos2, r: f32, col: Color32) {
    for a in [vec2(r, 0.), vec2(0., r)] {
        p.line_segment([c - a, c + a], Stroke::new(r * 0.52, col));
    }
}
fn mascotte(p: &egui::Painter, r: Rect) {
    let id = egui::Id::new("capybara.logo");
    let texture = p
        .ctx()
        .data(|d| d.get_temp::<egui::TextureHandle>(id))
        .unwrap_or_else(|| {
            let im = image::load_from_memory(include_bytes!("../../assets/icone.png"))
                .expect("icone.png")
                .thumbnail(144, 144)
                .into_rgba8();
            let image = egui::ColorImage::from_rgba_unmultiplied(
                [im.width() as usize, im.height() as usize],
                im.as_raw(),
            );
            let t = p
                .ctx()
                .load_texture("capybara", image, egui::TextureOptions::LINEAR);
            p.ctx().data_mut(|d| d.insert_temp(id, t.clone()));
            t
        });
    let dim = texture.size_vec2();
    let dest = Rect::from_center_size(r.center(), dim * (r.size() / dim).min_elem());
    p.image(
        texture.id(),
        dest,
        Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
        Color32::WHITE,
    );
}
fn icone(ui: &Ui, centre: egui::Pos2, id: Onglet, c: Color32) {
    let p = ui.painter();
    let s = Stroke::new(1.8f32, c);
    let xy = |x: f32, y: f32| centre + vec2(x, y);
    let ligne = |a, b| {
        p.line_segment([a, b], s);
    };
    let cadre = |r: Rect| {
        p.rect_stroke(r, 3, s, egui::StrokeKind::Middle);
    };
    match id {
        Accueil => {
            p.add(egui::Shape::line(
                vec![xy(-9., -1.), xy(0., -9.), xy(9., -1.)],
                s,
            ));
            p.add(egui::Shape::line(
                vec![xy(-7., -2.), xy(-7., 8.), xy(7., 8.), xy(7., -2.)],
                s,
            ));
            ligne(xy(0., 4.), xy(0., 8.));
        }
        Sauvegardes => {
            cadre(Rect::from_center_size(centre, vec2(16., 17.)));
            ligne(xy(-4., -4.), xy(3., -4.));
            cadre(Rect::from_center_size(xy(0., 5.), vec2(9., 6.)));
        }
        Personnalisation => {
            p.circle_stroke(centre, 9., s);
            for (x, y) in [(-4., 0.), (0., -4.), (4., 0.), (0., 4.)] {
                p.circle_filled(xy(x, y), 1.6, c);
            }
        }
        Bonus => {
            // Etoile a 4 branches (bonus & gameplay)
            p.add(egui::Shape::closed_line(
                vec![
                    xy(0., -9.),
                    xy(2.6, -2.6),
                    xy(9., 0.),
                    xy(2.6, 2.6),
                    xy(0., 9.),
                    xy(-2.6, 2.6),
                    xy(-9., 0.),
                    xy(-2.6, -2.6),
                ],
                s,
            ));
        }
        Console => {
            for y in [-6., 0., 6.] {
                let x = if y == 0. { 4. } else { -3. };
                ligne(xy(-8., y), xy(x - 2., y));
                ligne(xy(x + 2., y), xy(8., y));
                p.circle_stroke(xy(x, y), 2., s);
            }
        }
        Commandes => {
            cadre(Rect::from_center_size(centre, vec2(20., 13.)));
            ligne(xy(-7., 0.), xy(-1., 0.));
            ligne(xy(-4., -3.), xy(-4., 3.));
            p.circle_filled(xy(4., 1.), 1.4, c);
            p.circle_filled(xy(7., -2.), 1.4, c);
        }
        Aide => {
            p.circle_stroke(centre, 9., s);
            p.text(
                centre,
                Align2::CENTER_CENTER,
                "?",
                FontId::proportional(14.),
                c,
            );
        }
        _ => {
            p.add(egui::Shape::line(
                vec![xy(-8., -5.), xy(-3., 0.), xy(-8., 5.)],
                s,
            ));
            ligne(xy(0., 5.), xy(8., 5.));
        }
    }
}
fn libelle(o: Onglet) -> &'static str {
    match o {
        Accueil => "nav.home",
        Console => "nav.prefs",
        Sauvegardes => "nav.saves",
        Personnalisation => "nav.look",
        Bonus => "nav.bonus",
        Commandes => "nav.controls",
        Aide => "nav.help",
        Outils => "nav.more",
        Uart => "nav.uart",
        Inspection => "nav.debug",
    }
}

fn edition(path: &Path) -> (String, ShellColor, bool) {
    let nom = path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .replace(['_', '-'], " ");
    let lab = nom.to_lowercase().replace(' ', "").contains("mylab");
    let e = Edition::depuis_le_nom(path);
    let etiquette = if lab {
        "MyLab".into()
    } else if e == Edition::Inconnue {
        nom
    } else {
        e.nom().to_string()
    };
    (
        etiquette,
        if lab {
            ShellColor::MyLab
        } else {
            ShellColor::pour_edition(e)
        },
        lab,
    )
}
fn famille_console(path: &Path) -> FamilleConsole {
    let (_, _, lab) = edition(path);
    if lab {
        return FamilleConsole::MyLab;
    }
    let e = Edition::depuis_le_nom(path);
    let nom = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    if e != Edition::Inconnue || nom.contains("paradise") {
        FamilleConsole::Paradise
    } else {
        FamilleConsole::Autre
    }
}

pub(super) fn vignette(
    ui: &Ui,
    r: Rect,
    coque: ShellColor,
    lab: bool,
    habillage: Option<&crate::gui::fond::Habillage>,
) {
    let p = ui.painter();
    let mut pal = coque.couleurs();
    if let Some(h) = habillage {
        if let Some([r, g, b]) = h.corps_couleur {
            pal.corps = Color32::from_rgb(r, g, b);
        }
        if let Some([r, g, b]) = h.chapeau_couleur {
            pal.calotte = Color32::from_rgb(r, g, b);
        }
        if let Some([r, g, b]) = h.bordure_couleur {
            pal.ombre = Color32::from_rgb(r, g, b);
        }
        if let Some([r, g, b]) = h.bouton_couleur {
            pal.bouton = Color32::from_rgb(r, g, b);
        }
        if let Some([r, g, b]) = h.molette_couleur {
            pal.accent = Color32::from_rgb(r, g, b);
        }
        if let Some([r, g, b]) = h.motif_couleur {
            pal.motif = Color32::from_rgb(r, g, b);
        }
    }
    let z = (r.width() / 104.).min(r.height() / 106.);
    let xy = |x, y| r.center() + vec2(x, y) * z;
    let rect = |x, y, w, h| Rect::from_center_size(xy(x, y), vec2(w, h) * z);
    let ox = if lab { 0. } else { -3. };
    let forme = |dy: f32| {
        (0..64)
            .map(|k| {
                let a = k as f32 * std::f32::consts::TAU / 64.;
                xy(
                    ox + a.cos() * 42. * (1. + 0.13 * a.sin()),
                    dy + a.sin() * 48.,
                )
            })
            .collect::<Vec<_>>()
    };
    if !lab {
        p.rect_filled(rect(41., -4., 12., 25.), 5. * z, pal.accent);
    }
    p.add(egui::Shape::convex_polygon(
        forme(3.),
        pal.ombre,
        Stroke::NONE,
    ));
    p.add(egui::Shape::convex_polygon(
        forme(0.),
        pal.corps,
        Stroke::NONE,
    ));
    // Calotte cassee a grands chevrons (profil Katubug) + faceplate etoilee.
    p.add(egui::Shape::convex_polygon(
        (0..=24)
            .map(|i| {
                let a = 3.84 + i as f32 * 1.74 / 24.;
                xy(ox + 42. * a.cos() * (1. + 0.135 * a.sin()), 48. * a.sin())
            })
            .collect(),
        pal.calotte,
        Stroke::NONE,
    ));
    for &(ax, bx, px, py) in &[
        (-28., -16., -24., -21.),
        (-16., -1., -9., -23.),
        (-1., 15., 8., -23.),
        (15., 28., 23., -21.),
    ] {
        p.add(egui::Shape::convex_polygon(
            vec![xy(ox + ax, -31.), xy(ox + bx, -31.), xy(ox + px, py)],
            pal.calotte,
            Stroke::NONE,
        ));
    }
    if lab {
        p.rect_filled(rect(ox, 2., 64., 50.), 10. * z, pal.motif);
    } else {
        let fc = xy(ox, 2.);
        let rx = 31. * z;
        let ry = 30. * z;
        let fp = |x: f32, y: f32| fc + vec2(x * rx, y * ry);
        let creux: [(f32, f32); 8] = [
            (0.75, 0.42),
            (0.26, 0.74),
            (-0.28, 0.73),
            (-0.75, 0.42),
            (-0.75, -0.32),
            (-0.38, -0.75),
            (0.26, -0.75),
            (0.77, -0.28),
        ];
        let pointes: [(f32, f32); 8] = [
            (0.70, 0.75),
            (0.00, 0.90),
            (-0.72, 0.73),
            (-0.99, 0.10),
            (-0.71, -0.74),
            (-0.08, -0.94),
            (0.72, -0.72),
            (0.99, 0.10),
        ];
        p.add(egui::Shape::convex_polygon(
            creux.iter().map(|&(x, y)| fp(x, y)).collect(),
            pal.motif,
            Stroke::NONE,
        ));
        for i in 0..8 {
            let a = creux[i];
            let b = creux[(i + 1) % 8];
            let pk = pointes[i];
            let ancre = ((a.0 + b.0) * 0.44, (a.1 + b.1) * 0.44);
            p.add(egui::Shape::convex_polygon(
                vec![fp(a.0, a.1), fp(pk.0, pk.1), fp(b.0, b.1), fp(ancre.0, ancre.1)],
                pal.motif,
                Stroke::NONE,
            ));
        }
    }
    p.rect_filled(
        rect(ox, 2., if lab { 50. } else { 48. }, if lab { 40. } else { 44. }),
        6. * z,
        FOND,
    );
    let x = ox;
    let y = 2.;
    p.rect_filled(
        rect(x, y, if lab { 46. } else { 43. }, if lab { 36. } else { 39. }),
        4. * z,
        Color32::from_rgb(202, 239, 237),
    );
    mascotte(p, rect(x, y, 31., 27.));
    for i in -1..=1 {
        let rayon_b = if lab { 4.2 } else { 5.0 };
        p.circle_filled(
            xy(x + i as f32 * 16., 35. - i32::abs(i) as f32 * 3.),
            rayon_b * z,
            pal.ombre,
        );
        p.circle_filled(
            xy(x + i as f32 * 16., 34. - i32::abs(i) as f32 * 3.),
            (rayon_b - 0.6) * z,
            pal.bouton,
        );
    }
}

impl TamagotchiApp {
    pub(super) fn aller(&mut self, o: Onglet) {
        if self.mode == Mode::Jeu {
            self.espace.taille = None;
        }
        self.mode = if o == Accueil {
            Mode::Accueil
        } else {
            Mode::Inspection
        };
        self.onglet = o;
        self.espace.apercu = None;
        self.espace.survol = None;
        self.espace.credit = None;
        self.espace.information = None;
        self.capture_touche = None;
        self.espace.confirmation = None;
        if o != Sauvegardes {
            self.espace.secours = false;
        }
        if o == Accueil {
            self.espace.actualiser();
        }
        if o == Personnalisation {
            self.art.relire();
            self.espace.avant = Some((self.shell_color, self.fond.clone()));
        }
        if o == Uart {
            self.uart_bridge.refresh_ports();
        }
    }
    fn jouer(&mut self, ui: &mut Ui, compact: bool) {
        let actif = self.machine.is_running;
        let largeur = if compact { 78. } else { ui.available_width() };
        let (r, rep) = ui.allocate_exact_size(
            vec2(largeur, if compact { 34. } else { 43. }),
            Sense::click(),
        );
        let label = self.i18n.t("nav.play");
        rep.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, actif, &label));
        let fond = if !actif {
            PALE
        } else if rep.hovered() || rep.has_focus() {
            Color32::from_rgb(212, 197, 255)
        } else {
            VIOLET
        };
        ui.painter().rect_filled(r, 12, fond);
        let couleur = if actif { FOND } else { GRIS };
        let texte = ui.painter().layout_no_wrap(
            label,
            FontId::new(
                if compact { 14. } else { 17. },
                egui::FontFamily::Name("titre".into()),
            ),
            couleur,
        );
        let c = r.center() - vec2(texte.size().x / 2. + 5., 0.);
        ui.painter().add(egui::Shape::convex_polygon(
            vec![c + vec2(-4., -6.), c + vec2(6., 0.), c + vec2(-4., 6.)],
            couleur,
            Stroke::NONE,
        ));
        ui.painter()
            .galley(c + vec2(12., -texte.size().y / 2.), texte, couleur);
        if actif
            && rep
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
        {
            self.capture_touche = None;
            self.espace.apercu = None;
            self.espace.survol = None;
            self.mode = Mode::Jeu;
        }
    }
    fn nav(&mut self, ui: &mut Ui, compact: bool) {
        for (key, items) in [
            ("nav.space", &[Accueil, Sauvegardes, Personnalisation, Bonus][..]),
            ("nav.app", &[Console, Commandes, Outils, Aide][..]),
        ] {
            if !compact {
                ui.add_space(13.);
                ui.horizontal(|ui| {
                    ui.add_space(11.);
                    ui.label(
                        RichText::new(self.i18n.t(key))
                            .size(11.5)
                            .family(egui::FontFamily::Name("titre".into()))
                            .color(ENCRE)
                            .extra_letter_spacing(1.3)
                            .color(GRIS),
                    );
                });
            }
            for &o in items {
                let actif = if self.mode == Mode::Accueil {
                    o == Accueil
                } else {
                    self.onglet == o || o == Outils && matches!(self.onglet, Uart | Inspection)
                };
                let (r, rep) = ui.allocate_exact_size(
                    vec2(ui.available_width(), if compact { 32. } else { 43. }),
                    Sense::click(),
                );
                let couleur = if actif { VIOLET } else { ENCRE };
                let label = self.i18n.t(libelle(o));
                rep.widget_info(|| {
                    egui::WidgetInfo::selected(egui::WidgetType::Button, true, actif, &label)
                });
                if actif || rep.hovered() || rep.has_focus() {
                    ui.painter()
                        .rect_filled(r, 12, if actif { PALE } else { FOND });
                }
                icone(ui, r.left_center() + vec2(23., 0.), o, couleur);
                ui.painter().text(
                    r.left_center() + vec2(45., 0.),
                    Align2::LEFT_CENTER,
                    label,
                    FontId::new(15.0, egui::FontFamily::Name("titre".into())),
                    couleur,
                );
                if rep
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    self.aller(o);
                    if compact {
                        ui.close();
                    }
                }
            }
        }
    }
    pub(super) fn bureau(&mut self, ctx: &Context) {
        let size = ctx.screen_rect().size();
        if size.x >= 340. && size.y >= 390. && (self.espace.taille.is_some() || size.x > 600.) {
            self.espace.taille = Some(size);
        }
        let compact = size.x < 800.;
        if !compact {
            SidePanel::left("nav")
                .resizable(false)
                .exact_width(206.)
                .frame(Frame::new().fill(SURFACE).inner_margin(14))
                .show(ctx, |ui| {
                    ui.spacing_mut().item_spacing.y = 5.;
                    ui.add_space(10.);
                    ui.horizontal(|ui| {
                        ui.add_space(4.);
                        let (r, _) = ui.allocate_exact_size(vec2(40., 46.), Sense::hover());
                        mascotte(ui.painter(), r);
                        ui.label(
                            RichText::new(self.i18n.t("nav.title"))
                                .family(egui::FontFamily::Name("titre".into()))
                                .color(ENCRE)
                                .size(22.),
                        );
                    });
                    ui.add_space(14.);
                    self.jouer(ui, false);
                    egui::ScrollArea::vertical()
                        .id_salt("navigation")
                        .show(ui, |ui| {
                            self.nav(ui, false);
                            ui.add_space((ui.available_height() - 72.).max(12.));
                            ui.separator();
                            ui.horizontal(|ui| {
                                ui.add_space(10.);
                                ui.label(
                                    RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                                        .color(GRIS)
                                        .size(13.),
                                );
                                if matches!(self.maj.etat(), crate::maj::EtatMaj::Disponible { .. })
                                    && ui.small_button(self.i18n.t("home.update")).clicked()
                                {
                                    self.aller(Aide);
                                }
                            });
                        });
                });
        } else {
            TopBottomPanel::top("compact")
                .frame(Frame::new().fill(SURFACE).inner_margin(8))
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.menu_button(self.i18n.t("nav.menu"), |ui| {
                            ui.set_min_width(194.);
                            egui::ScrollArea::vertical()
                                .max_height((size.y - 100.).max(160.))
                                .show(ui, |ui| self.nav(ui, true));
                        });
                        let (r, _) = ui.allocate_exact_size(vec2(30., 28.), Sense::hover());
                        mascotte(ui.painter(), r);
                        if ui.available_width() > 181. {
                            ui.strong(self.i18n.t("nav.title"));
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            self.jouer(ui, true)
                        });
                    });
                });
        }
        let o = if self.mode == Mode::Accueil {
            Accueil
        } else {
            self.onglet
        };
        self.rafraichir_la_texture(ctx);
        CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(FOND)
                    .inner_margin(if size.x < 600. { 12 } else { 26 }),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(self.i18n.t(libelle(o)))
                            .size(if size.x < 470. { 23. } else { 29. })
                            .family(egui::FontFamily::Name("titre".into()))
                            .color(ENCRE),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if o == Accueil {
                            egui::ComboBox::from_id_salt("lang")
                                .width(80.)
                                .selected_text(self.i18n.language().display_name())
                                .show_ui(ui, |ui| {
                                    for l in [Language::Fr, Language::En, Language::Zh] {
                                        if ui
                                            .selectable_label(
                                                l == self.i18n.language(),
                                                l.display_name(),
                                            )
                                            .clicked()
                                        {
                                            self.changer_langue(l);
                                        }
                                    }
                                });
                        } else if o == Personnalisation {
                            let nom_console = if !self.load_path_input.is_empty() {
                                edition(Path::new(&self.load_path_input)).0
                            } else if self.machine.periph.display.my_lab {
                                "MyLab".to_string()
                            } else {
                                self.shell_color.nom().to_string()
                            };
                            let texte = self
                                .i18n
                                .t_args("look.editing_console", &[("name", &nom_console)]);
                            let rep = Frame::NONE
                                .fill(SURFACE)
                                .stroke(Stroke::new(1.0_f32, TRAIT))
                                .corner_radius(CornerRadius::same(11))
                                .inner_margin(egui::Margin::symmetric(12, 5))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(texte)
                                            .size(13.5)
                                            .strong()
                                            .color(VIOLET),
                                    );
                                })
                                .response;
                            if !self.load_path_input.is_empty() {
                                let fichier = Path::new(&self.load_path_input)
                                    .file_name()
                                    .unwrap_or_default()
                                    .to_string_lossy()
                                    .into_owned();
                                rep.on_hover_text(fichier);
                            }
                        }
                    });
                });
                ui.add_space(7.);
                if let Some(msg) = self.espace.erreur.clone() {
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("×").clicked() {
                            self.espace.erreur = None;
                        }
                        ui.colored_label(Color32::from_rgb(255, 156, 169), msg);
                    });
                }
                if self.vitesse == 0. {
                    ui.horizontal_wrapped(|ui| {
                        badge(ui, self.i18n.t("save.onhold"));
                        if ui.button(self.i18n.t("home.play")).clicked() {
                            self.vitesse = 1.;
                            self.ancre_allure = None;
                            self.veille = Default::default();
                        }
                    });
                }
                let mut contenu = ui.available_rect_before_wrap();
                let avec_console =
                    !matches!(o, Accueil | Personnalisation) && self.machine.empreinte.is_some();
                if avec_console {
                    let zone = ui.available_rect_before_wrap();
                    if zone.width() >= 720. && zone.height() >= 346. {
                        let max_largeur = (zone.width() * 0.56).max(240.).min(540.);
                        let largeur = (zone.width() * 0.31 * self.zoom_bureau).clamp(184., max_largeur);
                        let droite =
                            Rect::from_min_max(pos2(zone.right() - largeur, zone.top()), zone.max);
                        let mut panneau = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(droite)
                                .id_salt("console-droite"),
                        );
                        self.moniteur(&mut panneau, false);
                        contenu.max.x = droite.left() - 18.;
                    } else if zone.height() > 246. {
                        self.moniteur(ui, true);
                        contenu = ui.available_rect_before_wrap();
                    }
                }
                let mut page = ui.new_child(egui::UiBuilder::new().max_rect(contenu).id_salt("contenu"));
                page.set_clip_rect(contenu.intersect(ui.clip_rect()));
                let ui = &mut page;
                if let Some(message) = &self.espace.information {
                    badge(ui, message.clone());
                }
                match o {
                    Bonus => self.barre_onglets_bonus(ui),
                    Outils | Uart | Inspection => self.barre_onglets_outils(ui),
                    _ => {}
                }
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .id_salt((
                        "pages",
                        o as u8,
                        if o == Bonus { self.espace.bonus_onglet } else { 0 },
                    ))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        match o {
                            Accueil => self.accueil(ui),
                            Console => self.preferences(ui),
                            Sauvegardes => self.parties(ui),
                            Personnalisation => self.atelier(ui, ctx),
                            Bonus => self.page_bonus(ui, ctx),
                            Commandes => carte(ui, |ui| {
                                if crate::ui::touches_panel::dessiner(
                                    ui,
                                    &mut self.touches,
                                    &mut self.souris,
                                    &mut self.capture_touche,
                                    &self.i18n,
                                ) {
                                    self.retenir_la_partie();
                                }
                            }),
                            Aide => carte(ui, |ui| {
                                crate::ui::aide::dessiner(ui, &self.i18n, &self.maj);
                            }),
                            Outils | Uart | Inspection => self.outils(ui),
                        }
                        ui.add_space(10.);
                    });
            });
    }
}

fn ciel(ui: &Ui, r: Rect) {
    let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
    let nuit = Color32::from_rgb(42, 40, 82);
    p.rect_filled(r, 22, nuit);
    let pt = |x, y| r.min + vec2(r.width() * x, r.height() * y);
    let lune = pt(0.905, 0.22);
    let rayon = (r.height() * 0.067).clamp(7., 19.);
    p.circle_filled(lune, rayon * 1.6, Color32::from_white_alpha(6));
    p.circle_filled(lune, rayon, Color32::from_rgb(255, 221, 159));
    p.circle_filled(lune - vec2(0.34, 0.3) * rayon, rayon * 0.88, nuit);
    for j in 0..40 {
        let x = 0.035 + ((j * 37) % 97) as f32 * 0.0095;
        let y = 0.07 + ((j * 67 + 4) % 101) as f32 * 0.0084;
        if x > 0.46 || y < 0.11 || y > 0.86 {
            p.circle_filled(
                pt(x, y),
                if j % 4 == 0 { 1.6 } else { 0.95 },
                Color32::from_white_alpha(108),
            );
        }
    }
    for (x, y, z) in [
        (0.51, 0.51, 7.),
        (0.83, 0.1, 6.),
        (0.6, 0.1, 4.),
        (0.88, 0.7, 5.),
        (0.46, 0.32, 4.),
    ] {
        etoile(&p, pt(x, y), z, Color32::from_rgb(247, 173, 77));
    }
    for (x, y, k, col) in [
        (0.64, 1.08, 0.23, Color32::from_rgb(74, 62, 133)),
        (0.814, 1.14, 0.18, Color32::from_rgb(68, 87, 152)),
    ] {
        let points = (0..=52)
            .map(|j| {
                let u = j as f32 / 52.;
                let px = x - k + 2. * k * u;
                let py = y - 0.32 * (1. - (2. * u - 1.).powi(2)).max(0.).sqrt();
                pt(px, py)
            })
            .filter(|v| v.x < r.right() - 16. && v.y < r.bottom())
            .collect::<Vec<_>>();
        if points.len() < 2 {
            continue;
        }
        let mut points = points;
        points.push(pos2(points.last().unwrap().x, r.bottom()));
        points.push(pos2(points[0].x, r.bottom()));
        let shape = egui::Shape::convex_polygon(points, col, Stroke::NONE);
        p.add(shape);
    }
    for (x, y) in [(0.56, 0.9), (0.92, 0.92), (0.97, 0.86)] {
        etoile(&p, pt(x, y), 4., VIOLET);
    }
}
fn colonnes(ui: &Ui, min: f32, max: usize) -> (usize, f32) {
    let n = (((ui.available_width() + 10.) / (min + 10.)).floor() as usize).clamp(1, max);
    (
        n,
        (ui.available_width() - ui.spacing().item_spacing.x * (n - 1) as f32) / n as f32,
    )
}
fn tuile(ui: &mut Ui, w: f32, h: f32, actif: bool, label: &str) -> (Rect, egui::Response) {
    let (r, rep) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    rep.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, actif, label));
    ui.painter()
        .rect_filled(r, 15, if actif { PALE } else { SURFACE });
    ui.painter().rect_stroke(
        r,
        15,
        if actif || rep.hovered() || rep.has_focus() {
            Stroke::new(1.8f32, VIOLET)
        } else {
            Stroke::new(1.0f32, TRAIT)
        },
        egui::StrokeKind::Inside,
    );
    if actif {
        let c = r.right_top() + vec2(-16., 16.);
        ui.painter().circle_filled(c, 9., VIOLET);
        ui.painter().add(egui::Shape::line(
            vec![c + vec2(-4., 0.), c + vec2(-1., 3.), c + vec2(4., -3.)],
            Stroke::new(1.8f32, SURFACE),
        ));
    }
    (r, rep.on_hover_cursor(egui::CursorIcon::PointingHand))
}
fn court(s: &str, n: usize) -> String {
    if s.chars().count() > n {
        format!(
            "{}…",
            s.chars().take(n.saturating_sub(1)).collect::<String>()
        )
    } else {
        s.into()
    }
}
impl TamagotchiApp {
    fn ajouter(&mut self) {
        if let Some(p) = rfd::FileDialog::new()
            .add_filter(self.i18n.t("home.file"), &["bin", "rom", "dump", "raw"])
            .pick_file()
        {
            let cible = sauvegarde::adopter_firmware(&p);
            self.load_firmware(cible.clone());
            self.espace.actualiser();
            if self.machine.empreinte.is_none() || self.load_path_input != cible.to_string_lossy() {
                self.espace.erreur = self.status_msg.clone();
            }
        }
    }
    fn apercu_console(&mut self, ui: &mut Ui, zone: Rect) {
        if zone.width() < 8. || zone.height() < 8. {
            return;
        }
        if self.machine.empreinte.is_none() && self.art.choix.is_none() {
            if let Some(id) = self
                .fond
                .illustration_effective_pour_coque(self.shell_color, self.machine.periph.display.my_lab)
            {
                self.art.charger(ui.ctx(), &id);
            }
        }
        if self.machine.empreinte.is_none() && self.art.choix.is_none() {
            vignette(ui, zone, self.shell_color, false, Some(&self.fond));
        } else {
            let mut enfant = ui.new_child(egui::UiBuilder::new().max_rect(zone).id_salt("apercu"));
            enfant.set_clip_rect(ui.clip_rect().intersect(zone));
            self.dessiner_la_console(ui.ctx(), &mut enfant, zone);
        }
    }
    fn accueil(&mut self, ui: &mut Ui) {
        let pret = self.machine.empreinte.is_some();
        let w = ui.available_width();
        let petit = w < 490.;
        let h_banniere = if petit {
            (426. * self.zoom_bureau).clamp(360., 520.)
        } else {
            (288. * self.zoom_bureau).clamp(230., 430.)
        };
        let (r, _) = ui.allocate_exact_size(vec2(w, h_banniere), Sense::hover());
        ciel(ui, r);
        let img = if petit {
            let h_img = (166. * self.zoom_bureau).clamp(132., 224.);
            let w_img = (168. * self.zoom_bureau).clamp(134., (w - 32.).max(134.));
            Rect::from_center_size(r.center_top() + vec2(0., h_img * 0.5 + 10.), vec2(w_img, h_img))
        } else {
            Rect::from_center_size(
                r.min + vec2(w * 0.747, r.height() / 2.),
                vec2((w * 0.44 * self.zoom_bureau).clamp(160., w * 0.46), (h_banniere - 28.).max(160.)),
            )
        };
        let contenu = if petit {
            Rect::from_min_max(r.min + vec2(17., img.bottom() + 8.), r.max - vec2(14., 9.))
        } else {
            Rect::from_min_max(
                r.min + vec2(26., 30.),
                r.min + vec2((img.left() - 12.).max(r.min.x + 180.), h_banniere - 24.),
            )
        };
        let outils_visibles = self.survol_outils_console(ui, img);
        let pilule_zone = Rect::from_min_size(
            img.min + vec2(4., 4.),
            vec2((img.width() - 8.).clamp(80., 184.), 30.),
        );
        let sur_pilule = outils_visibles
            && ui
                .input(|i| i.pointer.hover_pos())
                .is_some_and(|p| pilule_zone.contains(p));
        if self.ecran_bureau {
            let zone_ecran = Rect::from_min_max(
                img.min,
                pos2(img.max.x, (img.max.y - 30.).max(img.min.y + 40.)),
            );
            self.dessiner_ecran_carte(ui, zone_ecran, None, sur_pilule, "accueil-ecran");
            let zone_retour = Rect::from_min_max(
                pos2(img.min.x, zone_ecran.max.y + 2.),
                img.max,
            );
            let mut pied = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt("accueil-retour-coque")
                    .max_rect(zone_retour),
            );
            pied.vertical_centered(|ui| self.bouton_retour_coque(ui));
        } else {
            self.apercu_console(ui, img);
        }
        if outils_visibles {
            self.dessiner_outils_console(ui, pilule_zone, "accueil-outils");
        }
        let mut u = ui.new_child(egui::UiBuilder::new().max_rect(contenu));
        let label = if pret {
            edition(Path::new(&self.load_path_input)).0
        } else {
            self.i18n.t("home.welcome")
        };
        u.label(
            RichText::new(self.i18n.t(if pret { "home.banner" } else { "home.start" }))
                .color(VERT)
                .size(12.)
                .family(egui::FontFamily::Name("titre".into()))
                .color(ENCRE)
                .extra_letter_spacing(1.5),
        );
        u.add(
            egui::Label::new(
                RichText::new(label)
                    .size(if contenu.width() < 300. { 25. } else { 32. })
                    .family(egui::FontFamily::Name("titre".into()))
                    .color(ENCRE),
            )
            .truncate(),
        );
        let detail = if !pret {
            self.i18n.t("home.intro")
        } else if self.emplacement_choisi == sauvegarde::EMPLACEMENT_PAR_DEFAUT {
            self.i18n.t("home.slot")
        } else if self.emplacement_choisi.is_empty() {
            self.i18n.t("home.unsaved")
        } else {
            self.i18n
                .t_args("home.current", &[("name", &self.emplacement_choisi)])
        };
        if pret {
            u.add(egui::Label::new(RichText::new(detail).size(16.)).truncate());
        } else {
            u.label(detail);
        }
        u.add_space(5.);
        if !pret {
            if bouton(&mut u, self.i18n.t("home.add")) {
                self.ajouter();
            }
        } else if self.machine.is_running {
            u.horizontal_wrapped(|u| {
                if bouton(u, self.i18n.t("home.play")) {
                    self.mode = Mode::Jeu;
                }
                if u.button(self.i18n.t("nav.look")).clicked() {
                    self.aller(Personnalisation);
                }
            });
            if !self.machine.periph.display.is_enabled && !self.reprises.deces() {
                u.small(self.i18n.t("home.sleep"))
                    .on_hover_text(self.i18n.t("home.activate"));
            }
            if self.reprises.deces() && u.button(self.i18n.t("save.rescue")).clicked() {
                self.aller(Sauvegardes);
                self.espace.secours = true;
            }
        } else {
            u.label(self.i18n.t(if self.recherche_cle.is_some() {
                "home.loading"
            } else {
                "home.wait"
            }));
            if u.button(self.i18n.t("nav.more")).clicked() {
                self.aller(Outils);
            }
        }
        ui.add_space(8.);
        ui.horizontal_wrapped(|ui| {
            titre(ui, self.i18n.t("home.lib"));
            if pret
                && ui
                    .button(format!("+  {}", self.i18n.t("home.add")))
                    .clicked()
            {
                self.ajouter();
            }
            if ui.small_button(self.i18n.t("home.refresh")).clicked() {
                self.espace.actualiser();
            }
        });
        info(ui, self.i18n.t("home.importinfo"));
        let chemins = self.espace.liste.clone();
        if chemins.is_empty() {
            carte(ui, |ui| {
                titre(ui, self.i18n.t("home.empty"));
                info(ui, self.i18n.t("home.desc"));
            });
        } else {
            let mut groupes: Vec<(FamilleConsole, Vec<PathBuf>)> = FamilleConsole::ORDRE
                .into_iter()
                .map(|f| {
                    let items: Vec<PathBuf> = chemins
                        .iter()
                        .filter(|p| famille_console(p) == f)
                        .cloned()
                        .collect();
                    (f, items)
                })
                .filter(|(_, items)| !items.is_empty())
                .collect();

            // Reinitialise le filtre si la famille choisie n'a plus de console.
            if let Some(filtre) = self.espace.filtre_famille {
                if !groupes.iter().any(|(f, _)| *f == filtre) {
                    self.espace.filtre_famille = None;
                }
            }

            let plusieurs_familles = groupes.len() >= 2;
            if plusieurs_familles {
                ui.add_space(4.);
                ui.horizontal_wrapped(|ui| {
                    let tout_label = self
                        .i18n
                        .t_args("home.filter_all", &[("n", &chemins.len().to_string())]);
                    if ui
                        .selectable_label(self.espace.filtre_famille.is_none(), tout_label)
                        .clicked()
                    {
                        self.espace.filtre_famille = None;
                    }
                    for (fam, items) in &groupes {
                        let lib = format!("{} ({})", self.i18n.t(fam.cle()), items.len());
                        if ui
                            .selectable_label(self.espace.filtre_famille == Some(*fam), lib)
                            .clicked()
                        {
                            self.espace.filtre_famille = Some(*fam);
                        }
                    }
                });
                ui.add_space(4.);
            }

            if let Some(filtre) = self.espace.filtre_famille {
                groupes.retain(|(f, _)| *f == filtre);
            }

            let (n, cw) = colonnes(ui, 142., 4);
            let afficher_entetes = plusieurs_familles && self.espace.filtre_famille.is_none();
            for (fam, items) in groupes {
                if afficher_entetes {
                    ui.add_space(6.);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(self.i18n.t(fam.cle()))
                                .size(15.5)
                                .family(egui::FontFamily::Name("titre".into()))
                                .color(VIOLET),
                        );
                        ui.label(
                            RichText::new(format!("({})", items.len()))
                                .size(13.)
                                .color(GRIS),
                        );
                    });
                    ui.add_space(2.);
                }
                for row in items.chunks(n) {
                    ui.horizontal(|ui| {
                        for p in row {
                            let courant = self.load_path_input == p.to_string_lossy();
                            let (label, palette, lab) = edition(p);
                            let (r, rep) = tuile(ui, cw, 151., courant, &label);
                            let image =
                                Rect::from_center_size(r.center() - vec2(0., 21.), vec2(86., 88.));
                            let style_console = if courant {
                                Some(self.fond.clone())
                            } else {
                                self.espace.styles.get(p).cloned()
                            };
                            let illustration_tex = if courant {
                                self.art.choix.as_ref().map(|(_, ill)| ill.apercu.clone())
                            } else {
                                let eff_id = style_console
                                    .as_ref()
                                    .map(|h| h.illustration_effective_pour_coque(palette, lab))
                                    .unwrap_or_else(|| {
                                        Some(illustrations::id_pour_coque(palette, lab).to_string())
                                    });
                                eff_id.and_then(|id| {
                                    if let Some(t) = self.art.miniature_par_id(ui.ctx(), &id, 256) {
                                        Some(t)
                                    } else {
                                        let defaut = illustrations::id_pour_coque(palette, lab);
                                        self.art.miniature_par_id(ui.ctx(), defaut, 256)
                                    }
                                })
                            };
                            if let Some(tex) = illustration_tex {
                                let dim = tex.size_vec2();
                                let dest = Rect::from_center_size(
                                    image.center(),
                                    dim * (image.size() / dim).min_elem(),
                                );
                                ui.painter().image(
                                    tex.id(),
                                    dest,
                                    Rect::from_min_max(egui::Pos2::ZERO, pos2(1., 1.)),
                                    Color32::WHITE,
                                );
                            } else {
                                let coque_affichee = if courant {
                                    self.shell_color
                                } else {
                                    style_console
                                        .as_ref()
                                        .and_then(|h| {
                                            ShellColor::TOUTES
                                                .into_iter()
                                                .find(|c| c.nom() == h.modele)
                                        })
                                        .unwrap_or(palette)
                                };
                                vignette(ui, image, coque_affichee, lab, style_console.as_ref());
                            }
                            ui.painter().text(
                                r.center() + vec2(0., 34.),
                                Align2::CENTER_CENTER,
                                court(&label, (cw / 9.) as usize),
                                FontId::new(16., egui::FontFamily::Name("titre".into())),
                                ENCRE,
                            );
                            ui.painter().text(
                                r.center() + vec2(0., 56.),
                                Align2::CENTER_CENTER,
                                self.i18n.t(if courant {
                                    "home.active"
                                } else {
                                    "home.select"
                                }),
                                FontId::proportional(13.),
                                if courant { VIOLET } else { GRIS },
                            );
                            if rep
                                .on_hover_text(p.file_name().unwrap_or_default().to_string_lossy())
                                .clicked()
                                && !courant
                            {
                                self.load_firmware(p.clone());
                                if self.load_path_input != p.to_string_lossy() {
                                    self.espace.erreur = self.status_msg.clone();
                                }
                            }
                        }
                    });
                }
            }
            info(ui, self.i18n.t("home.choose"));
        }
        if self.machine.periph.display.my_lab {
            carte(ui, |ui| self.my_lab_sd_controls(ui));
        }
        if pret {
            ui.add_space(5.);
            info(ui, self.i18n.t("home.right"));
        }
    }
    fn retenir_style(&mut self) {
        self.fond.modele = self.shell_color.nom().into();
        if !self.load_path_input.is_empty() {
            self.espace
                .styles
                .insert(PathBuf::from(&self.load_path_input), self.fond.clone());
        }
        if let Some(dir) = self.dossier_du_papier() {
            self.fond.ecrire(&dir);
            self.retenir_la_partie();
        }
    }
    fn atelier(&mut self, ui: &mut Ui, ctx: &Context) {
        let large = ui.available_width() > 635.;
        let apercu = |app: &mut Self, u: &mut Ui| {
            let taille = u.available_width();
            let h_apercu = (if large { 326. } else { 210. } * app.zoom_bureau).clamp(180., 480.);
            let (r, _) = u.allocate_exact_size(vec2(taille, h_apercu), Sense::hover());
            ciel(u, r);
            let outils_visibles = app.survol_outils_console(u, r);
            let pilule_zone = Rect::from_min_size(
                r.min + vec2(8., 8.),
                vec2((r.width() - 16.).clamp(80., 184.), 30.),
            );
            let sur_pilule = outils_visibles
                && u.input(|i| i.pointer.hover_pos())
                    .is_some_and(|p| pilule_zone.contains(p));
            if app.ecran_bureau {
                app.dessiner_ecran_carte(u, r.shrink(10.), None, sur_pilule, "atelier-ecran");
            } else {
                app.apercu_console(u, r.shrink(10.));
            }
            if outils_visibles {
                app.dessiner_outils_console(u, pilule_zone, "atelier-outils");
            }
            app.bouton_retour_coque(u);
            if app.machine.is_running {
                u.horizontal_wrapped(|u| {
                    if bouton(u, app.i18n.t("home.playcase")) {
                        app.screen_only = false;
                        app.mode = Mode::Jeu;
                    }
                    if !app.machine.periph.display.is_enabled {
                        u.small(app.i18n.t("home.sleep"));
                    }
                });
            }
        };
        if large {
            ui.columns(2, |cols| {
                apercu(self, &mut cols[0]);
                info(
                    &mut cols[0],
                    self.i18n.t(if self.machine.empreinte.is_some() {
                        "look.persist"
                    } else {
                        "look.trial"
                    }),
                );
                egui::ScrollArea::vertical()
                    .id_salt("atelier-interieur")
                    .max_height(cols[1].available_height().max(325.))
                    .show(&mut cols[1], |ui| self.options_atelier(ui, ctx));
            });
        } else {
            apercu(self, ui);
            self.options_atelier(ui, ctx);
        }
    }
    fn options_atelier(&mut self, ui: &mut Ui, ctx: &Context) {
        ui.horizontal_wrapped(|ui| {
            for (id, key) in ["look.art", "look.base", "look.details"].iter().enumerate() {
                if ui
                    .selectable_label(self.espace.volet == id, self.i18n.t(key))
                    .clicked()
                {
                    self.espace.volet = id;
                }
            }
        });
        match self.espace.volet {
            0 => {
                let est_mylab = self.machine.periph.display.my_lab;
                let actif_id = self
                    .art
                    .choix
                    .as_ref()
                    .map(|(id, _)| id.clone())
                    .unwrap_or_default();

                // 1. Coques illustrees integrees (par defaut)
                ui.label(egui::RichText::new(self.i18n.t("look.builtin")).strong());
                let integrees: Vec<&illustrations::CoqueIntegree> = illustrations::COQUES_INTEGREES
                    .iter()
                    .filter(|c| c.my_lab == est_mylab)
                    .collect();
                let (n, w) = colonnes(ui, 106., 3);
                for range in integrees.chunks(n) {
                    ui.horizontal(|ui| {
                        for coque in range {
                            let (r, rep) =
                                tuile(ui, w, 113., actif_id == coque.id, coque.label);
                            if let Some(t) = self.art.miniature_par_id(ctx, coque.id, 180) {
                                let dim = t.size_vec2();
                                let cadre = Rect::from_center_size(
                                    r.center() - vec2(0., 13.),
                                    vec2(80., 77.),
                                );
                                let dest = Rect::from_center_size(
                                    cadre.center(),
                                    dim * (cadre.size() / dim).min_elem(),
                                );
                                ui.painter().image(
                                    t.id(),
                                    dest,
                                    Rect::from_min_max(egui::Pos2::ZERO, pos2(1., 1.)),
                                    Color32::WHITE,
                                );
                            }
                            ui.painter().text(
                                r.center() + vec2(0., 38.),
                                Align2::CENTER_CENTER,
                                court(coque.label, (w / 8.) as usize),
                                FontId::proportional(14.),
                                ENCRE,
                            );
                            if rep.on_hover_text(coque.label).clicked() {
                                if self.art.charger(ctx, coque.id) {
                                    self.fond.illustration = coque.id.to_string();
                                    self.retenir_style();
                                    self.recomposer_les_papiers(ctx);
                                } else {
                                    self.espace.erreur = Some(self.i18n.t("look.missing"));
                                }
                            }
                        }
                    });
                }

                if !est_mylab {
                    ui.add_space(4.);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.;
                        ui.label(
                            egui::RichText::new(self.i18n.t("look.credit_prefix"))
                                .size(12.5)
                                .color(GRIS),
                        );
                        ui.hyperlink_to(
                            egui::RichText::new("@katubug").size(12.5),
                            "https://github.com/katubug",
                        );
                        ui.label(
                            egui::RichText::new(self.i18n.t("look.credit_suffix"))
                                .size(12.5)
                                .color(GRIS),
                        );
                    });
                }

                ui.add_space(6.);
                ui.separator();
                ui.label(egui::RichText::new(self.i18n.t("look.imported")).strong());
                info(ui, self.i18n.t("look.desc"));
                ui.horizontal_wrapped(|ui| {
                    if ui.button(self.i18n.t("look.add")).clicked() {
                        if let Some(p) = rfd::FileDialog::new()
                            .add_filter("PNG", &["png"])
                            .pick_file()
                        {
                            if let Some(n) = self.art.importer(ctx, &p) {
                                self.fond.illustration = n;
                                self.retenir_style();
                                self.recomposer_les_papiers(ctx);
                            } else {
                                self.espace.erreur = Some(self.i18n.t("look.missing"));
                            }
                        }
                    }
                    if ui.button(self.i18n.t("home.refresh")).clicked() {
                        self.art.relire();
                    }
                });
                let est_mylab_fichier = |p: &Path| {
                    let s = p
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_lowercase();
                    s.contains("my lab") || s.contains("mylab")
                };
                let images_filtrees: Vec<PathBuf> = self
                    .art
                    .images
                    .iter()
                    .filter(|p| est_mylab_fichier(p) == est_mylab)
                    .cloned()
                    .collect();
                for range in images_filtrees.chunks(n) {
                    ui.horizontal(|ui| {
                        for path in range {
                            let nom = path
                                .file_name()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .into_owned();
                            let label = path.file_stem().unwrap_or_default().to_string_lossy();
                            let label = label
                                .strip_prefix("Katubug - ")
                                .or_else(|| label.strip_prefix("Capybara - "))
                                .unwrap_or(&label);
                            let (r, rep) = tuile(ui, w, 113., actif_id == nom, label);
                            if let Some(t) = self.art.miniature_par_id(ctx, &nom, 180) {
                                let dim = t.size_vec2();
                                let cadre = Rect::from_center_size(
                                    r.center() - vec2(0., 13.),
                                    vec2(80., 77.),
                                );
                                let dest = Rect::from_center_size(
                                    cadre.center(),
                                    dim * (cadre.size() / dim).min_elem(),
                                );
                                ui.painter().image(
                                    t.id(),
                                    dest,
                                    Rect::from_min_max(egui::Pos2::ZERO, pos2(1., 1.)),
                                    Color32::WHITE,
                                );
                            }
                            ui.painter().text(
                                r.center() + vec2(0., 38.),
                                Align2::CENTER_CENTER,
                                court(label, (w / 8.) as usize),
                                FontId::proportional(14.),
                                ENCRE,
                            );
                            if rep.on_hover_text(&nom).clicked() {
                                if self.art.charger(ctx, &nom) {
                                    self.fond.illustration = nom;
                                    self.retenir_style();
                                    self.recomposer_les_papiers(ctx);
                                } else {
                                    self.espace.erreur = Some(self.i18n.t("look.missing"));
                                }
                            }
                        }
                    });
                }
            }
            1 => {
                info(ui, self.i18n.t("look.classic_desc"));
                let (n, w) = colonnes(ui, 125., 2);
                for range in ShellColor::TOUTES.chunks(n) {
                    ui.horizontal(|ui| {
                        for &coque in range {
                            let actif = self.art.choix.is_none() && self.shell_color == coque;
                            let (r, rep) = tuile(ui, w, 98., actif, coque.nom());
                            vignette(
                                ui,
                                Rect::from_center_size(r.center() - vec2(0., 12.), vec2(61., 63.)),
                                coque,
                                self.machine.periph.display.my_lab,
                                None,
                            );
                            ui.painter().text(
                                r.center() + vec2(0., 30.),
                                Align2::CENTER_CENTER,
                                coque.nom(),
                                FontId::proportional(14.),
                                ENCRE,
                            );
                            if rep.clicked() {
                                self.shell_color = coque;
                                self.fond.illustration =
                                    crate::gui::fond::ILLUSTRATION_CLASSIQUE.into();
                                self.art.choix = None;
                                self.fond.corps_couleur = None;
                                self.fond.bouton_couleur = None;
                                self.fond.molette_couleur = None;
                                self.fond.chapeau_couleur = None;
                                self.fond.motif_couleur = None;
                                self.fond.bordure_couleur = None;
                                self.retenir_style();
                                self.recomposer_les_papiers(ctx);
                            }
                        }
                    });
                }
                info(ui, self.i18n.t("look.note"));
            }
            _ => {
                if self.art.choix.is_none() {
                    carte(ui, |ui| self.couches(ui, ctx));
                } else {
                    carte(ui, |ui| self.couches_illustration(ui, ctx));
                }
            }
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button(self.i18n.t("look.reset")).clicked() {
                let my_lab = self.machine.periph.display.my_lab;
                self.shell_color = if my_lab {
                    ShellColor::MyLab
                } else {
                    ShellColor::pour_edition(self.machine.edition)
                };
                self.fond = Default::default();
                let defaut = illustrations::id_par_defaut(self.machine.edition, my_lab);
                self.art.choix = None;
                self.art.charger(ctx, defaut);
                self.retenir_style();
                self.recomposer_les_papiers(ctx);
            }
            if let Some((c, h)) = &self.espace.avant {
                if ui.button(self.i18n.t("look.undo")).clicked() {
                    self.shell_color = *c;
                    self.fond = h.clone();
                    let my_lab = self.machine.periph.display.my_lab;
                    if let Some(id) = self
                        .fond
                        .illustration_effective(self.machine.edition, my_lab)
                    {
                        self.art.charger(ctx, &id);
                    } else {
                        self.art.choix = None;
                    }
                    self.retenir_style();
                    self.recomposer_les_papiers(ctx);
                }
            }
        });
    }
}
impl TamagotchiApp {
    fn preferences(&mut self, ui: &mut Ui) {
        let mut modif = false;
        carte(ui, |ui| {
            titre(ui, self.i18n.t("prefs.speed"));
            ui.horizontal_wrapped(|ui| {
                for (v, t) in [
                    (0., self.i18n.t("lab.pause")),
                    (0.5, "0.5×".into()),
                    (1., self.i18n.t("home.time")),
                    (2., "2×".into()),
                    (4., "4×".into()),
                ] {
                    if ui.selectable_label(self.vitesse == v, t).clicked() {
                        self.vitesse = v;
                        self.veille = Default::default();
                        self.ancre_allure = None;
                    }
                }
            });
            modif |= ui
                .checkbox(
                    &mut self.pause_apres_reprise,
                    self.i18n.t("prefs.pause_restore"),
                )
                .changed();
            modif |= ui
                .checkbox(
                    &mut self.sync_horloge_apres_reprise,
                    self.i18n.t("prefs.sync_restore"),
                )
                .changed();
            info(ui, self.i18n.t("prefs.time"));
            ui.separator();
            let horloge = self.horloge_console();
            let mut sync_pc = false;
            ui.horizontal_wrapped(|ui| {
                if let Some(h) = horloge {
                    badge(
                        ui,
                        self.i18n.t_args(
                            "prefs.clock_tama",
                            &[("date", &super::portefeuille::format_horloge(h))],
                        ),
                    );
                }
                if ui
                    .add_enabled(
                        horloge.is_some(),
                        egui::Button::new(self.i18n.t("prefs.sync_clock")),
                    )
                    .clicked()
                {
                    sync_pc = true;
                }
            });
            if sync_pc {
                self.synchroniser_horloge_pc();
            }
        });
        let son = |app: &mut Self, ui: &mut Ui, m: &mut bool| {
            carte(ui, |ui| {
                titre(ui, app.i18n.t("prefs.audio"));
                if ui
                    .checkbox(&mut app.audio.enabled, app.i18n.t("prefs.enabled"))
                    .changed()
                {
                    *m = true;
                    if !app.audio.enabled {
                        app.audio.silence_buzzer();
                    }
                }
                ui.add_enabled_ui(app.audio.enabled, |ui| {
                    ui.spacing_mut().slider_width = (ui.available_width() - 133.).clamp(72., 230.);
                    *m |= ui
                        .add(
                            egui::Slider::new(&mut app.audio.volume, 0.0..=1.0)
                                .text(app.i18n.t("prefs.vol"))
                                .custom_formatter(|n, _| format!("{:.0} %", n * 100.))
                                .custom_parser(|s| {
                                    s.trim_end_matches('%')
                                        .trim()
                                        .parse::<f64>()
                                        .ok()
                                        .map(|n| n / 100.)
                                }),
                        )
                        .changed();
                    ui.horizontal_wrapped(|ui| {
                        ui.label(app.i18n.t("prefs.pitch"));
                        for f in [0.5f32, 1., 2., 4.] {
                            *m |= ui
                                .selectable_value(&mut app.audio.hauteur, f, format!("{f}×"))
                                .changed();
                        }
                    });
                });
            })
        };
        let vue = |app: &mut Self, ui: &mut Ui, m: &mut bool| {
            carte(ui, |ui| {
                titre(ui, app.i18n.t("prefs.view"));
                *m |= ui
                    .checkbox(&mut app.screen_only, app.i18n.t("prefs.only"))
                    .changed();
                if app.screen_only {
                    ui.horizontal_wrapped(|ui| {
                        for n in 1..=4 {
                            *m |= ui
                                .selectable_value(&mut app.screen_scale, n, format!("{n}×"))
                                .changed();
                        }
                    });
                } else {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(app.i18n.t("prefs.size"));
                        *m |= ui
                            .add(
                                egui::DragValue::new(&mut app.zoom_jeu)
                                    .range(0.5..=3.0)
                                    .speed(0.02)
                                    .suffix("×"),
                            )
                            .changed();
                    });
                    *m |= ui
                        .checkbox(&mut app.fond_transparent, app.i18n.t("prefs.clear"))
                        .changed();
                    #[cfg(target_os = "windows")]
                    {
                        *m |= ui
                            .checkbox(&mut app.couleur_cle_active, app.i18n.t("prefs.clip"))
                            .changed();
                    }
                }
                *m |= ui
                    .checkbox(&mut app.toujours_devant, app.i18n.t("prefs.top"))
                    .changed();
            })
        };
        if ui.available_width() > 660. {
            ui.columns(2, |cols| {
                son(self, &mut cols[0], &mut modif);
                vue(self, &mut cols[1], &mut modif);
            });
        } else {
            son(self, ui, &mut modif);
            vue(self, ui, &mut modif);
        }
        carte(ui, |ui| {
            titre(ui, self.i18n.t("prefs.sys"));
            self.dessiner_langue(ui);
            let demarre = self
                .espace
                .ouverture
                .get_or_insert_with(crate::demarrage::actif);
            if ui.checkbox(demarre, self.i18n.t("prefs.start")).changed() {
                if let Err(e) = crate::demarrage::regler(*demarre) {
                    *demarre = !*demarre;
                    self.espace.erreur = Some(e);
                }
            }
        });
        carte(ui, |ui| {
            titre(ui, self.i18n.t("prefs.capture"));
            self.dessiner_captures(ui);
            info(ui, self.i18n.t("prefs.info"));
        });
        if modif {
            self.retenir_la_partie();
        }
    }
    fn barre_onglets_outils(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            for o in [Outils, Uart, Inspection] {
                if ui
                    .selectable_label(
                        self.onglet == o,
                        self.i18n.t(if o == Outils {
                            "prefs.expert"
                        } else {
                            libelle(o)
                        }),
                    )
                    .clicked()
                {
                    self.aller(o);
                }
            }
        });
        ui.add_space(6.);
    }

    fn outils(&mut self, ui: &mut Ui) {
        if self.onglet != Outils {
            egui::ScrollArea::horizontal().show(ui, |ui| {
                ui.set_min_width(490.);
                self.diagnostic_avance(ui);
            });
            return;
        }
        carte(ui, |ui| {
            titre(ui, self.i18n.t("home.status"));
            ui.label(self.message_etat());
            ui.horizontal_wrapped(|ui| {
                if ui.button(self.i18n.t("home.manage")).clicked() {
                    let p = sauvegarde::dossier_firmwares();
                    let _ = std::fs::create_dir_all(&p);
                    let _ = open_dossier(&p);
                }
                if ui.button(self.i18n.t("prefs.restart")).clicked()
                    && !self.load_path_input.is_empty()
                {
                    self.load_firmware(self.load_path_input.clone().into());
                }
                if ui.button(self.i18n.t("prefs.rewind")).clicked() {
                    self.reculer();
                }
                self.bouton_machines(ui);
            });
            ui.collapsing(self.i18n.t("prefs.extra"), |ui| {
                self.dessiner_la_cle(ui);
            });
        });
        carte(ui, |ui| {
            titre(ui, self.i18n.t("prefs.remote"));
            self.serveur(ui);
        });
    }
}

impl TamagotchiApp {
    fn moniteur(&mut self, ui: &mut Ui, compact: bool) {
        let selection = self
            .espace
            .confirmation
            .as_ref()
            .map(|(f, _)| f)
            .or(self.espace.survol.as_ref())
            .or(self.espace.apercu.as_ref());
        let archive = selection
            .and_then(|nom| {
                self.reprises
                    .points()
                    .iter()
                    .position(|p| p.fichier == *nom)
            })
            .and_then(|i| {
                let p = &self.reprises.points()[i];
                let date = p.quand.format(&self.i18n.t("save.date")).to_string();
                let chemin = self.reprises.chemin_du_point(i)?;
                let vue = self.espace.vues.get(&chemin)?;
                Some((
                    date,
                    vue.image.clone(),
                    vue.etat(self.table_scenes.as_ref()),
                ))
            });
        let (legende, etat) = if let Some((date, image, etat)) = &archive {
            (
                date.clone(),
                if image.is_none() {
                    Some("save.off")
                } else {
                    *etat
                },
            )
        } else {
            (
                edition(Path::new(&self.load_path_input)).0,
                self.scene_actuelle().and_then(parties::etat),
            )
        };
        let w = ui.available_width();
        let h = if compact {
            let base = if ui.available_height() < 400. {
                86.
            } else {
                125.
            };
            (base * self.zoom_bureau).clamp(78., 200.)
        } else {
            (w * 1.1).min(ui.available_height() - 132.).max(160.)
        };
        let (r, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
        ciel(ui, r);

        let outils_visibles = self.survol_outils_console(ui, r);
        let pilule_zone = Rect::from_min_size(
            r.min + vec2(8., 8.),
            vec2((r.width() - 16.).clamp(80., 184.), 30.),
        );
        let sur_pilule = outils_visibles
            && ui
                .input(|i| i.pointer.hover_pos())
                .is_some_and(|p| pilule_zone.contains(p));

        let zone = if compact {
            Rect::from_min_size(r.min + vec2(4., 4.), vec2(h - 8., h - 8.))
        } else {
            r.shrink(8.)
        };
        if self.ecran_bureau {
            let archive_img = archive.as_ref().map(|(_, img, _)| img.as_ref());
            self.dessiner_ecran_carte(ui, zone, archive_img, sur_pilule, "moniteur-ecran");
        } else if let Some((_, image, _)) = &archive {
            let mut enfant = ui.new_child(egui::UiBuilder::new().id_salt("archive").max_rect(zone));
            enfant.set_clip_rect(ui.clip_rect().intersect(zone));
            self.rendre_console(ui.ctx(), &mut enfant, zone, Some(image.as_ref()));
        } else {
            self.apercu_console(ui, zone);
        }

        if outils_visibles {
            self.dessiner_outils_console(ui, pilule_zone, "moniteur-outils");
        }
        let detail = |ui: &mut Ui| {
            ui.spacing_mut().item_spacing.y = 4.;
            self.bouton_retour_coque(ui);
            ui.horizontal_wrapped(|ui| {
                badge(
                    ui,
                    self.i18n.t(if archive.is_some() {
                        "save.preview"
                    } else {
                        "save.live"
                    }),
                );
                if let Some(k) = etat {
                    ui.strong(self.i18n.t(k))
                        .on_hover_text(self.i18n.t("save.automatic"));
                }
            });
            ui.add(egui::Label::new(RichText::new(legende).size(15.).color(ENCRE)).truncate());
            if archive.is_some() {
                if ui.button(self.i18n.t("save.return")).clicked() {
                    self.espace.apercu = None;
                    self.espace.survol = None;
                    self.espace.confirmation = None;
                }
            } else if !compact {
                ui.add(
                    egui::Label::new(RichText::new(&self.emplacement_choisi).color(GRIS))
                        .truncate(),
                );
                if !self.machine.periph.display.is_enabled {
                    ui.small(self.i18n.t("home.activate"));
                }
            }
        };
        if compact {
            let mut enfant = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(
                r.min + vec2(h + 5., 6.),
                r.max - vec2(6., 4.),
            )));
            detail(&mut enfant);
        } else {
            ui.vertical(detail);
        }
    }

    fn survol_outils_console(&mut self, ui: &Ui, zone_survol: Rect) -> bool {
        let maintenant = ui.input(|i| i.time);
        let pos_pointeur = ui.input(|i| i.pointer.hover_pos());
        let survole = !egui::Popup::is_any_open(ui.ctx())
            && pos_pointeur.is_some_and(|p| {
                zone_survol.contains(p) && ui.ctx().layer_id_at(p) == Some(ui.layer_id())
            });
        if survole {
            let debut = *self.espace.survol_moniteur_depuis.get_or_insert(maintenant);
            let ecoule = maintenant - debut;
            if ecoule < 1.0 {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_secs_f64(
                        (1.0 - ecoule).max(0.016),
                    ));
                false
            } else {
                true
            }
        } else {
            self.espace.survol_moniteur_depuis = None;
            false
        }
    }

    fn dessiner_ecran_carte(
        &mut self,
        ui: &mut Ui,
        zone: Rect,
        archive: Option<Option<&egui::TextureHandle>>,
        bloquer_clic: bool,
        id_salt: &str,
    ) {
        let cadre_ecran = crate::ui::lcd_panel::fit_lcd(
            zone.shrink(6.),
            &self.machine.periph.display,
        );
        let p = ui.painter();
        p.rect_filled(cadre_ecran.expand(4.), 12., Color32::from_rgb(14, 15, 26));
        p.rect_stroke(
            cadre_ecran.expand(4.),
            12.,
            Stroke::new(1.2f32, TRAIT),
            egui::StrokeKind::Outside,
        );
        let image_ecran = match archive {
            Some(img) => img,
            None if self.machine.periph.display.is_enabled => self.ecran.as_ref(),
            None => None,
        };
        if let Some(texture) = image_ecran {
            p.image(
                texture.id(),
                cadre_ecran,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        } else {
            p.rect_filled(cadre_ecran, 6., Color32::BLACK);
        }
        if archive.is_none() && !bloquer_clic {
            let mut enfant = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt(id_salt)
                    .max_rect(cadre_ecran),
            );
            let rep = enfant.allocate_rect(cadre_ecran, Sense::click_and_drag());
            if !egui::Popup::is_any_open(ui.ctx()) && rep.hovered() {
                for (button, command) in [
                    (egui::PointerButton::Primary, self.souris.primaire),
                    (egui::PointerButton::Middle, self.souris.milieu),
                ] {
                    let pin = match command {
                        crate::touches::Bouton::A => Some(Machine::BOUTON_A),
                        crate::touches::Bouton::B => Some(Machine::BOUTON_B),
                        crate::touches::Bouton::C => Some(Machine::BOUTON_C),
                        crate::touches::Bouton::Molette => Some(Machine::BOUTON_MOLETTE),
                        _ => None,
                    };
                    if let Some(pin) = pin {
                        if rep.clicked_by(button) {
                            self.presser(pin);
                        } else if ui.ctx().input(|i| i.pointer.button_down(button))
                            && !rep.dragged()
                        {
                            self.maintenir(pin);
                        }
                    }
                }
                let crans = crate::ui::lcd_panel::crans_defilement(ui.ctx(), true, self.souris);
                if crans != 0 {
                    self.tourner_molette(crans);
                }
            }
        }
    }

    fn dessiner_outils_console(&mut self, ui: &mut Ui, pilule_zone: Rect, id_salt: &str) {
        let mut barre = ui.new_child(
            egui::UiBuilder::new()
                .id_salt(id_salt)
                .max_rect(pilule_zone),
        );
        barre.spacing_mut().item_spacing = vec2(4., 0.);
        barre.spacing_mut().button_padding = vec2(7., 3.);
        barre.spacing_mut().interact_size.y = 22.;
        Frame::new()
            .fill(Color32::from_rgba_unmultiplied(19, 20, 34, 220))
            .stroke((1.0f32, TRAIT))
            .corner_radius(10)
            .inner_margin(egui::Margin::symmetric(5, 3))
            .show(&mut barre, |ui| {
                ui.horizontal(|ui| {
                    let mut change = false;
                    if ui
                        .add_enabled(
                            self.zoom_bureau > 0.71,
                            egui::Button::new(RichText::new("−").size(13.)),
                        )
                        .on_hover_text(self.i18n.t("moniteur.zoom_out"))
                        .clicked()
                    {
                        self.zoom_bureau = (self.zoom_bureau - 0.15).clamp(0.7, 1.6);
                        change = true;
                    }
                    if ui
                        .add_enabled(
                            self.zoom_bureau < 1.59,
                            egui::Button::new(RichText::new("+").size(13.)),
                        )
                        .on_hover_text(self.i18n.t("moniteur.zoom_in"))
                        .clicked()
                    {
                        self.zoom_bureau = (self.zoom_bureau + 0.15).clamp(0.7, 1.6);
                        change = true;
                    }
                    let libelle_ecran = RichText::new(self.i18n.t("moniteur.lcd")).size(12.);
                    if ui
                        .selectable_label(self.ecran_bureau, libelle_ecran)
                        .on_hover_text(self.i18n.t(if self.ecran_bureau {
                            "moniteur.show_shell"
                        } else {
                            "moniteur.screen_only"
                        }))
                        .clicked()
                    {
                        self.ecran_bureau = !self.ecran_bureau;
                        change = true;
                    }
                    if change {
                        self.retenir_la_partie();
                    }
                });
            });
    }

    fn bouton_retour_coque(&mut self, ui: &mut Ui) {
        if self.ecran_bureau
            && ui
                .small_button(self.i18n.t("moniteur.show_shell"))
                .clicked()
        {
            self.ecran_bureau = false;
            self.retenir_la_partie();
        }
    }
}
