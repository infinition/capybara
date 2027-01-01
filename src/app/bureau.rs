use super::*;
use crate::emulator::{sauvegarde, Edition};
use egui::{pos2, vec2, Align2, CornerRadius, FontId, Frame, Rect, RichText, Sense, Stroke, Ui};
use std::path::{Path, PathBuf};
use Onglet::*;

pub(super) const ENCRE: Color32 = Color32::from_rgb(49, 43, 78);
pub(super) const VIOLET: Color32 = Color32::from_rgb(100, 70, 202);
pub(super) const GRIS: Color32 = Color32::from_rgb(103, 98, 130);
const FOND: Color32 = Color32::from_rgb(248, 247, 254);
const PALE: Color32 = Color32::from_rgb(237, 232, 255);
const MENTHE: Color32 = Color32::from_rgb(211, 246, 234);
const TRAIT: Color32 = Color32::from_rgb(226, 222, 241);
const BLANC: Color32 = Color32::WHITE;
const SOMBRE: Color32 = Color32::from_rgb(29, 109, 91);

#[derive(Default)]
pub(super) struct Espace {
    pub taille: Option<egui::Vec2>,
    pub avant: Option<(ShellColor, crate::gui::fond::Habillage)>,
    pub vues: std::collections::HashMap<PathBuf, super::parties::Vue>,
    pub confirmation: Option<(String, bool)>,
    pub secours: bool,
    pub images: bool,
    pub volet: usize,

