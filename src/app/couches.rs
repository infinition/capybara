use super::*;
impl TamagotchiApp {
    pub(super) fn couches(&mut self, ui: &mut egui::Ui, ctx: &Context) {
        let Some(dossier) = self.dossier_du_papier() else {
            ui.label(self.i18n.t("look.trial"));
            return;
        };
        let mut change = false;
        let mut recomposer = false;
        egui::CollapsingHeader::new(egui::RichText::new(self.i18n.t("look.images")).strong()).show(ui,|ui|{
// --- le fond de coque
        ui.label(egui::RichText::new(self.i18n.choisir("Fond de la coque", "Shell background")).strong());
        ui.horizontal_wrapped(|ui| {
            if ui
                .button(self.i18n.choisir("Image...", "Image..."))
                .on_hover_text(self.i18n.choisir("Couvre l'oeuf entier, derriere tout le reste", "Covers the whole egg behind every other layer"))
                .clicked()
            {
                if let Some(chemin) = choisir_une_image(&self.i18n) {
                    match crate::gui::fond::adopter_image(&chemin, &dossier, "coque") {
                        Ok(nom) => {
                            self.fond.coque_fichier = nom;
                            self.fond.coque_cadrage = Default::default();
                            change = true;
                            recomposer = true;
                        }
                        Err(e) => self.status_msg = Some(format!(
                            "{} : {}",
                            self.i18n.choisir("Image refusee", "Image rejected"),
                            e
                        )),
                    }
                }
            }
            if !self.fond.coque_fichier.is_empty() && ui.button(self.i18n.choisir("Retirer", "Remove")).clicked() {
                self.fond.retirer_le_fond(&dossier);
                recomposer = true;
            }
        });
        if !self.fond.coque_fichier.is_empty() {
            let (c, r) = cadrage_reglable(ui, &mut self.fond.coque_cadrage, self.i18n.choisir("fond", "background"), &self.i18n);
            change |= c;
            recomposer |= r;
            change |= ui
                .checkbox(&mut self.fond.inclut_le_chapeau, self.i18n.choisir("monte jusque sur le chapeau", "extends over the cap"))
                .changed();
        }

        ui.separator();

        // --- le papier autour de l'ecran
        ui.label(egui::RichText::new(self.i18n.choisir("Autour de l'ecran", "Around the screen")).strong());
        ui.horizontal_wrapped(|ui| {
            if ui
                .button(self.i18n.choisir("Image...", "Image..."))
                .on_hover_text(
                    self.i18n.choisir(
                        "L'image se glisse sous la fenetre transparente, comme le papier imprime de la vraie console.",
                        "The image slides under the transparent window, like the printed paper of the real console.",
                    ),
                )
                .clicked()
            {
                if let Some(chemin) = choisir_une_image(&self.i18n) {
                    match crate::gui::fond::adopter_image(&chemin, &dossier, "fond") {
                        Ok(nom) => {
                            self.fond.fichier = nom;
                            self.fond.papier = Default::default();
                            change = true;
                            recomposer = true;
                        }
                        Err(e) => self.status_msg = Some(format!(
                            "{} : {}",
                            self.i18n.choisir("Image refusee", "Image rejected"),
                            e
                        )),
                    }
                }
            }
            if !self.fond.fichier.is_empty() && ui.button(self.i18n.choisir("Retirer", "Remove")).clicked() {
                self.fond.retirer_le_papier(&dossier);
                recomposer = true;
            }
        });
        if !self.fond.fichier.is_empty() {
            let (c, r) = cadrage_reglable(ui, &mut self.fond.papier, self.i18n.choisir("papier", "paper"), &self.i18n);
            change |= c;
            recomposer |= r;
            let op_c = ui
                .add(
                    egui::Slider::new(&mut self.fond.papier_opacite, 0.0..=1.0)
                        .text(self.i18n.t("look.faceplate_opacity"))
                        .custom_formatter(|v, _| format!("{:.0}%", v * 100.0)),
                )
                .changed();
            let br_c = ui
                .add(
                    egui::Slider::new(&mut self.fond.papier_brillance, 0.0..=1.0)
                        .text(self.i18n.t("look.faceplate_gloss"))
                        .custom_formatter(|v, _| format!("{:.0}%", v * 100.0)),
                )
                .changed();
            if op_c || br_c {
                change = true;
                recomposer = true;
            }
        }

        // --- le masque, qui decoupe ce papier la
        ui.horizontal_wrapped(|ui| {
            if ui
                .button(self.i18n.choisir("Masque...", "Mask..."))
                .on_hover_text(
                    self.i18n.choisir(
                        "Decoupe l'image autour de l'ecran. Noir et blanc : le noir laisse voir l'image, le blanc la cache, et ce qui est hors de l'image est cache aussi.",
                        "Cuts the image around the screen. Black and white: black shows the image, white hides it, and anything outside the mask is hidden too.",
                    ),
                )
                .clicked()
            {
                if let Some(chemin) = choisir_une_image(&self.i18n) {
                    match crate::gui::fond::adopter_image(&chemin, &dossier, "masque") {
                        Ok(nom) => {
                            self.fond.masque = nom;
                            self.fond.masque_cadrage = Default::default();
                            change = true;
                            recomposer = true;
                        }
                        Err(e) => self.status_msg = Some(format!(
                            "{} : {}",
                            self.i18n.choisir("Image refusee", "Image rejected"),
                            e
                        )),
                    }
                }
            }
            if !self.fond.masque.is_empty() && ui.button(self.i18n.choisir("Retirer", "Remove")).clicked() {
                self.fond.retirer_le_masque(&dossier);
                recomposer = true;
            }
        });
        if !self.fond.masque.is_empty() {
            let (c, r) = cadrage_reglable(ui, &mut self.fond.masque_cadrage, self.i18n.choisir("masque", "mask"), &self.i18n);
            change |= c;
            recomposer |= r;
        }

        // La fenetre elle meme, taille et position, independamment de l'ecran.
        change |= ui
            .add(egui::Slider::new(&mut self.fond.fenetre_taille, 0.3..=2.2).text(self.i18n.choisir("taille", "size")).fixed_decimals(3).step_by(0.001))
            .changed();
        change |= ui
            .add(egui::Slider::new(&mut self.fond.fenetre_dy, -0.4..=0.4).text(self.i18n.choisir("haut / bas", "up / down")).fixed_decimals(3).step_by(0.001))
            .changed();
        change |= ui
            .add(
                egui::Slider::new(&mut self.fond.fenetre_rotation, -180.0..=180.0)
                    .text(self.i18n.choisir("rotation du calque", "layer rotation"))
                    .fixed_decimals(2)
                    .step_by(0.1),
            )
            .changed();
        change |= ui
            .checkbox(&mut self.fond.fenetre_deborde, self.i18n.choisir("peut deborder de la coque", "may extend beyond the shell"))
            .changed();
        if ui.button(self.i18n.choisir("Fenetre d'origine", "Original window")).clicked() {
            self.fond.fenetre_taille = 1.0;
            self.fond.fenetre_dy = 0.0;
            change = true;
        }

        ui.separator();


});
        egui::CollapsingHeader::new(egui::RichText::new(self.i18n.t("look.label")).strong()).show(
            ui,
            |ui| {
                // --- le chapeau, quand il n'est pas couvert par le papier general
                if !(!self.fond.coque_fichier.is_empty() && self.fond.inclut_le_chapeau) {
                    ui.label(egui::RichText::new(self.i18n.choisir("Chapeau", "Cap")).strong());
                    ui.horizontal_wrapped(|ui| {
                        let mut teinte = self.fond.chapeau_couleur.is_some();
                        if ui
                            .checkbox(&mut teinte, self.i18n.choisir("couleur", "color"))
                            .changed()
                        {
                            self.fond.chapeau_couleur = if teinte {
                                let c = self.shell_color.couleurs().calotte;
                                Some([c.r(), c.g(), c.b()])
                            } else {
                                None
                            };
                            change = true;
                        }
                        if let Some(rvb) = &mut self.fond.chapeau_couleur {
                            change |= ui.color_edit_button_srgb(rvb).changed();
                        } else {
                            ui.label(
                                egui::RichText::new(
                                    self.i18n.choisir("celle de la coque", "shell default"),
                                )
                                .small(),
                            );
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .button(self.i18n.choisir("Image du chapeau...", "Cap image..."))
                            .clicked()
                        {
                            if let Some(chemin) = choisir_une_image(&self.i18n) {
                                match crate::gui::fond::adopter_image(&chemin, &dossier, "chapeau")
                                {
                                    Ok(nom) => {
                                        self.fond.chapeau_fichier = nom;
                                        self.fond.chapeau_cadrage = Default::default();
                                        change = true;
                                        recomposer = true;
                                    }
                                    Err(e) => {
                                        self.status_msg = Some(format!(
                                            "{} : {}",
                                            self.i18n.choisir("Image refusee", "Image rejected"),
                                            e
                                        ))
                                    }
                                }
                            }
                        }
                        if !self.fond.chapeau_fichier.is_empty()
                            && ui.button(self.i18n.choisir("Retirer", "Remove")).clicked()
                        {
                            self.fond.retirer_le_chapeau(&dossier);
                            recomposer = true;
                        }
                    });
                    if !self.fond.chapeau_fichier.is_empty() {
                        let (c, r) = cadrage_reglable(
                            ui,
                            &mut self.fond.chapeau_cadrage,
                            self.i18n.choisir("chapeau", "cap"),
                            &self.i18n,
                        );
                        change |= c;
                        recomposer |= r;
                    }
                    ui.separator();
                }

                // --- le mot imprime au dessus de l'ecran
                change |= ui
                    .checkbox(
                        &mut self.fond.titre_visible,
                        self.i18n.choisir("Mot imprime", "Printed title"),
                    )
                    .changed();
                if self.fond.titre_visible {
                    change |= ui
                        .add(
                            egui::TextEdit::singleline(&mut self.fond.titre)
                                .hint_text("CAPYBARA")
                                .desired_width(180.0),
                        )
                        .changed();
                    change |= ui
                        .add(
                            egui::Slider::new(&mut self.fond.titre_taille, 0.3..=3.0)
                                .text(self.i18n.choisir("taille", "size"))
                                .fixed_decimals(3)
                                .step_by(0.001),
                        )
                        .changed();
                    change |= ui
                        .add(
                            egui::Slider::new(&mut self.fond.titre_dy, -0.6..=0.6)
                                .text(self.i18n.choisir("haut / bas", "up / down"))
                                .fixed_decimals(3)
                                .step_by(0.001),
                        )
                        .changed();
                    ui.horizontal_wrapped(|ui| {
                        let mut choisie = self.fond.titre_couleur.is_some();
                        if ui
                            .checkbox(&mut choisie, self.i18n.choisir("couleur", "color"))
                            .changed()
                        {
                            self.fond.titre_couleur = if choisie {
                                let a = self.shell_color.couleurs().accent;
                                Some([a.r(), a.g(), a.b()])
                            } else {
                                None
                            };
                            change = true;
                        }
                        if let Some(rvb) = &mut self.fond.titre_couleur {
                            change |= ui.color_edit_button_srgb(rvb).changed();
                        } else {
                            ui.label(
                                egui::RichText::new(
                                    self.i18n.choisir("celle de la coque", "shell default"),
                                )
                                .small(),
                            );
                        }
                        change |= ui
                            .add(
                                egui::DragValue::new(&mut self.fond.titre_opacite)
                                    .speed(0.005)
                                    .range(0.0..=1.0)
                                    .fixed_decimals(2),
                            )
                            .on_hover_text(self.i18n.choisir("opacite", "opacity"))
                            .changed();
                    });
                }

                ui.separator();
            },
        );
        egui::CollapsingHeader::new(egui::RichText::new(self.i18n.t("look.screen")).strong()).show(
            ui,
            |ui| {
                // --- la vitre autour de la dalle
                change |= ui
                    .checkbox(
                        &mut self.fond.vitre_visible,
                        self.i18n
                            .choisir("Vitre autour de l'ecran", "Glass around the screen"),
                    )
                    .changed();
                if self.fond.vitre_visible {
                    change |= ui
                        .add(
                            egui::Slider::new(&mut self.fond.vitre_epaisseur, 0.0..=0.10)
                                .text(self.i18n.choisir("epaisseur", "thickness"))
                                .fixed_decimals(4)
                                .step_by(0.0002),
                        )
                        .changed();
                    change |= ui
                        .color_edit_button_srgb(&mut self.fond.vitre_couleur)
                        .changed();
                } else {
                    ui.label(
                        egui::RichText::new(self.i18n.choisir(
                            "Sans vitre, c'est la dalle qui prend l'arrondi.",
                            "Without glass, the display itself gets rounded corners.",
                        ))
                        .small()
                        .color(egui::Color32::GRAY),
                    );
                }

                ui.separator();

                // --- la dalle
                ui.label(egui::RichText::new(self.i18n.choisir("Ecran", "Screen")).strong());
                change |= ui
                    .add(
                        egui::Slider::new(&mut self.fond.ecran_taille, 0.3..=2.0)
                            .text(self.i18n.choisir("taille", "size"))
                            .fixed_decimals(3)
                            .step_by(0.001),
                    )
                    .changed();
                change |= ui
                    .add(
                        egui::Slider::new(&mut self.fond.ecran_dy, -0.4..=0.4)
                            .text(self.i18n.choisir("haut / bas", "up / down"))
                            .fixed_decimals(3)
                            .step_by(0.001),
                    )
                    .changed();
                if ui
                    .button(self.i18n.choisir("Ecran d'origine", "Original screen"))
                    .clicked()
                {
                    self.fond.ecran_taille = 1.0;
                    self.fond.ecran_dy = 0.0;
                    change = true;
                }

                ui.separator();

                // --- les trois boutons
                ui.label(egui::RichText::new(self.i18n.choisir("Boutons", "Buttons")).strong());
                change |= ui
                    .add(
                        egui::Slider::new(&mut self.fond.boutons_dy, -0.4..=0.4)
                            .text(self.i18n.choisir("haut / bas", "up / down"))
                            .fixed_decimals(3)
                            .step_by(0.001),
                    )
                    .changed();
                change |= ui
                    .add(
                        egui::Slider::new(&mut self.fond.boutons_ecart, 0.2..=2.5)
                            .text(self.i18n.choisir("ecartement", "spacing"))
                            .fixed_decimals(3)
                            .step_by(0.001),
                    )
                    .changed();
                change |= ui
                    .add(
                        egui::Slider::new(&mut self.fond.boutons_taille, 0.3..=2.5)
                            .text(self.i18n.choisir("taille", "size"))
                            .fixed_decimals(3)
                            .step_by(0.001),
                    )
                    .changed();

                ui.separator();
            },
        );
        egui::CollapsingHeader::new(egui::RichText::new(self.i18n.t("look.depth")).strong()).show(ui,|ui|{
// --- le relief et les ombres
        ui.label(egui::RichText::new(self.i18n.choisir("Relief", "Depth")).strong());
        change |= ui
            .add(
                egui::Slider::new(&mut self.fond.relief_coque, -1.0..=1.0)
                    .text(self.i18n.choisir("relief de la coque", "shell depth"))
                    .fixed_decimals(3)
                    .step_by(0.001),
            )
            .on_hover_text(self.i18n.choisir(
                "Degrade et reflet, comme sur un plastique bombe. En negatif, la lumiere vient d'en bas.",
                "Gradient and highlight, like curved plastic. Negative lights it from below.",
            ))
            .changed();
        change |= ui
            .add(
                egui::Slider::new(&mut self.fond.ombre_fenetre, -0.25..=0.25)
                    .text(self.i18n.choisir("ombre du calque", "layer shadow"))
                    .fixed_decimals(3)
                    .step_by(0.001),
            )
            .changed();
        change |= ui
            .add(
                egui::Slider::new(&mut self.fond.ombre_ecran, -0.25..=0.25)
                    .text(self.i18n.choisir("ombre de l'ecran", "screen shadow"))
                    .fixed_decimals(3)
                    .step_by(0.001),
            )
            .changed();

        ui.separator();

        // --- les couleurs de la coque et des commandes
        ui.label(egui::RichText::new(self.i18n.choisir("Couleurs", "Colors")).strong());
        for (etiquette, defaut, champ) in [
            (self.i18n.choisir("corps", "body"), self.shell_color.couleurs().corps, 0usize),
            (self.i18n.choisir("autour de l'ecran", "around screen"), self.shell_color.couleurs().motif, 1),
            (self.i18n.choisir("traits", "outlines"), self.shell_color.couleurs().ombre, 2),
            (self.i18n.choisir("boutons", "buttons"), self.shell_color.couleurs().bouton, 3),
            (self.i18n.choisir("molette", "wheel"), self.shell_color.couleurs().accent, 4),
        ] {
            ui.horizontal_wrapped(|ui| {
                let actuel = match champ {
                    0 => &mut self.fond.corps_couleur,
                    1 => &mut self.fond.motif_couleur,
                    2 => &mut self.fond.bordure_couleur,
                    3 => &mut self.fond.bouton_couleur,
                    _ => &mut self.fond.molette_couleur,
                };
                let mut choisie = actuel.is_some();
                if ui.checkbox(&mut choisie, etiquette).changed() {
                    *actuel = if choisie {
                        Some([defaut.r(), defaut.g(), defaut.b()])
                    } else {
                        None
                    };
                    change = true;
                }
                if let Some(rvb) = actuel {
                    change |= ui.color_edit_button_srgb(rvb).changed();
                } else {
                    ui.label(egui::RichText::new(self.i18n.choisir("celle de la coque", "shell default")).small());
                }
                // L'opacite vit a part de la couleur : une piece qui suit
                // l'edition peut quand meme devenir translucide.
                let opacite = match champ {
                    0 => &mut self.fond.corps_opacite,
                    1 => &mut self.fond.motif_opacite,
                    2 => &mut self.fond.bordure_opacite,
                    3 => &mut self.fond.bouton_opacite,
                    _ => &mut self.fond.molette_opacite,
                };
                change |= ui
                    .add(
                        egui::DragValue::new(opacite)
                            .speed(0.005)
                            .range(0.0..=1.0)
                            .fixed_decimals(2),
                    )
                    .on_hover_text(self.i18n.choisir("opacite", "opacity"))
                    .changed();
            });
        }

        ui.separator();

});
        if change || recomposer {
            self.fond.modele = self.shell_color.nom().into();
            self.fond.ecrire(&dossier);
            if !self.load_path_input.is_empty() {
                self.espace.styles.insert(
                    std::path::PathBuf::from(&self.load_path_input),
                    self.fond.clone(),
                );
            }
        }
        if recomposer {
            self.recomposer_les_papiers(ctx);
        }
    }

    /// Personnalisation disponible lorsqu'une coque illustree PNG est active :
    /// remplacement de la faceplate + telechargement du gabarit PNG exact,
    /// reglages du titre imprime, et retour vers les coques classiques.
    pub(super) fn couches_illustration(&mut self, ui: &mut egui::Ui, ctx: &Context) {
        let dossier = self.dossier_du_papier();
        let a_faceplate = self
            .art
            .choix
            .as_ref()
            .and_then(|(_, ill)| ill.animee.as_ref())
            .is_some_and(|a| a.faceplate.is_some());
        let gabarit_faceplate = self
            .art
            .choix
            .as_ref()
            .and_then(|(_, ill)| ill.animee.as_ref())
            .and_then(|a| a.faceplate_gabarit.clone());
        let couleur_titre_defaut = self
            .art
            .choix
            .as_ref()
            .and_then(|(_, ill)| ill.animee.as_ref())
            .map(|a| a.couleur_titre)
            .unwrap_or_else(|| self.shell_color.couleurs().accent);

        let mut change = false;
        let mut recomposer = false;

        if a_faceplate {
            ui.label(egui::RichText::new(self.i18n.t("look.faceplate")).strong());
            ui.label(
                egui::RichText::new(self.i18n.t("look.faceplate_hint"))
                    .small()
                    .color(egui::Color32::from_gray(155)),
            );
            ui.horizontal_wrapped(|ui| {
                if let Some(ref dir) = dossier {
                    if ui.button(self.i18n.t("look.faceplate_import")).clicked() {
                        if let Some(chemin) = choisir_une_image(&self.i18n) {
                            match crate::gui::fond::adopter_image(&chemin, dir, "fond") {
                                Ok(nom) => {
                                    self.fond.fichier = nom;
                                    self.fond.papier = Default::default();
                                    change = true;
                                    recomposer = true;
                                }
                                Err(e) => {
                                    self.status_msg = Some(format!(
                                        "{} : {}",
                                        self.i18n.choisir("Image refusee", "Image rejected"),
                                        e
                                    ))
                                }
                            }
                        }
                    }
                    if !self.fond.fichier.is_empty()
                        && ui
                            .button(self.i18n.choisir("Retirer", "Remove"))
                            .clicked()
                    {
                        self.fond.retirer_le_papier(dir);
                        recomposer = true;
                    }
                }
                if let Some(ref gabarit) = gabarit_faceplate {
                    if ui.button(self.i18n.t("look.template_dl")).clicked() {
                        let nom_gabarit = if self.machine.periph.display.my_lab {
                            "capybara-mylab-faceplate-template.png"
                        } else {
                            "capybara-paradise-faceplate-template.png"
                        };
                        if let Some(dest) = rfd::FileDialog::new()
                            .set_file_name(nom_gabarit)
                            .add_filter("PNG", &["png"])
                            .save_file()
                        {
                            match gabarit.save(&dest) {
                                Ok(()) => {
                                    let p = dest.display().to_string();
                                    self.status_msg = Some(
                                        self.i18n.t_args("look.template_saved", &[("path", &p)]),
                                    );
                                }
                                Err(e) => {
                                    self.status_msg = Some(format!(
                                        "{} : {}",
                                        self.i18n.choisir("Export refuse", "Export failed"),
                                        e
                                    ));
                                }
                            }
                        }
                    }
                }
            });
            if !self.fond.fichier.is_empty() {
                let (c, r) = cadrage_reglable(
                    ui,
                    &mut self.fond.papier,
                    self.i18n.choisir("faceplate", "faceplate"),
                    &self.i18n,
                );
                change |= c;
                recomposer |= r;
                let op_c = ui
                    .add(
                        egui::Slider::new(&mut self.fond.papier_opacite, 0.0..=1.0)
                            .text(self.i18n.t("look.faceplate_opacity"))
                            .custom_formatter(|v, _| format!("{:.0}%", v * 100.0)),
                    )
                    .changed();
                let br_c = ui
                    .add(
                        egui::Slider::new(&mut self.fond.papier_brillance, 0.0..=1.0)
                            .text(self.i18n.t("look.faceplate_gloss"))
                            .custom_formatter(|v, _| format!("{:.0}%", v * 100.0)),
                    )
                    .changed();
                if op_c || br_c {
                    change = true;
                    recomposer = true;
                }
            }
            ui.separator();
        }

        // --- le mot imprime au dessus de l'ecran
        change |= ui
            .checkbox(
                &mut self.fond.titre_visible,
                self.i18n.choisir("Mot imprimé", "Printed title"),
            )
            .changed();
        if self.fond.titre_visible {
            change |= ui
                .add(
                    egui::TextEdit::singleline(&mut self.fond.titre)
                        .hint_text("CAPYBARA")
                        .desired_width(180.0),
                )
                .changed();
            change |= ui
                .add(
                    egui::Slider::new(&mut self.fond.titre_taille, 0.3..=3.0)
                        .text(self.i18n.choisir("taille", "size"))
                        .fixed_decimals(3)
                        .step_by(0.001),
                )
                .changed();
            change |= ui
                .add(
                    egui::Slider::new(&mut self.fond.titre_dy, -0.2..=0.2)
                        .text(self.i18n.choisir("haut / bas", "up / down"))
                        .fixed_decimals(3)
                        .step_by(0.001),
                )
                .changed();
            ui.horizontal_wrapped(|ui| {
                let mut choisie = self.fond.titre_couleur.is_some();
                if ui
                    .checkbox(&mut choisie, self.i18n.choisir("couleur", "color"))
                    .changed()
                {
                    self.fond.titre_couleur = if choisie {
                        Some([
                            couleur_titre_defaut.r(),
                            couleur_titre_defaut.g(),
                            couleur_titre_defaut.b(),
                        ])
                    } else {
                        None
                    };
                    change = true;
                }
                if let Some(rvb) = &mut self.fond.titre_couleur {
                    change |= ui.color_edit_button_srgb(rvb).changed();
                } else {
                    ui.label(
                        egui::RichText::new(
                            self.i18n.choisir("celle de la coque", "shell default"),
                        )
                        .small(),
                    );
                }
                change |= ui
                    .add(
                        egui::DragValue::new(&mut self.fond.titre_opacite)
                            .speed(0.005)
                            .range(0.0..=1.0)
                            .fixed_decimals(2),
                    )
                    .on_hover_text(self.i18n.choisir("opacite", "opacity"))
                    .changed();
            });
        }

        if dossier.is_none() {
            ui.add_space(4.0);
            ui.label(egui::RichText::new(self.i18n.t("look.trial")).small());
        }

        ui.separator();
        ui.label(
            egui::RichText::new(self.i18n.t("look.classic_hint"))
                .small()
                .color(egui::Color32::from_gray(155)),
        );
        if ui.button(self.i18n.t("look.back")).clicked() {
            self.fond.illustration = crate::gui::fond::ILLUSTRATION_CLASSIQUE.into();
            self.art.choix = None;
            change = true;
            recomposer = true;
        }

        if change || recomposer {
            self.fond.modele = self.shell_color.nom().into();
            if let Some(ref dir) = dossier {
                self.fond.ecrire(dir);
            }
            if !self.load_path_input.is_empty() {
                self.espace.styles.insert(
                    std::path::PathBuf::from(&self.load_path_input),
                    self.fond.clone(),
                );
            }
        }
        if recomposer {
            self.recomposer_les_papiers(ctx);
        }
    }
}
