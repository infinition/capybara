use super::*;
impl TamagotchiApp {
    pub(super) fn serveur(&mut self, ui: &mut egui::Ui) {
        match self.port_web {
            Some(port) => {
                ui.horizontal(|ui| {
                    let adresse = format!("http://127.0.0.1:{}/", port);
                    ui.hyperlink_to(
                        egui::RichText::new(&adresse)
                            .small()
                            .color(egui::Color32::from_rgb(140, 220, 160)),
                        &adresse,
                    );
                    if ui
                        .small_button(self.i18n.choisir("Arreter", "Stop"))
                        .clicked()
                    {
                        if let Some(temoin) = self.serveur_actif.take() {
                            temoin.store(false, std::sync::atomic::Ordering::Relaxed);
                        }
                        self.port_web = None;
                    }
                });
            }
            None => {
                // Eteint par defaut : il ne sert qu'a suivre
                // l'emulation depuis un navigateur, et il coute
                // une copie d'ecran a chaque image.
                if ui
                    .button(
                        self.i18n
                            .choisir("Demarrer le serveur local", "Start local server"),
                    )
                    .clicked()
                {
                    match crate::web::demarrer(
                        std::sync::Arc::clone(&self.partage),
                        if self.machine_profile.is_some() {
                            0
                        } else {
                            7340
                        },
                    ) {
                        Ok((port, temoin)) => {
                            self.port_web = Some(port);
                            self.serveur_actif = Some(temoin);
                            self.publier();
                        }
                        Err(e) => {
                            self.status_msg = Some(format!(
                                "{} : {}",
                                self.i18n.choisir("Serveur local", "Local server"),
                                e
                            ));
                        }
                    }
                }
                ui.label(
                                    egui::RichText::new(
                                        self.i18n.choisir(
                                            "Suivi dans le navigateur, eteint. Une fois allume, il le reste jusqu'a la fermeture.",
                                            "Browser remote is off. Once started, it stays active until the application closes.",
                                        ),
                                    )
                                    .small(),
                                );
            }
        }
    }
    pub(super) fn diagnostic_avance(&mut self, ui: &mut egui::Ui) {
        if self.onglet == Onglet::Uart {
            ConsolePanel::render(
                ui,
                &mut self.machine.periph.uart,
                &mut self.uart_bridge,
                self.machine.trace_refus.as_ref(),
                &self.i18n,
            );
            return;
        }

        // Le diagnostic sert a rapporter un blocage : sa place est
        // avec les registres et la memoire, pas avec les commandes
        // de jeu. L'inspecteur de flash le suit, pour la meme
        // raison.
        if self.onglet == Onglet::Inspection {
            ui.group(|ui| {
                if ui
                    .button(self.i18n.choisir("Inspecteur Flash", "Flash inspector"))
                    .clicked()
                {
                    self.active_modal = ActiveModal::FlashInspector;
                }
                let rapport = self.diagnostic();
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(self.i18n.choisir("Diagnostic", "Diagnostic")).strong(),
                    );
                    if ui.button(self.i18n.choisir("Copier", "Copy")).clicked() {
                        ui.output_mut(|o| o.copied_text = rapport.clone());
                        self.status_msg = Some(
                            self.i18n
                                .choisir(
                                    "Diagnostic copie dans le presse-papiers.",
                                    "Diagnostic copied to the clipboard.",
                                )
                                .to_string(),
                        );
                    }
                });
                egui::ScrollArea::vertical()
                    .max_height(170.0)
                    .id_salt("diagnostic")
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(egui::RichText::new(&rapport).monospace().small())
                                .wrap(),
                        );
                    });
            });
        } // fin du diagnostic, onglet Inspection

        // Les panneaux qui suivent, registres, memoire et
        // desassemblage, coutent plus cher a dessiner que
        // l'emulation n'en gagne a tourner. Leur onglet suffit a ne
        // les payer que quand on les regarde, et le debit affiche
        // dit tout de suite ce qu'ils prennent.
        if self.onglet != Onglet::Inspection {
            return;
        }

        // CPU Registers Inspector
        CpuPanel::render(
            ui,
            &self.machine.cpu.regs,
            self.machine.cpu.cycles,
            self.machine.is_running,
            &self.i18n,
        );

        ui.separator();

        // Disassembly Stream
        let instructions = self.machine.get_disassembly_at(self.disasm_view_addr, 12);
        let current_pc = self.machine.cpu.regs.pc;
        let is_running_ref = &mut self.machine.is_running;
        let view_addr_ref = &mut self.disasm_view_addr;

        let mut step_requested = false;
        let mut reset_requested = false;
        let mut new_pc_target = None;
        DisasmPanel::render(
            ui,
            &instructions,
            current_pc,
            is_running_ref,
            view_addr_ref,
            || {
                step_requested = true;
            },
            || {
                reset_requested = true;
            },
            |target| {
                new_pc_target = Some(target);
            },
            &self.i18n,
        );

        if let Some(target) = new_pc_target {
            self.machine.cpu.regs.pc = target & !1;
            self.disasm_view_addr = target & !1;
        }
        if step_requested {
            self.machine.step();
            self.disasm_view_addr = self.machine.cpu.regs.pc;
        }
        if reset_requested {
            self.machine.reset();
            self.invalider_session();
            self.disasm_view_addr = self.machine.cpu.regs.pc;
        }

        ui.separator();

        // Hex Memory Viewer
        MemoryPanel::render(
            ui,
            &mut self.machine.bus,
            &mut self.machine.periph,
            &self.machine.cpu.nvic,
            &mut self.hex_base_addr,
            &self.i18n,
        );
    }
}