    pub liste: Vec<PathBuf>,
    ouverture: Option<bool>,
    pub erreur: Option<String>,
}
impl Espace {
    pub fn actualiser(&mut self) {
        self.liste = sauvegarde::firmwares_connus();
    }
}
pub(super) fn style(ctx: &Context) {
    ctx.set_theme(egui::Theme::Light);
    ctx.style_mut(|s| {
        let mut v = egui::Visuals::light();
        v.override_text_color = Some(ENCRE);
        v.panel_fill = FOND;
        v.window_fill = BLANC;
        v.extreme_bg_color = BLANC;
        v.selection.bg_fill = Color32::from_rgb(215, 204, 255);
        v.selection.stroke = Stroke::new(1.5f32, VIOLET);
        v.hyperlink_color = VIOLET;
        v.widgets.active.fg_stroke = Stroke::new(1.6f32, ENCRE);
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0f32, TRAIT);
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0f32, ENCRE);
        for (mode, bg) in [
            (&mut v.widgets.inactive, PALE),
            (&mut v.widgets.hovered, Color32::from_rgb(223, 215, 255)),
            (&mut v.widgets.active, Color32::from_rgb(209, 194, 255)),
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
        .fill(BLANC)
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
                .color(BLANC),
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
                    .color(SOMBRE)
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
    // Un capybara en pixels et sa petite mandarine.
    let lignes = [
        "       gg       ",
        "      goo       ",
        "  ##  ooo   ##  ",
        " #bb###### #bb# ",
        " #dddddddddddb# ",
        " #bdbbbbbbbbd#  ",
        " #bb#bbbb#bbb#  ",
        "#bbb#bbbb#bbbb# ",
        "#bppbffffbbppb# ",
        "#bbbff##ffbbbb# ",
        "#bbbffffffbbbb# ",
        " #bbbffffbbbb#  ",
        "  ##bbbbbbb##   ",
        "    #######     ",
    ];
    let z = (r.width() / 16.).min(r.height() / 14.);
    for (y, l) in lignes.iter().enumerate() {
        for (x, c) in l.bytes().enumerate() {
            let color = match c {
                b'#' => ENCRE,
                b'b' => Color32::from_rgb(215, 146, 91),
                b'd' => Color32::from_rgb(246, 180, 118),
                b'f' => Color32::from_rgb(255, 215, 161),
                b'o' => Color32::from_rgb(255, 144, 61),
                b'g' => SOMBRE,
                b'p' => Color32::from_rgb(249, 136, 127),
                _ => continue,
            };
            p.rect_filled(
                Rect::from_min_size(
                    r.min + vec2(x as f32, y as f32) * z,
                    vec2(z + 0.25, z + 0.25),
                ),
                0,
                color,
            );
        }
    }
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
    (etiquette, ShellColor::pour_edition(e), lab)
}
pub(super) fn vignette(ui: &Ui, r: Rect, coque: ShellColor, lab: bool) {
    let p = ui.painter();
    let pal = coque.couleurs();
    let z = (r.width() / 104.).min(r.height() / 106.);
    let xy = |x, y| r.center() + vec2(x, y) * z;
    let rect = |x, y, w, h| Rect::from_center_size(xy(x, y), vec2(w, h) * z);
    if lab {
        p.rect_filled(rect(0., 2., 101., 72.), 12. * z, pal.ombre);
        p.rect_filled(rect(0., -1., 101., 72.), 12. * z, pal.corps);
        p.rect_filled(rect(0., -6., 82., 49.), 6. * z, ENCRE);
    } else {
        let forme = |dy: f32| {
            (0..64)
                .map(|k| {
                    let a = k as f32 * std::f32::consts::TAU / 64.;
                    xy(
                        -3. + a.cos() * 42. * (1. + 0.13 * a.sin()),
                        dy + a.sin() * 48.,
                    )
                })
                .collect::<Vec<_>>()
        };
        p.rect_filled(rect(41., -4., 12., 25.), 5. * z, pal.accent);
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
        p.add(egui::Shape::convex_polygon(
            (0..=24)
                .map(|i| {
                    let a = 3.73 + i as f32 * 1.96 / 24.;
                    xy(-3. + 42. * a.cos() * (1. + 0.13 * a.sin()), 48. * a.sin())
                })
                .collect(),
            pal.calotte,
            Stroke::NONE,
        ));
        for i in -2..=2 {
            p.add(egui::Shape::convex_polygon(
                vec![
                    xy(-9. + i as f32 * 12., -27.),
                    xy(3. + i as f32 * 12., -27.),
                    xy(-3. + i as f32 * 12., -21.),
                ],
                pal.calotte,
                Stroke::NONE,
            ));
        }
        p.rect_filled(rect(-3., 2., 61., 53.), 10. * z, pal.motif);
        p.rect_filled(rect(-3., 2., 48., 44.), 6. * z, ENCRE);
    }
    let x = if lab { 0. } else { -3. };
    let y = if lab { -6. } else { 2. };
    p.rect_filled(rect(x, y, if lab { 76. } else { 43. }, 39.), 4. * z, MENTHE);
    mascotte(p, rect(x, y, 31., 27.));
    for i in -1..=1 {
        p.circle_filled(
            xy(
                x + i as f32 * 17.,
                if lab {
                    26.
                } else {
                    34. - i32::abs(i) as f32 * 3.
                },
            ),
            5. * z,
            pal.ombre,
        );
        p.circle_filled(
            xy(
                x + i as f32 * 17.,
                if lab {
                    25.
                } else {
                    33. - i32::abs(i) as f32 * 3.
                },
            ),
            4.4 * z,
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
    pub(super) fn menu_jeu(&mut self, ui: &mut Ui) {
        ui.set_max_width(208.);
        for o in [Accueil, Sauvegardes, Personnalisation, Console, Commandes] {
            if ui.button(self.i18n.t(libelle(o))).clicked() {
                self.aller(o);
                ui.close();
            }
        }
        ui.separator();
        if ui
            .button(self.i18n.t(if self.vitesse == 0. {
                "home.time"
            } else {
                "lab.pause"
            }))
            .clicked()
        {
            self.vitesse = if self.vitesse == 0. { 1. } else { 0. };
            self.ancre_allure = None;
            self.veille = Default::default();
            ui.close();
        }
        if ui
            .checkbox(&mut self.audio.enabled, self.i18n.t("prefs.audio"))
            .changed()
        {
            self.retenir_la_partie();
        }
        if ui
            .checkbox(&mut self.screen_only, self.i18n.t("prefs.only"))
            .changed()
        {
            self.mode_applique = None;
            ui.close();
        }
        if ui
            .checkbox(&mut self.toujours_devant, self.i18n.t("prefs.top"))
            .changed()
        {
            self.mode_applique = None;
            ui.close();
        }
        if ui.button(self.i18n.t("save.take")).clicked() {
            self.poser_un_point();
            ui.close();
        }
        if ui.button(self.i18n.choisir("Fermer", "Close")).clicked() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
    fn nav(&mut self, ui: &mut Ui, compact: bool) {
        for (key, items) in [
            ("nav.space", &[Accueil, Sauvegardes, Personnalisation][..]),
            ("nav.app", &[Console, Commandes, Aide, Outils][..]),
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
                .frame(Frame::new().fill(BLANC).inner_margin(14))
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 5.;
                        ui.add_space(10.);
                        ui.horizontal(|ui| {
                            ui.add_space(4.);
                            let (r, _) = ui.allocate_exact_size(vec2(38., 36.), Sense::hover());
                            mascotte(ui.painter(), r);
                            ui.label(
                                RichText::new(self.i18n.t("nav.title"))
                                    .family(egui::FontFamily::Name("titre".into()))
                                    .color(ENCRE)
                                    .size(22.),
                            );
                        });
                        ui.add_space(14.);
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
                .frame(Frame::new().fill(BLANC).inner_margin(8))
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
                        ui.strong(self.i18n.t("nav.title"));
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
                        } else if self.machine.is_running
                            && ui.available_width() > 87.
                            && ui
                                .button(
                                    RichText::new(self.i18n.t("nav.play"))
                                        .family(egui::FontFamily::Name("titre".into()))
                                        .color(ENCRE)
                                        .color(VIOLET),
                                )
                                .clicked()
                        {
                            self.mode = Mode::Jeu;
                        }
                    });
                });
                ui.add_space(7.);
                if let Some(msg) = self.espace.erreur.clone() {
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("×").clicked() {
                            self.espace.erreur = None;
                        }
                        ui.colored_label(Color32::from_rgb(158, 45, 63), msg);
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
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .id_salt(("pages", o as u8))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        match o {
                            Accueil => self.accueil(ui),
                            Console => self.preferences(ui),
                            Sauvegardes => self.parties(ui),
                            Personnalisation => self.atelier(ui, ctx),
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
    p.rect_filled(r, 22, Color32::from_rgb(220, 244, 246));
    let pt = |x, y| r.min + vec2(r.width() * x, r.height() * y);
    for (x, y, rayon) in [(0.56, 0.27, 12.), (0.94, 0.47, 14.), (0.41, 0.8, 9.)] {
        let c = pt(x, y);
        for (dx, dy, k) in [(-1., 0., 0.88), (0., -0.42, 1.15), (1., 0., 0.8)] {
            p.circle_filled(
                c + vec2(dx, dy) * rayon,
                k * rayon,
                Color32::from_white_alpha(210),
            );
        }
    }
    for (x, y, z) in [
        (0.51, 0.51, 7.),
        (0.92, 0.17, 8.),
        (0.6, 0.1, 4.),
        (0.88, 0.7, 5.),
        (0.46, 0.32, 4.),
    ] {
        etoile(&p, pt(x, y), z, Color32::from_rgb(247, 173, 77));
    }
    for (x, y, k, col) in [
        (0.64, 1.08, 0.23, Color32::from_rgb(170, 226, 209)),
        (0.814, 1.14, 0.18, Color32::from_rgb(135, 207, 189)),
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
        etoile(&p, pt(x, y), 4., BLANC);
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
        .rect_filled(r, 15, if actif { PALE } else { BLANC });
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
            Stroke::new(1.8f32, BLANC),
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
            self.load_firmware(sauvegarde::adopter_firmware(&p));
            self.espace.actualiser();
            if self.machine.empreinte.is_none() {
                self.espace.erreur = self.status_msg.clone();
            }
        }
    }
    fn apercu_console(&mut self, ui: &mut Ui, zone: Rect) {
        if zone.width() < 8. || zone.height() < 8. {
            return;
        }
        if self.machine.empreinte.is_none() && self.art.choix.is_none() {
            vignette(ui, zone, self.shell_color, false);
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
        let (r, _) =
            ui.allocate_exact_size(vec2(w, if petit { 394. } else { 273. }), Sense::hover());
        ciel(ui, r);
        let img = if petit {
            Rect::from_center_size(r.center_top() + vec2(0., 88.), vec2(168., 166.))
        } else {
            Rect::from_center_size(
                r.min + vec2(w * 0.747, r.height() / 2.),
                vec2(w * 0.44, 242.),
            )
        };
        let contenu = if petit {
            Rect::from_min_max(r.min + vec2(17., 174.), r.max - vec2(14., 9.))
        } else {
            Rect::from_min_max(r.min + vec2(26., 30.), r.min + vec2(w * 0.52, 254.))
        };
        self.apercu_console(ui, img);
        let mut u = ui.new_child(egui::UiBuilder::new().max_rect(contenu));
        let label = if pret {
            edition(Path::new(&self.load_path_input)).0
        } else {
            self.i18n.t("home.welcome")
        };
        u.label(
            RichText::new(self.i18n.t(if pret { "home.banner" } else { "home.start" }))
                .color(SOMBRE)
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
            u.label(self.i18n.t("home.wait"));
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
        let chemins = self.espace.liste.clone();
        if chemins.is_empty() {
            carte(ui, |ui| {
                titre(ui, self.i18n.t("home.empty"));
                info(ui, self.i18n.t("home.desc"));
            });
        } else {
            let (n, cw) = colonnes(ui, 142., 4);
            for row in chemins.chunks(n) {
                ui.horizontal(|ui| {
                    for p in row {
                        let courant = self.load_path_input == p.to_string_lossy();
                        let (label, palette, lab) = edition(p);
                        let (r, rep) = tuile(ui, cw, 151., courant, &label);
                        let image =
                            Rect::from_center_size(r.center() - vec2(0., 21.), vec2(86., 88.));
                        if courant && self.art.choix.is_some() && !lab {
                            ui.painter().image(
                                self.art.choix.as_ref().unwrap().1.id(),
                                image,
                                Rect::from_min_max(egui::Pos2::ZERO, pos2(1., 1.)),
                                BLANC,
                            );
                        } else {
                            vignette(
                                ui,
                                image,
                                if courant { self.shell_color } else { palette },
                                lab,
                            );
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
        if let Some(dir) = self.dossier_du_papier() {
            self.fond.ecrire(&dir);
            self.retenir_la_partie();
        }
    }
    fn atelier(&mut self, ui: &mut Ui, ctx: &Context) {
        let large = ui.available_width() > 635.;
        let apercu = |app: &mut Self, u: &mut Ui| {
            let taille = u.available_width();
            let (r, _) = u.allocate_exact_size(
                vec2(taille, if large { 326. } else { 210. }),
                Sense::hover(),
            );
            ciel(u, r);
            app.apercu_console(u, r.shrink(10.));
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
            for (id, key) in ["look.base", "look.art", "look.details"].iter().enumerate() {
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
                                self.fond.illustration.clear();
                                self.art.choix = None;
                                self.fond.corps_couleur = None;
                                self.fond.bouton_couleur = None;
                                self.fond.molette_couleur = None;
                                self.fond.chapeau_couleur = None;
                                self.fond.motif_couleur = None;
                                self.fond.bordure_couleur = None;
                                self.retenir_style();
                            }
                        }
                    });
                }
                info(ui, self.i18n.t("look.note"));
            }
            1 if self.machine.periph.display.my_lab => info(ui, self.i18n.t("look.mylab")),
            1 => {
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
                            } else {
                                self.espace.erreur = Some(self.i18n.t("look.missing"));
                            }
                        }
                    }
                    if ui.button(self.i18n.t("home.refresh")).clicked() {
                        self.art.relire();
                    }
                });
                let (n, w) = colonnes(ui, 106., 3);
                for range in self.art.images.clone().chunks(n) {
                    ui.horizontal(|ui| {
                        for path in range {
                            let nom = path.file_name().unwrap_or_default().to_string_lossy();
                            let label = path.file_stem().unwrap_or_default().to_string_lossy();
                            let label = label.strip_prefix("Katubug - ").unwrap_or(&label);
                            let (r, rep) = tuile(ui, w, 113., nom == self.fond.illustration, label);
                            if !self.art.miniatures.contains_key(path) {
                                if let Some(t) = illustrations::texture(ctx, path, 180) {
                                    self.art.miniatures.insert(path.clone(), t);
                                }
                            }
                            if let Some(t) = self.art.miniatures.get(path) {
                                ui.painter().image(
                                    t.id(),
                                    Rect::from_center_size(
                                        r.center() - vec2(0., 13.),
                                        vec2(80., 77.),
                                    ),
                                    Rect::from_min_max(egui::Pos2::ZERO, pos2(1., 1.)),
                                    BLANC,
                                );
                            }
                            ui.painter().text(
                                r.center() + vec2(0., 38.),
                                Align2::CENTER_CENTER,
                                court(label, (w / 8.) as usize),
                                FontId::proportional(14.),
                                ENCRE,
                            );
                            if rep.on_hover_text(&*nom).clicked() {
                                if self.art.charger(ctx, &nom) {
                                    self.fond.illustration = nom.to_string();
                                    self.retenir_style();
                                } else {
                                    self.espace.erreur = Some(self.i18n.t("look.missing"));
                                }
                            }
                        }
                    });
                }
            }
            _ => {
                if self.art.choix.is_none() {
                    carte(ui, |ui| self.couches(ui, ctx));
                } else if ui.button(self.i18n.t("look.back")).clicked() {
                    self.fond.illustration.clear();
                    self.art.choix = None;
                    self.retenir_style();
                }
            }
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button(self.i18n.t("look.reset")).clicked() {
                self.shell_color = ShellColor::pour_edition(self.machine.edition);
                self.art.choix = None;
                self.fond = Default::default();
                self.retenir_style();
                self.recomposer_les_papiers(ctx);
            }
            if let Some((c, h)) = &self.espace.avant {
                if ui.button(self.i18n.t("look.undo")).clicked() {
                    self.shell_color = *c;
                    self.fond = h.clone();
                    self.art.charger(ctx, &self.fond.illustration);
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
            info(ui, self.i18n.t("prefs.time"));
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
    fn outils(&mut self, ui: &mut Ui) {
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
