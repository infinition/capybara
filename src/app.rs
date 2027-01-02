use eframe::egui;
use egui::{CentralPanel, Color32, Context, Key, SidePanel, TopBottomPanel};

// Le retour sonore de l'interface, clic de bouton et cran de molette, a ete
// retire : il se superposait aux tonalites du jeu et brouillait le seul son
// qui compte, celui que la console compose. `SoundEffect` reste dans
// `audio.rs` si le besoin revient, derriere un reglage.
use crate::audio::AudioEngine;
use crate::emulator::Machine;
use crate::gui::{ActiveModal, GuiWidgets, ShellColor};
use crate::hw_bridge::{FlashInspector, UartBridge};
use crate::i18n::{I18n, Language};
use crate::ui::{ConsolePanel, CpuPanel, DisasmPanel, LcdPanel, MemoryPanel};

/// Ouvre le choix d'une image.
fn choisir_une_image(i18n: &I18n) -> Option<std::path::PathBuf> {
    rfd::FileDialog::new()
        .add_filter("Image", &["png", "jpg", "jpeg", "bmp", "gif", "webp"])
        .set_title(i18n.choisir("Choisir une image", "Choose an image"))
        .pick_file()
}

/// Reglages de cadrage d'une image : zoom, decalage et rotation.
///
/// Rend deux temoins : le premier dit qu'il faut reecrire le fichier, le second
/// qu'il faut recuire la texture. Ce sont les memes ici, mais les separer evite
/// d'oublier l'un des deux ailleurs.
fn cadrage_reglable(
    ui: &mut egui::Ui,
    cadrage: &mut crate::gui::fond::Cadrage,
    quoi: &str,
    i18n: &I18n,
) -> (bool, bool) {
    let mut change = false;
    // Trois decimales et un pas fin : un curseur large de deux cents pixels
    // pour une course de trois ne permettait pas de poser une image au pixel
    // pres. La valeur reste saisissable au clavier, et les fleches la font
    // avancer d'un cran.
    change |= ui
        .add(
            egui::Slider::new(&mut cadrage.zoom, 0.1..=4.0)
                .text(i18n.choisir("zoom {layer}", "zoom {layer}").replace("{layer}", quoi))
                .fixed_decimals(3)
                .step_by(0.001),
        )
        .changed();
    change |= ui
        .add(
            egui::Slider::new(&mut cadrage.dx, -1.5..=1.5)
                .text(i18n.choisir("gauche / droite", "left / right"))
                .fixed_decimals(3)
                .step_by(0.001),
        )
        .changed();
    change |= ui
        .add(
            egui::Slider::new(&mut cadrage.dy, -1.5..=1.5)
                .text(i18n.choisir("haut / bas", "up / down"))
                .fixed_decimals(3)
                .step_by(0.001),
        )
        .changed();
    change |= ui
        .add(
            egui::Slider::new(&mut cadrage.rotation, -180.0..=180.0)
                .text(i18n.choisir("rotation", "rotation"))
                .fixed_decimals(2)
                .step_by(0.1),
        )
        .changed();
    let centrer = i18n.choisir("Recentrer le {layer}", "Center {layer}").replace("{layer}", quoi);
    if ui.button(centrer).clicked() {
        *cadrage = Default::default();
        change = true;
    }
    (change, change)
}

/// Rend un nom de partie utilisable comme nom de fichier.
///
/// Le nom saisi devient un fichier dans le dossier de la console : tout ce qui
/// designe un chemin ou fache le systeme est remplace par un tiret.
fn nettoyer_nom(brut: &str) -> String {
    brut.trim()
        .chars()
        .map(|c| match c {
            c if r#"/\:*?"<>|."#.contains(c) => '-',
            c if c.is_control() => '-',
            c => c,
        })
        .collect::<String>()
        .trim_matches('-')
        .to_string()
}

/// Ouvre un dossier dans l'explorateur du systeme.
///
/// Trois commandes selon la plateforme, aucune dependance de plus. Un echec
/// n'est pas signale : c'est un confort, pas une fonction.
fn open_dossier(chemin: &std::path::Path) -> std::io::Result<()> {
    #[cfg(target_os = "windows")]
    let commande = "explorer";
    #[cfg(target_os = "macos")]
    let commande = "open";
    #[cfg(all(unix, not(target_os = "macos")))]
    let commande = "xdg-open";
    std::process::Command::new(commande).arg(chemin).spawn().map(|_| ())
}

/// Onglet du panneau lateral.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Onglet {
    Accueil, Commandes, Outils,
    /// Chargement du dump, console du firmware, vitesse et diagnostic.
    Console,
    /// Connexion serie, captures et console UART.
    Uart,
    /// Points de reprise et emplacements de sauvegarde.
    Sauvegardes,
    /// Registres, memoire, desassemblage. Ces panneaux coutent plus cher a
    /// dessiner que l'emulation n'en gagne a tourner : les mettre dans leur
    /// propre onglet suffit a ne les payer que quand on les regarde.
    Inspection,
    /// Habillage de la coque.
    Personnalisation,
    /// Aides de gameplay : Gotchi Points, soins, resurrection, echange de champ.
    Bonus,
    /// Mode d'emploi, et liens du projet.
    Aide,
}

/// Ce que la fenetre montre.
///
/// L'inspection coute plus cher a dessiner que l'emulation n'en gagne a
/// tourner : desassembleur, registres, memoire et diagnostic sont refaits a
/// chaque image. En mode jeu rien de tout cela n'existe, et la fenetre se
/// reduit a la console elle meme, decoupee sur le bureau.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Ecran de depart : choisir un dump, un emplacement, puis jouer.
    Accueil,
    /// La console seule, sans cadre de fenetre, deplacable sur le bureau.
    Jeu,
    /// La fenetre complete, avec tous les panneaux.
    Inspection,
}

/// Ce que la fenetre de saisie du nom doit faire une fois validee.
///
/// Le meme champ de texte sert aux deux : nommer un emplacement pour y ranger
/// la partie en cours, ou nommer la partie qu'on veut recommencer.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ButDeLaSaisie {
    /// Attache l'etat en cours a un emplacement neuf.
    EnregistrerSous,
    /// Ouvre un emplacement neuf : la flash revient a l'image du dump et la
    /// console redemarre dessus.
    PartieNeuve,
    Renommer,
}

pub struct TamagotchiApp {
    veille: horloge::Veille,
    art: illustrations::Collection,
    espace: bureau::Espace,
    /// Ce que la fenetre montre.
    pub mode: Mode,
    /// Dernier mode applique a la fenetre, pour ne poser les commandes de
    /// viewport qu'au changement.
    mode_applique: Option<Mode>,
    last_window_position: Option<egui::Pos2>,
    pub machine: Machine,
    pub(crate) partenaire: Option<liaison::PartenaireActif>,
    pub uart_bridge: UartBridge,
    pub audio: AudioEngine,
    recorder: Option<crate::capture::Recorder>,
    capture_notice: Option<(String, std::time::Instant)>,
    screen_only: bool,
    screen_scale: u8,
    sd_notice: Option<String>,
    machine_profile: Option<String>,
    machines_open: bool,
    machines_previous_size: Option<egui::Vec2>,
    machine_name_input: String,
    peer_port_input: String,
    machine_notice: Option<String>,
    restoring_mode: Option<Mode>,
    pub i18n: I18n,
    pub shell_color: ShellColor,
    pub hex_base_addr: u32,
    pub last_frame_time: std::time::Instant,
    pub load_path_input: String,
    pub status_msg: Option<String>,
    pub flash_inspector: FlashInspector,
    pub active_modal: ActiveModal,
    pub disasm_view_addr: u32,
    /// Temps accorde a l'emulation a chaque image de l'interface.
    pub budget_ms: u64,
    /// Broches tenues basses tant que la commande dure. C'est ce qui porte
    /// l'appui long, celui qui ouvre le menu principal du jeu.
    pub maintenus: std::collections::HashSet<u32>,
    /// Broches tenues depuis le navigateur, qui annonce un debut et une fin
    /// plutot que de repeter son maintien a chaque image.
    pub tenus_distants: std::collections::HashSet<u32>,
    /// Broches en impulsion, avec le compte de pas ou elles remontent.
    ///
    /// La duree se compte en pas emules, pas en images : l'emulateur tourne a
    /// une fraction de la vitesse de la console, et un appui mesure en images
    /// durerait bien trop peu de temps a ses yeux.
    pub appuis: std::collections::HashMap<u32, u64>,
    /// Crans de molette en attente, joues sur les deux voies de l'encodeur en
    /// temps console pendant la tranche d'emulation.
    pub encodeur: crate::molette::Encodeur,
    /// Dossier ou enregistrer les sessions de jeu, pris dans
    /// CAPYBARA_ENREGISTRER. Voir `emulator::enregistrement`.
    dossier_enregistrement: Option<std::path::PathBuf>,
    /// La session en cours d'enregistrement.
    enregistreur: Option<crate::emulator::enregistrement::Enregistreur>,
    /// Texture de l'ecran, refaite seulement quand une trame arrive.
    pub ecran: Option<egui::TextureHandle>,
    /// Anneau d'instantanes automatiques, pour revenir avant un blocage.
    pub historique: crate::emulator::etat::Historique,
    /// Points de reprise horodates, ecrits sur le disque et propres au dump.
    pub reprises: crate::emulator::reprises::Journal,
    /// Onglet ouvert dans le panneau lateral.
    pub onglet: Onglet,
    /// Habillage de la console courante : papier, titre et vitre.
    pub fond: crate::gui::fond::Habillage,
    /// Texture du papier, papier et masque deja cuits ensemble.
    fond_texture: Option<egui::TextureHandle>,
    /// Texture du papier propre a la calotte.
    chapeau_texture: Option<egui::TextureHandle>,
    /// Texture du fond de coque.
    coque_texture: Option<egui::TextureHandle>,
    /// Nom en cours de saisie pour une nouvelle sauvegarde.
    ///
    /// `Some` tant que la fenetre de saisie est ouverte. Un menu contextuel ne
    /// peut pas porter de champ de texte utilisable : il se referme au premier
    /// clic ailleurs.
    saisie_sauvegarde: Option<String>,
    /// Ce que la fenetre de saisie fera du nom entre.
    but_de_la_saisie: ButDeLaSaisie,
    /// Emplacement dont la suppression attend une confirmation.
    suppression_demandee: Option<String>,
    /// Verification des mises a jour, a la demande.
    maj: crate::maj::Maj,
    /// Cle de la puce, telle qu'elle est saisie dans l'interface.
    saisie_cle: String,
    /// Instant du depart de la recherche, pour annoncer le temps restant.
    depart_recherche: std::time::Instant,
    /// Recherche de la cle en cours : avancement, arret, et son resultat.
    recherche_cle: Option<(
        std::sync::Arc<std::sync::atomic::AtomicU64>,
        std::sync::Arc<std::sync::atomic::AtomicBool>,
        std::sync::mpsc::Receiver<Option<u32>>,
    )>,
    /// Correspondance clavier, reglable et retenue.
    touches: crate::touches::Touches,
    /// Commande dont on attend la prochaine touche frappee.
    capture_touche: Option<crate::touches::Commande>,
    /// Ce que font les boutons de la souris sur l'ecran.
    souris: crate::touches::Souris,
    /// Fond du mode jeu decoupe sur le bureau.
    fond_transparent: bool,
    /// Moteur graphique retenu, et s'il sait composer la transparence. Sans
    /// cette ligne, un carre noir chez quelqu'un d'autre reste une devinette.
    moteur: String,
    /// Repli de Windows quand la carte refuse la transparence par pixel.
    couleur_cle_active: bool,
    couleur_cle: [u8; 3],
    /// Silhouette de la coque, en points, telle qu'elle vient d'etre dessinee,
    /// avec la roue qui deborde a droite.
    silhouette: (Vec<egui::Pos2>, egui::Rect),
    /// Menus et fenetres surgissantes ouverts, a ajouter a la decoupe.
    menus_ouverts: Vec<egui::Rect>,
    /// Decoupe deja posee sur la fenetre, pour ne pas la reposer a chaque image.
    #[cfg(target_os = "windows")]
    decoupe_posee: Option<(bool, u64)>,
    /// Le papier doit etre relu a la prochaine image.
    ///
    /// Il faut un contexte egui pour en faire une texture, et le chargement
    /// d'un dump peut arriver hors d'une image, au demarrage notamment.
    papier_a_relire: bool,
    /// Etat publie au serveur local et commandes qui en reviennent.
    pub partage: std::sync::Arc<std::sync::Mutex<crate::web::Partage>>,
    /// Port du serveur local, quand il a pu demarrer.
    pub port_web: Option<u16>,
    /// Temoin qui arrete le serveur local.
    serveur_actif: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    /// Taille de la fenetre du mode jeu, en fraction de sa taille de base.
    pub zoom_jeu: f32,
    /// Taille de la console dans la fenetre d'atelier, en fraction de base.
    pub zoom_bureau: f32,
    /// Afficher uniquement l'ecran dans la carte console de la fenetre d'atelier.
    pub ecran_bureau: bool,
    /// Mettre en pause apres une restauration de sauvegarde ou de point de reprise.
    pub pause_apres_reprise: bool,
    /// Synchroniser l'horloge avec le PC apres une restauration de point de reprise.
    pub sync_horloge_apres_reprise: bool,
    /// Maintien en vie automatique (auto-soin en direct en SRAM sur Paradise).
    pub maintien_auto: bool,
    /// Cache interne de la base SRAM du miroir de reglages Paradise.
    sram_miroir_base: Option<usize>,
    /// Horodatage du dernier passage du maintien en vie automatique.
    dernier_maintien: std::time::Instant,
    /// Fenetre du mode jeu maintenue au dessus des autres.
    pub toujours_devant: bool,
    /// Debit atteint, en pas par seconde. C'est le seul chiffre qui dit si
    /// l'interface etouffe l'emulation.
    pub debit: f64,
    /// Point de depart de la mesure de debit en cours.
    pub debit_depart: (u64, std::time::Instant),
    /// Temps passe hors emulation a la derniere image, en millisecondes.
    ///
    /// C'est ce que l'interface prend a l'emulation. Sans ce chiffre, on ne
    /// peut que supposer ou passe le temps.
    pub cout_ui: f64,
    /// Table des scenes du firmware charge, pour nommer la scene courante dans
    /// le diagnostic. Elle ne se cherche qu'une fois la fenetre XIP programmee :
    /// avant cela les pointeurs de noms ne se ramenent a aucun offset.
    pub table_scenes: Option<crate::emulator::scenes::TableScenes>,
    /// Emplacements de sauvegarde existants pour le dump charge.
    pub emplacements: Vec<String>,
    /// Emplacement suivi, vide quand la partie ne vit que le temps de la
    /// session.
    pub emplacement_choisi: String,
    /// Nom saisi pour creer un emplacement.
    pub nouvel_emplacement: String,
    /// Derniere recopie de la sauvegarde sur le disque. Le jeu ecrit sa flash
    /// souvent ; on espace les ecritures pour ne pas marteler le disque.
    pub derniere_ecriture: std::time::Instant,
    /// Animation purement visuelle, indépendante des broches de l'encodeur.
    mouvement: mouvement::Molette,
    /// Vitesse d'ecoulement du temps de la console, 1 pour le temps reel.
    ///
    /// Sans gouverneur, l'emulateur va aussi vite que la machine le permet, et
    /// la console vit plusieurs fois plus vite que la vraie. Elle pousse alors
    /// plus d'images que la fenetre n'en affiche, ce qui saccade en plus d'etre
    /// faux. Zero met en pause.
    pub vitesse: f32,
    /// Note en cours et cycle ou elle a commence, pour suivre la melodie sans
    /// rien manquer entre deux images.
    pub note_courante: f32,
    pub note_depuis: u64,
    /// Vrai tant que le firmware jouait a l'image precedente.
    pub son_jouait: bool,
    /// Derniere recherche du tableau des voix, pour ne pas la refaire a chaque
    /// image quand elle echoue.
    derniere_recherche_voix: std::time::Instant,
    /// Note heritee de la melodie precedente, et cycle jusqu'auquel s'en mefier.
    ///
    /// Le tableau de voix garde sa derniere valeur au silence. Quand le
    /// firmware releve son drapeau de son, il met encore quelques
    /// millisecondes a ecrire la premiere note : jusque la, la voix annonce
    /// celle de la melodie precedente, et l'ancienne s'entendait en tete de
    /// chaque son.
    pub note_perimee: f32,
    pub perimee_jusqu: u64,
    /// Notes relevees pendant la tranche d'emulation, avec leur duree en cycles.
    pub notes: Vec<(f32, u64)>,
    /// Repere de l'allure : un instant de l'horloge murale et `cycles_emules`
    /// a cet instant. La console doit avoir avance, depuis, du temps reel
    /// ecoule multiplie par la vitesse. Rien quand l'emulation ne tourne pas a
    /// une vitesse finie.
    ancre_allure: Option<(std::time::Instant, f64)>,
    /// Cycles emules par les tranches, le compteur sur lequel l'allure est
    /// tenue. Il ne bouge que dans la boucle d'emulation et ne recule jamais :
    /// un reveil, qui remet le compteur du coeur a zero au milieu d'une
    /// tranche, un chargement ou un point de reprise ne comptent ni comme du
    /// retard ni comme de l'avance.
    cycles_emules: u64,
    /// Icone de zone de notification. Son absence n'empeche pas l'application
    /// de fonctionner sur un bureau qui ne fournit pas ce service.
    tray: Option<crate::tray::Tray>,
}

/// Travail accorde a une image, en millisecondes, selon la vitesse demandee.
///
/// A 60 images par seconde, un budget fixe de 40 ms plafonne la machine a 2,4
/// fois le temps reel meme quand elle pourrait davantage. Le budget suit donc
/// la vitesse jusqu'a 200 ms d'image, cinq par seconde : au dela, l'interface
/// ne repond plus assez pour rester utile pendant une verification.
fn budget_d_une_image(budget_ms: u64, vitesse: f32) -> u64 {
    ((budget_ms as f32) * vitesse.clamp(1.0, 8.0))
        .min(200.0)
        .max(1.0) as u64
}

/// Plus grand ecart a l'horloge murale que l'emulation rattrape, en secondes.
///
/// Un a coup de l'interface (fenetre deplacee, ecriture d'un point de reprise)
/// se rattrape entierement : chaque seconde perdue le serait aussi pour
/// l'horloge de la console, et donc pour la sauvegarde. Au dela, apres une
/// mise en veille de l'ordinateur ou un point d'arret, on repart de l'instant
/// present plutot que d'emuler en trombe tout le retard.
const RATTRAPAGE_MAX_S: f64 = 2.0;

/// Valeur que `emules` doit atteindre a l'instant `maintenant`.
///
/// L'allure est tenue sur un repere fixe de l'horloge murale plutot qu'en
/// additionnant la duree de chaque image : un depassement de la tranche
/// precedente est deduit de la suivante, et un retard bref se rattrape au
/// lieu d'etre perdu. Le repere repart de l'instant present quand l'ecart
/// depasse `RATTRAPAGE_MAX_S`. `cycles_par_seconde` inclut deja la vitesse
/// demandee.
fn cible_de_l_allure(
    ancre: &mut Option<(std::time::Instant, f64)>,
    emules: u64,
    maintenant: std::time::Instant,
    cycles_par_seconde: f64,
) -> f64 {
    let (instant, depart) = *ancre.get_or_insert((maintenant, emules as f64));
    let cible = depart
        + maintenant.saturating_duration_since(instant).as_secs_f64() * cycles_par_seconde;
    if (cible - emules as f64).abs() > cycles_par_seconde * RATTRAPAGE_MAX_S {
        *ancre = Some((maintenant, emules as f64));
        return emules as f64;
    }
    cible
}

/// Cycles emules par un appel a `run_frame`, vus sur le compteur du coeur.
///
/// Un reveil remet ce compteur a zero en cours d'appel : seul ce qui a ete
/// fait depuis le reveil est alors compte, les quelques cycles d'avant sont
/// perdus pour l'allure.
fn avance_du_coeur(avant: u64, apres: u64) -> u64 {
    if apres >= avant {
        apres - avant
    } else {
        apres
    }
}

#[cfg(test)]
mod tests_allure {
    use super::{avance_du_coeur, cible_de_l_allure};
    use std::time::{Duration, Instant};

    const HZ: f64 = 96_000_000.0;

    #[test]
    fn l_allure_suit_l_horloge_murale_et_reporte_le_depassement() {
        let t0 = Instant::now();
        let mut ancre = None;
        // Premiere image : le repere est pose, rien a emuler.
        assert_eq!(cible_de_l_allure(&mut ancre, 1000, t0, HZ), 1000.0);
        // 16 ms plus tard, la console doit avoir avance de 16 ms.
        let t1 = t0 + Duration::from_millis(16);
        assert_eq!(cible_de_l_allure(&mut ancre, 1000, t1, HZ), 1000.0 + 0.016 * HZ);
        // La tranche a depasse sa cible de 30 000 cycles : l'image suivante
        // vise toujours le repere, le depassement n'est pas offert.
        let fait = 1000 + 1_536_000 + 30_000;
        let t2 = t0 + Duration::from_millis(32);
        assert_eq!(cible_de_l_allure(&mut ancre, fait, t2, HZ), 1000.0 + 0.032 * HZ);
    }

    #[test]
    fn un_a_coup_bref_se_rattrape_entierement() {
        let t0 = Instant::now();
        let mut ancre = None;
        cible_de_l_allure(&mut ancre, 0, t0, HZ);
        // L'interface a ete bloquee 1,5 s : tout le retard reste du.
        let t1 = t0 + Duration::from_millis(1500);
        assert_eq!(cible_de_l_allure(&mut ancre, 0, t1, HZ), 1.5 * HZ);
    }

    #[test]
    fn un_long_arret_repart_de_l_instant_present() {
        let t0 = Instant::now();
        let mut ancre = None;
        cible_de_l_allure(&mut ancre, 0, t0, HZ);
        // Dix secondes sans image (mise en veille) : le retard est abandonne.
        let t1 = t0 + Duration::from_secs(10);
        assert_eq!(cible_de_l_allure(&mut ancre, 0, t1, HZ), 0.0);
        // Et l'allure reprend normalement depuis ce nouvel instant.
        let t2 = t1 + Duration::from_millis(16);
        assert_eq!(cible_de_l_allure(&mut ancre, 0, t2, HZ), 0.016 * HZ);
    }

    #[test]
    fn un_reveil_en_cours_de_tranche_ne_compte_que_l_apres() {
        // Avance ordinaire.
        assert_eq!(avance_du_coeur(5_000_000, 5_400_000), 400_000);
        // Le compteur du coeur est revenu a zero, puis a avance de 1 000.
        assert_eq!(avance_du_coeur(5_000_000, 1_000), 1_000);
    }

    #[test]
    fn a_vitesse_double_la_cible_avance_deux_fois_plus_vite() {
        let t0 = Instant::now();
        let mut ancre = None;
        cible_de_l_allure(&mut ancre, 0, t0, 2.0 * HZ);
        let t1 = t0 + Duration::from_millis(100);
        assert_eq!(cible_de_l_allure(&mut ancre, 0, t1, 2.0 * HZ), 0.2 * HZ);
    }
}

impl TamagotchiApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        Self::new_for_machine(cc, None)
    }

    pub fn new_for_machine(cc: &eframe::CreationContext<'_>, machine_profile: Option<String>) -> Self {
        let audio = AudioEngine::new();
        // Avant tout dessin : sans police CJK, le chinois sortirait en carres.
        crate::i18n::installer_police_cjk(&cc.egui_ctx);
        let i18n = I18n::default();
        let machine = Machine::new();

        // Le serveur local reste eteint au demarrage. Il coute une copie de la
        // memoire d'ecran et un rapport de diagnostic a chaque image, pour un
        // service dont on ne se sert pas en jouant. Il s'allume depuis le
        // panneau d'inspection.
        let partage = std::sync::Arc::new(std::sync::Mutex::new(crate::web::Partage::default()));
        let port_web: Option<u16> = None;

        // Les premieres versions rangeaient les parties a cote du binaire :
        // elles sont deplacees une fois vers le dossier de donnees du systeme.
        crate::emulator::sauvegarde::migrer_les_anciennes_donnees();

        let mut app = Self {
            mode: Mode::Accueil,
            mode_applique: None,
            last_window_position: None,
            machine,
            partenaire: None,
            uart_bridge: UartBridge::default(),
            audio,
            recorder: None,
            capture_notice: None,
            screen_only: false,
            screen_scale: 4,
            sd_notice: None,
            machine_profile,
            machines_open: false,
            machines_previous_size: None,
            machine_name_input: String::new(),
            peer_port_input: String::new(),
            machine_notice: None,
            restoring_mode: None,
            i18n,
            shell_color: ShellColor::BlueWater,
            hex_base_addr: 0x6001_1000,
            last_frame_time: std::time::Instant::now(),
            load_path_input: String::new(),
            status_msg: None,
            flash_inspector: FlashInspector::new(),
            active_modal: ActiveModal::None,
            disasm_view_addr: 0x6001_1000,
            budget_ms: 40,
            maintenus: std::collections::HashSet::new(),
            tenus_distants: std::collections::HashSet::new(),
            appuis: std::collections::HashMap::new(),
            encodeur: crate::molette::Encodeur::default(),
            dossier_enregistrement: std::env::var_os("CAPYBARA_ENREGISTRER")
                .map(std::path::PathBuf::from),
            enregistreur: None,
            ecran: None,
            historique: crate::emulator::etat::Historique::default(),
            reprises: crate::emulator::reprises::Journal::default(),
            onglet: Onglet::Console,

            fond: crate::gui::fond::Habillage::default(),
            fond_texture: None,
            chapeau_texture: None,
            coque_texture: None,
            papier_a_relire: true,
            saisie_sauvegarde: None,
            but_de_la_saisie: ButDeLaSaisie::EnregistrerSous,
            suppression_demandee: None,
            maj: crate::maj::Maj::default(),
            saisie_cle: crate::emulator::sauvegarde::lire_cle_commune().unwrap_or_default(),
            depart_recherche: std::time::Instant::now(),
            recherche_cle: None,
            touches: crate::touches::Touches::default(),
            capture_touche: None,
            souris: crate::touches::Souris::default(),
            fond_transparent: true,
            moteur: cc
                .wgpu_render_state
                .as_ref()
                .map(|etat| {
                    let info = etat.adapter.get_info();
                    let modes = etat
                        .target_format
                        .is_srgb()
                        .then_some("")
                        .unwrap_or("");
                    let _ = modes;
                    format!("{:?} sur {}", info.backend, info.name)
                })
                .unwrap_or_else(|| "inconnu".to_string()),
            couleur_cle_active: false,
            couleur_cle: [255, 0, 255],
            silhouette: (Vec::new(), egui::Rect::NOTHING),
            menus_ouverts: Vec::new(),
            #[cfg(target_os = "windows")]
            decoupe_posee: None,
            partage,
            port_web,
            serveur_actif: None,
            zoom_jeu: 1.0,
            zoom_bureau: 1.0,
            ecran_bureau: false,
            pause_apres_reprise: false,
            sync_horloge_apres_reprise: true,
            maintien_auto: false,
            sram_miroir_base: None,
            dernier_maintien: std::time::Instant::now(),
            toujours_devant: false,
            debit: 0.0,
            debit_depart: (0, std::time::Instant::now()),
            cout_ui: 0.0,
            table_scenes: None,
            emplacements: Vec::new(),
            emplacement_choisi: String::new(),
            nouvel_emplacement: String::new(),
            derniere_ecriture: std::time::Instant::now(),
            mouvement: mouvement::Molette::default(),
            note_courante: 0.0,
            note_depuis: 0,
            son_jouait: false,
            derniere_recherche_voix: std::time::Instant::now(),
            note_perimee: 0.0,
            perimee_jusqu: 0,
            notes: Vec::new(),
            vitesse: 1.0,
            veille: Default::default(),
            art: Default::default(),
            espace: Default::default(),
            ancre_allure: None,
            cycles_emules: 0,
            tray: None,
        };
        // La console reprend ou elle en etait, comme un vrai boitier qu'on
        // rallume : le dump et l'emplacement du dernier lancement sont rouverts
        // sans rien demander.
        app.reprendre_la_derniere_partie();
        if std::env::args_os().any(|a| a == "--home") {
            app.mode = Mode::Accueil;
            app.restoring_mode = None;
        }
        bureau::style(&cc.egui_ctx);
        app.espace.actualiser();
        // Le menu prend la langue relue dans les preferences.
        app.tray = crate::tray::Tray::new(&cc.egui_ctx, &app.i18n).ok();
        app
    }
}

impl TamagotchiApp {
    fn message_etat(&self) -> &str {
        self.status_msg.as_deref().unwrap_or_else(|| {
            self.i18n.choisir(
                "Capybara est pret, emulation materielle Paradise.",
                "Capybara is ready, Paradise hardware emulation.",
            )
        })
    }

    fn changer_langue(&mut self, langue: Language) {
        self.i18n.set_language(langue);
        if let Some(tray) = &self.tray {
            tray.changer_langue(&self.i18n);
        }
        self.retenir_la_partie();
    }

    /// Charge un dump de flash et rend compte de ce qui s'est reellement passe.
    /// Relit la liste des emplacements de sauvegarde du dump charge.
    fn rafraichir_emplacements(&mut self) {
        self.espace.apercu=None;
        self.espace.survol=None;
        self.espace.vues.clear();
        self.emplacements = match &self.machine.empreinte {
            Some(e) => crate::emulator::sauvegarde::emplacements(e),
            None => Vec::new(),
        };
    }

    fn invalider_session(&mut self) {
        self.sram_miroir_base = None;
        self.espace.action_bonus = None;
        self.espace.credit = None;
        self.espace.saisie_gp.clear();
        self.espace.confirmation = None;
        self.espace.partenaires_cle.clear();
    }

    /// Suit un emplacement et y verse la partie qu'il contient.
    ///
    /// Un emplacement inconnu est accepte : c'est une partie neuve, qui
    /// s'ecrira des que le jeu sauvegardera.
    fn ouvrir_emplacement(&mut self, nom: String) {
        if !self.arreter_partenaire(true) {
            return;
        }
        self.veille = Default::default();
        self.ancre_allure = None;
        let Some(empreinte) = self.machine.empreinte.clone() else {
            return;
        };
        let chemin = crate::emulator::sauvegarde::chemin(&empreinte, &nom);
        if self.machine.sauvegarde_active.as_ref().is_some_and(|p| p!=&chemin) {
            if let Err(e) = self.machine.ecrire_sauvegarde() {
                self.status_msg = Some(e);
                return;
            }
        }
        match self.machine.ouvrir_sauvegarde(chemin) {
            Ok(true) => {
                // La flash porte maintenant la partie : le firmware doit la
                // relire depuis son demarrage, sinon il continue sur l'etat
                // vide qu'il avait deja en memoire. On ne remet en marche que ce
                // qui tournait deja : un dump non demarrable doit le rester.
                // Les dumps ont ete extraits pile faible. La flash vient
                // d'etre reecrite, donc le drapeau est revenu : sans cela le
                // firmware affiche son message de pile et ne va pas plus loin.
                self.machine.remplacer_la_pile();
                let tournait = self.machine.is_running;
                self.machine.reset();
                self.machine.is_running = tournait;
                self.historique.vider();
                self.status_msg = Some(format!("{} {}", self.i18n.choisir("Partie chargee :", "Game loaded:"), nom));
            }
            Ok(false) => {
                // La flash est revenue a l'image du dump : la console doit
                // repartir dessus, sinon elle continue sur l'etat en memoire de
                // la partie precedente et l'ecran ne bouge pas.
                // Meme raison : l'image du dump porte le drapeau de pile usee.
                self.machine.remplacer_la_pile();
                let tournait = self.machine.is_running;
                self.machine.reset();
                self.machine.is_running = tournait;
                self.historique.vider();
                self.status_msg = Some(format!("{} {}", self.i18n.choisir("Nouvelle partie", "New game"), nom));
            }
            Err(e) => {
                self.status_msg = Some(format!("{} : {}", self.i18n.choisir("Sauvegarde illisible", "Unreadable save"), e));
                return;
            }
        }
        if self.restoring_mode.is_none() {
            if self.pause_apres_reprise {
                self.vitesse = 0.0;
            } else if self.vitesse == 0.0 {
                self.vitesse = 1.0;
            }
        }
        self.espace.apercu=None;
        self.espace.survol=None;
        self.espace.credit=None;
        self.espace.secours=false;
        self.espace.images=false;
        self.invalider_session();
        self.emplacement_choisi = nom;
        crate::emulator::sauvegarde::retenir_emplacement(
            &empreinte,
            &self.emplacement_choisi,
        );
        self.rafraichir_emplacements();
        self.retenir_la_partie();
        if let Some(empreinte) = self.machine.empreinte.clone() {
            let dossier = crate::emulator::sauvegarde::dossier_reprises(
                &empreinte,
                &self.emplacement_choisi,
            );
            self.reprises.ouvrir(dossier);
        }
    }

    /// Donne un nom a la partie courante sans recharger la flash ni remettre
    /// le processeur a zero. Si le nom existe deja, il conserve le comportement
    /// annonce par l'interface et ouvre cet emplacement.
    fn creer_emplacement_depuis_partie_courante(&mut self, nom: String) {
        if !self.arreter_partenaire(true) {
            return;
        }
        let nom = nettoyer_nom(&nom);
        if nom.is_empty() {
            return;
        }
        let Some(empreinte) = self.machine.empreinte.clone() else {
            return;
        };
        let chemin = crate::emulator::sauvegarde::chemin(&empreinte, &nom);
        if chemin.exists() {
            self.ouvrir_emplacement(nom);
            return;
        }
        if let Err(e) = self.machine.creer_sauvegarde_depuis_etat(chemin) {
            self.status_msg = Some(format!("{} : {}", self.i18n.choisir("Sauvegarde non creee", "Save not created"), e));
            return;
        }
        self.espace.apercu=None;
        self.espace.survol=None;
        self.espace.credit=None;
        self.espace.secours=false;
        self.espace.images=false;
        self.invalider_session();
        self.emplacement_choisi = nom;
        crate::emulator::sauvegarde::retenir_emplacement(
            &empreinte,
            &self.emplacement_choisi,
        );
        self.rafraichir_emplacements();
        self.retenir_la_partie();
        self.reprises.ouvrir(crate::emulator::sauvegarde::dossier_reprises(
            &empreinte,
            &self.emplacement_choisi,
        ));
        self.status_msg = Some(format!(
            "{} {}",
            self.i18n.choisir("Partie courante enregistree dans", "Current game saved in"),
            self.emplacement_choisi
        ));
    }

    /// Note le dump et l'emplacement en cours, pour les retrouver au prochain
    /// lancement.
    fn retenir_la_partie(&self) {
        // Persist display preferences even before a firmware has been loaded.
        let dump = if self.machine.empreinte.is_some() {
            self.load_path_input.clone()
        } else {
            String::new()
        };
        crate::emulator::sauvegarde::ecrire_derniere_partie(
            &crate::emulator::sauvegarde::DernierePartie {
                dump,
                emplacement: self.emplacement_choisi.clone(),
                mode: match self.restoring_mode.unwrap_or(self.mode) {
                    Mode::Accueil => "accueil",
                    Mode::Jeu => "jeu",
                    Mode::Inspection => "inspection",
                }
                .to_string(),
                son: self.audio.enabled,
                volume: self.audio.volume,
                hauteur: self.audio.hauteur,
                coque: self.shell_color.nom().to_string(),
                zoom_jeu: self.zoom_jeu,
                zoom_bureau: self.zoom_bureau,
                ecran_bureau: self.ecran_bureau,
                pause_apres_reprise: self.pause_apres_reprise,
                sync_horloge_apres_reprise: self.sync_horloge_apres_reprise,
                maintien_auto: self.maintien_auto,
                screen_only: self.screen_only,
                screen_scale: self.screen_scale,
                toujours_devant: self.toujours_devant,
                langue: self.i18n.language().code().to_string(),
                touches: self.touches.clone(),
                souris: self.souris,
                fond_transparent: self.fond_transparent,
                couleur_cle_active: self.couleur_cle_active,
                couleur_cle: self.couleur_cle,
            },
        );
    }

    /// Rouvre la partie du dernier lancement, si son dump est toujours la.
    ///
    /// Rien n'est signale quand il manque : c'est le cas d'un premier
    /// demarrage, ou d'un fichier deplace, et l'ecran de chargement suffit.
    fn reprendre_la_derniere_partie(&mut self) {
        let Some(partie) = crate::emulator::sauvegarde::lire_derniere_partie() else {
            return;
        };
        // Les reglages de son valent meme sans dump : ils ne dependent pas de
        // la console chargee.
        self.audio.enabled = partie.son;
        self.audio.volume = partie.volume.clamp(0.0, 1.0);
        self.audio.hauteur = if partie.hauteur > 0.0 { partie.hauteur } else { 1.0 };
        self.zoom_jeu = if partie.zoom_jeu > 0.0 { partie.zoom_jeu.clamp(0.5, 3.0) } else { 1.0 };
        self.zoom_bureau = if partie.zoom_bureau > 0.0 {
            partie.zoom_bureau.clamp(0.7, 1.6)
        } else {
            1.0
        };
        self.ecran_bureau = partie.ecran_bureau;
        self.pause_apres_reprise = partie.pause_apres_reprise;
        self.sync_horloge_apres_reprise = partie.sync_horloge_apres_reprise;
        self.maintien_auto = partie.maintien_auto;
        self.screen_only = partie.screen_only;
        self.screen_scale = partie.screen_scale.clamp(1, 4);
        self.toujours_devant = partie.toujours_devant;
        self.touches = partie.touches.clone();
        self.souris = partie.souris;
        self.fond_transparent = partie.fond_transparent;
        self.couleur_cle_active = partie.couleur_cle_active;
        self.couleur_cle = partie.couleur_cle;
        self.i18n.set_language(Language::depuis_code(&partie.langue));

        let saved_mode = match partie.mode.as_str() {
            "jeu" => Mode::Jeu,
            "inspection" => Mode::Inspection,
            _ => Mode::Accueil,
        };
        let chemin = std::path::PathBuf::from(&partie.dump);
        if chemin.is_file() {
            // Loading the dump opens a save slot and writes preferences. Keep
            // the requested mode while an encrypted dump is still loading.
            self.restoring_mode = Some(saved_mode);
            self.load_firmware(chemin);
            if !partie.emplacement.is_empty() && partie.emplacement != self.emplacement_choisi {
                self.ouvrir_emplacement(partie.emplacement);
            }
        }
        if let Some(coque) = ShellColor::TOUTES.iter().find(|c| c.nom() == partie.coque) {
            self.shell_color = *coque;
        }
        if saved_mode != Mode::Jeu || self.machine.is_running {
            self.mode = saved_mode;
            self.restoring_mode = None;
        }
    }

    /// Recopie la partie sur le disque quand le jeu a ecrit sa flash.
    ///
    /// Espacee d'une seconde : le firmware reecrit ses deux pages a chaque
    /// evenement, et il n'y a rien a gagner a suivre chaque octet.
    fn tenir_la_sauvegarde(&mut self) {
        if !self.machine.sauvegarde_a_ecrire() {
            return;
        }
        if self.derniere_ecriture.elapsed() < std::time::Duration::from_secs(1) {
            return;
        }
        self.derniere_ecriture = std::time::Instant::now();
        if let Err(e) = self.machine.ecrire_sauvegarde() {
            self.status_msg = Some(format!("{} : {}", self.i18n.choisir("Sauvegarde non ecrite", "Save not written"), e));
            self.espace.erreur = self.status_msg.clone();
        }
    }

    fn load_firmware(&mut self, path: std::path::PathBuf) {
        if !self.arreter_partenaire(true) {
            return;
        }
        self.veille = Default::default();
        self.ancre_allure = None;
        let nouveau_chemin = path.to_string_lossy().to_string();
        if self.machine.sauvegarde_active.is_some() {
            if let Err(e) = self.machine.ecrire_sauvegarde() {
                self.status_msg = Some(format!(
                    "{} : {}",
                    self.i18n.choisir(
                        "Changement de console annule, sauvegarde non ecrite",
                        "Console switch cancelled, save not written",
                    ),
                    e
                ));
                return;
            }
        }
        self.machine.console.clear();
        self.appuis.clear();
        self.encodeur.vider();
        self.maintenus.clear();
        self.tenus_distants.clear();
        self.historique.vider();
        match self.machine.load_firmware_file(&path) {
            Ok(report) => {
                self.reprises.fermer();
                self.emplacement_choisi.clear();
                self.invalider_session();
                self.load_path_input = nouveau_chemin;
                self.mode_applique = None;
                // La texture de l'ecran n'est pas relachee ici : elle est
                // redimensionnee en place au prochain rafraichissement. La
                // liberer pendant l'image qui vient de la peindre fait detruire
                // une ressource encore referencee par le rendu.
                self.table_scenes = None;
                // Les dumps Earth et Land ont ete extraits pile faible : sans
                // cela le firmware affiche son message et s'eteint aussitot.
                self.machine.remplacer_la_pile();
                let _ = self.flash_inspector.inspect_file(&path);
                // Un firmware demarrable s'execute depuis la PRAM mappee a 0,
                // sinon on laisse la vue sur le code XIP, lui toujours en clair.
                self.hex_base_addr = if report.bootable { 0 } else { 0x6001_1000 };
                self.disasm_view_addr = self.machine.cpu.regs.pc;
                self.status_msg = Some(self.describe_load(&report));
                // Un dump qui reste chiffre ne demarrera pas. Plutot que de
                // laisser l'utilisateur deviner qu'il lui manque une cle et
                // qu'un bouton la cherche, on la cherche.
                let a_chercher = report.encrypted && !report.bootable;
                // La console reprend sa partie toute seule, comme un vrai
                // Tamagotchi qu'on rallume. Sans cela il faudrait penser a
                // choisir un emplacement avant de jouer.
                // La trace des acces peripheriques coute une recherche par
                // acces, et l'ecran en fait des millions par seconde. Elle sert
                // aux sondes, pas au jeu : sans elle l'emulation tient le temps
                // reel, avec elle non.
                self.machine.bus.mmio_trace.enabled = false;
                self.machine.bus.mmio_trace.clear();
                self.shell_color = if self.machine.periph.display.my_lab {
                    ShellColor::MyLab
                } else {
                    ShellColor::pour_edition(self.machine.edition)
                };
                self.status_msg = Some(format!(
                    "{} {}, {} {}",
                    self.machine.edition.nom(),
                    self.i18n.choisir("charge", "loaded"),
                    self.i18n.choisir("coque", "shell"),
                    self.shell_color.nom()
                ));
                self.rafraichir_emplacements();
                let emplacement = self
                    .machine
                    .empreinte
                    .as_deref()
                    .and_then(crate::emulator::sauvegarde::dernier_emplacement)
                    .unwrap_or_else(|| {
                        crate::emulator::sauvegarde::EMPLACEMENT_PAR_DEFAUT.to_string()
                    });
                self.ouvrir_emplacement(emplacement);
                self.espace.images=false;self.espace.secours=false;
                // Le papier suit la console : il est relu a chaque changement.
                self.papier_a_relire = true;
                if a_chercher {
                    self.demarrer_la_recherche_de_cle();
                }
            }
            Err(e) => {
                self.status_msg = Some(self.i18n.t_args("emu_load_error", &[("error", &e)]));
            }
        }
    }

    fn describe_load(&self, r: &crate::emulator::LoadReport) -> String {
        let bytes = r.bytes.to_string();
        if r.bootable {
            self.i18n.t_args(
                "emu_load_bootable",
                &[
                    ("bytes", &bytes),
                    ("pc", &format!("0x{:08X}", r.entry_pc)),
                    ("sp", &format!("0x{:08X}", r.entry_sp)),
                ],
            )
        } else if r.encrypted {
            self.i18n.t("emu_load_need_key")
        } else {
            self.i18n.t_args("emu_load_not_bootable", &[("bytes", &bytes)])
        }
    }
}

impl TamagotchiApp {
    /// Duree d'une impulsion, en pas emules.
    ///
    /// Le SysTick est arme a 95999, soit une milliseconde a 96 MHz : cent
    /// millisecondes de temps console font environ dix millions de pas. C'est
    /// assez pour que le firmware voie l'appui, et assez court pour qu'il ne le
    /// prenne pas pour un appui long.
    const IMPULSION: u64 = 10_000_000;

    /// Marque une broche comme tenue basse pour cette image.
    fn maintenir(&mut self, broche: u32) {
        self.maintenus.insert(broche);
    }

    /// Cycles du coeur pour une seconde de temps console.
    ///
    /// Le SysTick est arme a 95999 pour une milliseconde, ce qui place le coeur
    /// a 96 MHz.
    const SECONDE_CONSOLE: u64 = 96_000_000;

    /// Declenche une impulsion breve sur une broche.
    fn presser(&mut self, broche: u32) {
        self.presser_duree(broche, Self::IMPULSION);
    }

    /// Tient une broche basse pendant une duree donnee, en pas emules.
    ///
    /// C'est ce qu'il faut pour un appui long reproductible : l'emulateur ne
    /// tournant pas a la vitesse de la console, tenir trois secondes a la main
    /// ne fait pas trois secondes a ses yeux.
    fn presser_duree(&mut self, broche: u32, duree: u64) {
        let fin = self.machine.cpu.cycles + duree;
        // Un appui deja en cours n'est jamais raccourci.
        let entree = self.appuis.entry(broche).or_insert(fin);
        *entree = (*entree).max(fin);
    }

    /// Programme des crans d'encodeur, autant que `crans` en compte, avec
    /// leur signe pour le sens.
    ///
    /// Ils sont joues en temps console pendant la tranche d'emulation, espaces
    /// comme le firmware sait les lire, et la file reste courte : voir
    /// `crate::molette::Encodeur`.
    fn tourner_molette(&mut self, crans: i32) {
        // Le MyLab n'a pas de molette : ses fleches ne doivent rien tourner.
        if self.machine.periph.display.my_lab {
            return;
        }
        self.encodeur.tourner(crans);
        self.mouvement.tourner(crans);
    }

    /// Pose les deux voies de l'encodeur pour l'instant present de la console.
    ///
    /// Appele apres chaque morceau de la tranche : il ne touche une broche que
    /// si son niveau doit changer. Le MyLab n'a pas d'encodeur, ses broches ne
    /// sont pas les notres.
    ///
    /// En veille profonde, tirer une voie rallumerait la console au milieu de
    /// la tranche, sans que les impulsions en cours, comptees sur l'ancien
    /// compteur de cycles, soient oubliees. Le reveil revient donc a
    /// `appliquer_entrees`, en debut d'image, qui fait ce menage.
    fn poser_l_encodeur(&mut self) {
        if self.machine.periph.display.my_lab || self.machine.en_veille_profonde() {
            return;
        }
        let (voie1, voie2) = self.encodeur.niveaux(self.machine.cpu.cycles);
        for (broche, haute) in [(Machine::ENCODEUR_1, voie1), (Machine::ENCODEUR_2, voie2)] {
            if self.machine.broche_basse(broche) != haute {
                continue;
            }
            if haute {
                self.machine.relacher(broche);
            } else {
                self.machine.appuyer(broche);
            }
        }
    }

    /// Toutes les broches de commande de la console.
    const COMMANDES: [u32; 4] = [
        Machine::BOUTON_MOLETTE,
        Machine::BOUTON_A,
        Machine::BOUTON_C,
        Machine::BOUTON_B,
    ];

    /// Applique l'etat des entrees pour l'image en cours.
    ///
    /// Ouvre, poursuit ou referme la session enregistree, quand
    /// CAPYBARA_ENREGISTRER nomme un dossier.
    ///
    /// Une session ne commence que console en marche. Elle se referme quand
    /// l'etat a change en dehors des tranches d'execution : retour en
    /// arriere, restauration, autre dump, ou ecriture de l'application dans
    /// la memoire du jeu (soins automatiques, Gotchi Points). Une nouvelle
    /// commence aussitot. Rien n'est enregistre tant qu'une console
    /// partenaire ou le pont serie est branche : les octets qu'ils remettent
    /// a la console ne sont pas dans l'enregistrement.
    fn suivre_l_enregistrement(&mut self) {
        let Some(racine) = self.dossier_enregistrement.clone() else {
            return;
        };
        let possible = self.machine.is_running
            && self.machine.firmware_path.is_some()
            && self.partenaire.is_none()
            && !self.uart_bridge.is_connected;
        if let Some(e) = self.enregistreur.take() {
            if possible && !e.rompu(&self.machine) {
                self.enregistreur = Some(e);
                return;
            }
            e.terminer(&self.machine);
        }
        if !possible {
            return;
        }
        match crate::emulator::enregistrement::Enregistreur::demarrer(&racine, &self.machine) {
            Ok((e, etat)) => {
                // La console vivante repart du meme etat que la relecture.
                self.machine.restaurer(&etat);
                self.status_msg = Some(format!(
                    "{} {}",
                    self.i18n.choisir("Enregistrement dans", "Recording to"),
                    e.dossier.display()
                ));
                self.enregistreur = Some(e);
            }
            Err(err) => {
                self.status_msg = Some(format!(
                    "{} : {}",
                    self.i18n.choisir("Enregistrement impossible", "Recording failed"),
                    err
                ));
                self.dossier_enregistrement = None;
            }
        }
    }

    /// Une broche est basse tant qu'elle est tenue, ou tant que son impulsion
    /// n'est pas ecoulee. Les deux se cumulent : relacher le pointeur pendant
    /// une impulsion ne coupe pas l'appui avant terme.
    fn appliquer_entrees(&mut self) {
        let reveil_demande = !self.appuis.is_empty()
            || !self.maintenus.is_empty()
            || self.encodeur.actif();
        if reveil_demande && self.machine.reveiller_par_broche() {
            if let Some(e) = self.enregistreur.as_mut() {
                e.reveil();
            }
            self.invalider_session();
            // Le reset remet le compteur de cycles a zero. Les echeances des
            // impulsions appartenaient a l'ancien compteur et resteraient
            // sinon actives pendant une duree demesuree.
            self.appuis.clear();
            self.maintenus.clear();
            self.encodeur.vider();
            for broche in Self::COMMANDES {
                self.machine.relacher(broche);
            }
            self.machine.relacher(Machine::ENCODEUR_1);
            self.machine.relacher(Machine::ENCODEUR_2);
            return;
        }
        let maintenant = self.machine.cpu.cycles;
        self.appuis.retain(|_, fin| *fin > maintenant);
        for broche in Self::COMMANDES {
            let bas = self.maintenus.contains(&broche) || self.appuis.contains_key(&broche);
            if bas {
                self.machine.appuyer(broche);
            } else {
                self.machine.relacher(broche);
            }
        }
        // Le clavier est lu avant cet appel, la coque et le navigateur apres :
        // vider ici laisse les trois alimenter la tranche suivante, et un
        // bouton relache cesse bien de tenir sa broche.
        self.maintenus.clear();
        self.poser_l_encodeur();
    }

    /// Revient a l'instantane precedent.
    fn reculer(&mut self) {
        self.veille = Default::default();
        self.ancre_allure = None;
        match self.historique.reculer() {
            Some(etat) => {
                let cycles = etat.cycles;
                self.machine.restaurer(&etat);
                self.invalider_session();
                self.appuis.clear();
                self.maintenus.clear();
                self.tenus_distants.clear();
                self.encodeur.vider();
                self.debit_depart = (self.machine.cpu.cycles, std::time::Instant::now());
                self.status_msg = Some(format!("{} {} {}.", self.i18n.choisir("Retour a", "Restored at"), cycles, self.i18n.choisir("pas executes", "executed steps")));
            }
            None => {
                self.status_msg = Some(self.i18n.choisir("Aucun instantane a restaurer.", "No snapshot to restore.").to_string());
            }
        }
    }

    /// Relit un instantane et remet la machine dedans.
    ///
    /// Un instantane ne porte que les pages de flash modifiees : il faut son
    /// firmware sous les pieds. On le recharge quand ce n'est pas deja celui en
    /// place, sans quoi la machine repartirait sur une flash vide.
    fn restaurer_fichier(&mut self, chemin: &std::path::Path) -> String {
        self.veille = Default::default();
        self.ancre_allure = None;
        let etat = match crate::emulator::etat::Instantane::lire(chemin) {
            Ok(e) => e,
            Err(e) => return format!("{} {}", self.i18n.choisir("Lecture impossible :", "Lecture impossible :"), e),
        };
        if self.machine.empreinte.is_none() && !etat.firmware.is_empty() {
            self.load_firmware(std::path::PathBuf::from(etat.firmware.clone()));
        }
        if self.machine.empreinte.is_none() || !etat.compatible(&self.machine) {
            return self.i18n.t("save.incompatible");
        }
        if !self.proteger_avant_modif() {
            return self.i18n.t("save.fail");
        }
        if etat.empreinte.is_none() {
            self.espace.information = Some(self.i18n.t("save.legacy"));
        }
        self.machine.restaurer(&etat);
        self.invalider_session();
        self.machine.periph.display.dirty = true;
        self.appuis.clear();
        self.maintenus.clear();
        self.tenus_distants.clear();
        self.encodeur.vider();
        // Le compteur de pas vient de sauter : repartir de la remet le debit
        // d'accord avec la realite au lieu d'afficher un chiffre absurde.
        self.debit_depart = (self.machine.cpu.cycles, std::time::Instant::now());
        format!(
            "{} {} {}",
            self.i18n.choisir("Etat restaure,", "Etat restaure,"),
            etat.cycles,
            self.i18n.choisir("pas executes.", "pas executes.")
        )
    }

    /// Publie l'image et le diagnostic pour le serveur local.
    ///
    /// Ne fait rien tant que le serveur est eteint : sans lecteur en face, la
    /// copie de la memoire d'ecran et la mise en forme du rapport seraient
    /// payees soixante fois par seconde pour rien.
    fn publier(&mut self) {
        if self.port_web.is_none() {
            return;
        }
        let rapport = self.diagnostic();
        let mut partage = self.partage.lock().unwrap();
        partage.ecran.clear();
        partage.ecran.extend_from_slice(&self.machine.periph.display.vram);
        partage.largeur = self.machine.periph.display.width;
        partage.hauteur = self.machine.periph.display.height;
        partage.trames = self.machine.periph.display.trames;
        partage.diagnostic = rapport;
        partage.edition = self.machine.edition.nom().to_string();
        partage.sauvegarde = self.emplacement_choisi.clone();
        partage.langue = self.i18n.language().code().to_string();
        partage.en_marche = self.machine.is_running;
        partage.vitesse = (self.vitesse * 100.0).clamp(0.0, 400.0) as u32;
        partage.son = self.audio.enabled;
        partage.volume = (self.audio.volume * 100.0).clamp(0.0, 100.0) as u8;
        partage.titre = self.fond.titre.clone();
        let palette = self.shell_color.couleurs();
        partage.corps = [palette.corps.r(), palette.corps.g(), palette.corps.b()];
        partage.calotte = [palette.calotte.r(), palette.calotte.g(), palette.calotte.b()];
        partage.ombre = [palette.ombre.r(), palette.ombre.g(), palette.ombre.b()];
        partage.bouton = [palette.bouton.r(), palette.bouton.g(), palette.bouton.b()];
        partage.accent = [palette.accent.r(), palette.accent.g(), palette.accent.b()];
        partage.motif = [palette.motif.r(), palette.motif.g(), palette.motif.b()];
    }

    fn scene_actuelle(&self) -> Option<&str> {
        if self.machine.periph.display.my_lab { return None; }
        let (id, avant) = crate::emulator::scenes::lire(&self.machine.bus.sram.data, self.machine.edition)?;
        self.table_scenes.as_ref()?.observation(id, Some(avant))
    }

    /// Rapport d'etat copiable, pour signaler un blocage sans capture d'ecran.
    fn diagnostic(&self) -> String {
        let n = &self.machine.cpu.nvic;
        let mode = match self.machine.cpu.regs.mode {
            crate::emulator::cpu::registers::Mode::Thread => "Thread",
            _ => "Handler",
        };
        let etat = |a: u32| -> u32 {
            let o = (a - 0x1800_0000) as usize;
            let b = |i: usize| self.machine.bus.sram.read_u8(o + i) as u32;
            b(0) | (b(1) << 8)
        };
        // Le nom que le firmware donne lui meme a la scene. Un numero seul ne
        // dit rien, et il change d'une edition a l'autre : la table est lue
        // dans l'image chargee, jamais codee en dur.
        let position = 0x1800_0000 + crate::emulator::scenes::position(self.machine.edition) as u32;
        let nom_scene = |numero: u32| -> String {
            if numero == 0xFFFF {
                return "(aucune)".to_string();
            }
            match self.table_scenes.as_ref().and_then(|t| t.nom(numero as u16)) {
                Some(nom) => format!("({})", nom),
                None => String::new(),
            }
        };
        let console: String = self.machine.console.chars().rev().take(600).collect::<Vec<_>>()
            .into_iter().rev().collect();
        format!(
            "== diagnostic Capybara\n\
             firmware      {}\n\
             pas executes  {}   debit {:.1} millions par seconde\n\
             vitesse       demandee {}   atteinte {:.2} fois le temps reel\n\
             cout interface {:.1} ms par image\n\
             moteur        {}\n\
             PC            {:#010x}   mode {}   PRIMASK {}\n\
             trames ecran  {}   instantanes {}\n\
             etat du jeu   courant {} {}   transition demandee {} {}\n\
             boutons       {}\n\
             IRQ 0..31     activees {:#010x}  en attente {:#010x}\n\
             IRQ 32..63    activees {:#010x}  en attente {:#010x}\n\
             dernier transfert vers l'ecran : {}\n\
             console du firmware (fin) :\n\
             {}\n",
            self.load_path_input,
            self.machine.cpu.cycles,
            self.debit / 1e6,
            if self.vitesse == 0.0 {
                "pause".to_string()
            } else if self.vitesse.is_infinite() {
                "max".to_string()
            } else {
                format!("x{}", self.vitesse)
            },
            self.debit / crate::emulator::peripherals::snsys::CYCLES_PAR_SECONDE as f64,
            self.cout_ui,
            self.moteur,
            self.machine.cpu.regs.pc,
            mode,
            self.machine.cpu.regs.primask,
            self.machine.periph.display.trames,
            self.historique.len(),
            etat(position),
            nom_scene(etat(position)),
            etat(position + 2),
            nom_scene(etat(position + 2)),
            {
                // Niveau reel de chaque broche de commande, avec sa direction.
                // Une entree se lit haute au repos ; si elle est declaree en
                // sortie, l'appui n'a plus aucun effet.
                let d = |id: u32| -> String {
                    let port = match id >> 4 {
                        0 => &self.machine.periph.port0,
                        1 => &self.machine.periph.port1,
                        _ => &self.machine.periph.port2,
                    };
                    let broche = id & 0xF;
                    let niveau = (port.read_reg(0) >> broche) & 1;
                    let sortie = (port.direction >> broche) & 1;
                    format!("{}{}", niveau, if sortie == 1 { "s" } else { "e" })
                };
                format!(
                    "molette {} A {} C {} B {} encodeur {} {}",
                    d(Machine::BOUTON_MOLETTE),
                    d(Machine::BOUTON_A),
                    d(Machine::BOUTON_C),
                    d(Machine::BOUTON_B),
                    d(Machine::ENCODEUR_1),
                    d(Machine::ENCODEUR_2)
                )
            },
            n.iser[0],
            n.ispr[0],
            n.iser[1],
            n.ispr[1],
            match self.machine.periph.dma.canaux.first() {
                Some(c) => format!(
                    "source {:#010x}  destination {:#010x}  unites {}",
                    c.source,
                    c.destination,
                    c.compte & crate::emulator::peripherals::dma::MASQUE_COMPTE
                ),
                None => "aucun".to_string(),
            },
            console.trim_end()
        )
    }

    /// Valeur que `cycles_emules` doit atteindre a l'instant `maintenant`,
    /// voir la fonction libre du meme nom.
    fn cible_de_l_allure(&mut self, maintenant: std::time::Instant, par_seconde: f64) -> f64 {
        cible_de_l_allure(
            &mut self.ancre_allure,
            self.cycles_emules,
            maintenant,
            self.vitesse as f64 * par_seconde,
        )
    }

    /// Note a jouer, la valeur heritee de la melodie precedente ecartee.
    ///
    /// Au moment ou le drapeau de son se leve, la voix porte encore la
    /// derniere note du son d'avant. On la tient pour du silence tant qu'elle
    /// n'a pas change, et au plus cinquante millisecondes : passe ce delai
    /// c'est que le firmware la joue vraiment.
    fn note_jouee(&mut self) -> f32 {
        // PWM already describes the live output. The SRAM voice workaround
        // below delays an unchanged first note by 50 ms, swallowing short
        // button tones entirely when applied to hardware output.
        if let Some(note) = self.machine.note_programme() {
            self.son_jouait = note > 0.0;
            self.perimee_jusqu = 0;
            return note;
        }
        let joue = self.machine.son_en_cours();
        // Le tableau des voix est cherche au debut de chaque son, et repris
        // tant qu'il n'a rien donne. Une seule tentative ne suffit pas : au
        // premier son la table peut n'etre pas encore allouee, et sur Jade
        // Forest le drapeau de son reste leve si longtemps que le debut de son
        // suivant, seule occasion de reessayer, n'arrivait jamais. La reprise
        // est espacee d'une demi seconde, le balayage lisant toute la memoire
        // vive.
        if joue
            && (!self.son_jouait
                || (self.machine.voix.is_empty()
                    && self.derniere_recherche_voix.elapsed().as_secs_f32() > 0.5))
        {
            self.machine.localiser_les_voix();
            self.derniere_recherche_voix = std::time::Instant::now();
        }
        if joue && !self.son_jouait {
            self.note_perimee = self.machine.note_courante();
            self.perimee_jusqu = self.machine.cpu.cycles
                + crate::emulator::peripherals::snsys::CYCLES_PAR_SECONDE as u64 / 20;
        }
        self.son_jouait = joue;

        let note = self.machine.note_courante();
        if note > 0.0 && self.machine.cpu.cycles < self.perimee_jusqu {
            if (note - self.note_perimee).abs() < 0.5 {
                return 0.0;
            }
            // Une autre note est arrivee : la voix est a jour, plus de doute.
            self.perimee_jusqu = 0;
        }
        note
    }

    fn capture_frame(&self) -> Result<crate::capture::CaptureFrame, String> {
        let lcd = &self.machine.periph.display;
        crate::capture::CaptureFrame::from_rgb565(lcd.width as u32, lcd.height as u32,
            &lcd.vram, lcd.is_enabled)
    }

    fn capture_result(&mut self, text: String) {
        self.status_msg = Some(text.clone());
        self.capture_notice = Some((text, std::time::Instant::now()));
    }

    fn screenshot(&mut self) {
        let frame = match self.capture_frame() {
            Ok(frame) => frame,
            Err(error) => { self.capture_result(error); return; }
        };
        let name = format!("Capybara-{}.png", chrono::Local::now().format("%Y%m%d-%H%M%S"));
        let Some(mut path) = rfd::FileDialog::new().set_file_name(&name)
            .add_filter("PNG screenshot", &["png"]).save_file() else { return; };
        if path.extension().is_none() { path.set_extension("png"); }
        match crate::capture::screenshot_png(&path, &frame, 4) {
            Ok(()) => self.capture_result(format!("{} {}", self.i18n.choisir("Capture enregistree :", "Screenshot saved:"), path.display())),
            Err(error) => self.capture_result(format!("{} {error}", self.i18n.choisir("Screenshot:", "Screenshot:"))),
        }
    }

    fn start_recording(&mut self, format: crate::capture::CaptureFormat) {
        if self.recorder.is_some() { return; }
        let extension = if format == crate::capture::CaptureFormat::Mp4 { "mp4" } else { "gif" };
        let name = format!("Capybara-{}.{}", chrono::Local::now().format("%Y%m%d-%H%M%S"), extension);
        let Some(mut path) = rfd::FileDialog::new().set_file_name(&name)
            .add_filter(extension, &[extension]).save_file() else { return; };
        if path.extension().is_none() { path.set_extension(extension); }
        match self.capture_frame().and_then(|frame| crate::capture::Recorder::start(path, format, frame)) {
            Ok(recorder) => self.recorder = Some(recorder),
            Err(error) => self.capture_result(format!("{} {error}", self.i18n.choisir("Recording:", "Recording:"))),
        }
    }

    fn dessiner_captures(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            if ui.button(self.i18n.choisir("Capture PNG...", "Screenshot PNG...")).clicked() { self.screenshot(); }
            if let Some(recorder) = self.recorder.as_ref() {
                let elapsed = recorder.elapsed().as_secs();
                ui.label(format!("REC {:02}:{:02}", elapsed / 60, elapsed % 60));
                if recorder.is_stopping() {
                    ui.label(self.i18n.choisir("Finalisation...", "Finishing..."));
                } else if ui.button(self.i18n.choisir("Arreter", "Stop recording")).clicked() { recorder.stop(); }
            } else {
                if ui.add_enabled(crate::capture::ffmpeg_available(), egui::Button::new(
                    self.i18n.choisir("Enregistrer MP4...", "Record MP4...")
                )).on_hover_text(self.i18n.choisir("Video et son du jeu. FFmpeg requis.", "Game video and audio. Requires FFmpeg.")).clicked() {
                    self.start_recording(crate::capture::CaptureFormat::Mp4);
                }
                if ui.button(self.i18n.choisir("Enregistrer GIF...", "Record GIF...")).clicked() {
                    self.start_recording(crate::capture::CaptureFormat::Gif);
                }
            }
        });
        if let Some((message, when)) = &self.capture_notice {
            if when.elapsed().as_secs() < 8 { ui.label(egui::RichText::new(message).small()); }
        }
    }

    fn update_capture(&mut self) {
        if self.recorder.is_none() { return; }
        if let Ok(frame) = self.capture_frame() {
            if let Some(recorder) = self.recorder.as_ref() { let _ = recorder.update_frame(&frame); }
        }
        let result = self.recorder.as_mut().and_then(|r| r.poll_completion().map(|result| (r.path().to_owned(), result)));
        if let Some((path, result)) = result {
            self.recorder = None;
            self.capture_result(match result {
                Ok(()) => format!("{} {}", self.i18n.choisir("Video enregistree :", "Recording saved:"), path.display()),
                Err(error) => format!("{} {error}", self.i18n.choisir("Recording:", "Recording:")),
            });
        }
    }

    fn lcd_resolution(&self) -> String {
        let lcd = &self.machine.periph.display;
        format!("{} × {}", lcd.width, lcd.height)
    }

    fn my_lab_sd_controls(&mut self, ui: &mut egui::Ui) {
        if !self.machine.periph.display.my_lab {
            return;
        }
        if ui.button(self.i18n.choisir("Monter un dossier SD…", "Mount SD folder…")).clicked() {
            if let Some(path) = rfd::FileDialog::new().pick_folder() {
                self.mount_my_lab_sd(path);
            }
        }
        if let Some(card) = &self.machine.my_lab_card {
            let path = card.directory.clone();
            ui.label(format!("{} ({} {})", path.file_name().unwrap_or(path.as_os_str()).to_string_lossy(),
                card.read_count, self.i18n.choisir("secteurs lus", "sectors read")))
                .on_hover_text(path.display().to_string());
            if ui.button(self.i18n.choisir("Recharger le dossier", "Refresh SD folder")).clicked() {
                self.mount_my_lab_sd(path);
            }
            if ui.button(self.i18n.choisir("Ejecter la carte SD", "Eject SD card")).clicked() {
                self.machine.my_lab_card = None;
                self.sd_notice = None;
            }
        }
        if let Some(notice) = &self.sd_notice {
            if self.i18n.language() == Language::Zh {
                let titre = self.i18n.choisir("Impossible de monter le dossier SD :", "Could not mount the SD folder:");
                ui.label(format!("{titre} {notice}"));
            } else {
                ui.label(notice);
            }
        }
    }

    fn mount_my_lab_sd(&mut self, path: std::path::PathBuf) {
        match crate::emulator::my_lab_sd::Card::open(path) {
            Ok(card) => {
                self.machine.my_lab_card = Some(card);
                self.sd_notice = None;
            }
            Err(error) => self.sd_notice = Some(error),
        }
    }

    fn lcd_only(&self) -> bool {
        self.screen_only
    }

    fn dessiner_ecran_seul(&mut self, ctx: &Context, ui: &mut egui::Ui, zone: egui::Rect, response: &egui::Response) {
        ui.painter().rect_filled(zone, 0.0, Color32::BLACK);
        let rect = crate::ui::lcd_panel::fit_lcd(zone, &self.machine.periph.display);
        if self.machine.periph.display.is_enabled {
            if let Some(texture) = &self.ecran {
                ui.painter().image(texture.id(), rect,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
            }
        }
        if !egui::Popup::is_any_open(ctx) && response.hovered() {
            for (button, command) in [(egui::PointerButton::Primary, self.souris.primaire),
                (egui::PointerButton::Middle, self.souris.milieu)] {
                let pin = match command {
                        crate::touches::Bouton::A => Some(Machine::BOUTON_A),
                        crate::touches::Bouton::B => Some(Machine::BOUTON_B),
                        crate::touches::Bouton::C => Some(Machine::BOUTON_C),
                        crate::touches::Bouton::Molette => Some(Machine::BOUTON_MOLETTE),
                        _ => None,
                };
                if let Some(pin) = pin {
                    if response.clicked_by(button) { self.presser(pin); }
                    else if ctx.input(|i| i.pointer.button_down(button)) && !response.dragged() { self.maintenir(pin); }
                }
            }
            let crans = crate::ui::lcd_panel::crans_defilement(ctx, true, self.souris);
            if crans != 0 {
                self.tourner_molette(crans);
            }
        }
    }

    /// Recopie la memoire d'ecran de la console dans une texture.
    ///
    /// L'ecran est une texture, pas seize mille rectangles : le tesseler a
    /// chaque image mangeait le temps qui doit aller a l'emulation.
    fn rafraichir_la_texture(&mut self, ctx: &Context) {
        // L'ecran est une texture : la retesseler en seize mille rectangles a
        // chaque image mangeait le temps qui doit aller a l'emulation.
        let d = &self.machine.periph.display;
        if d.dirty || self.ecran.as_ref().is_none_or(|texture| texture.size() != [d.width, d.height]) {
            let mut pixels = Vec::with_capacity(d.width * d.height);
            for &brut in &d.vram {
                let r = (((brut >> 11) & 0x1F) * 255 / 31) as u8;
                let v = (((brut >> 5) & 0x3F) * 255 / 63) as u8;
                let b = ((brut & 0x1F) * 255 / 31) as u8;
                pixels.push(egui::Color32::from_rgb(r, v, b));
        }
            let image = egui::ColorImage {
                size: [d.width, d.height],
                source_size: egui::vec2(d.width as f32, d.height as f32),
                pixels,
            };
            let options = egui::TextureOptions::NEAREST;
            match &mut self.ecran {
                Some(texture) => texture.set(image, options),
                None => {
                    self.ecran = Some(ctx.load_texture("ecran_console", image, options));
            }
        }
            self.machine.periph.display.dirty = false;
            self.publier();
        }
    }

    /// Dessine la coque et envoie ses commandes sur les broches.
    fn dessiner_la_console(&mut self, ctx: &Context, ui: &mut egui::Ui, zone: egui::Rect) {
        self.rendre_console(ctx, ui, zone, None);
    }

    /// Une archive utilise sa propre texture et ne transmet aucune commande.
    fn rendre_console(&mut self, ctx: &Context, ui: &mut egui::Ui, zone: egui::Rect, archive: Option<Option<&egui::TextureHandle>>) {
        let lcd = archive.unwrap_or_else(||self.ecran.as_ref().filter(|_|self.machine.periph.display.is_enabled));
        // Les papiers sont deja composes, masque compris : le panneau n'a plus
        // qu'a les poser.
        let habits = crate::ui::lcd_panel::Habits {
            reglages: &self.fond,
            coque: self.coque_texture.as_ref(),
            papier: self.fond_texture.as_ref(),
            chapeau: self.chapeau_texture.as_ref(),
            masque_impose: !self.fond.masque.is_empty(),
        };
        let boutons = crate::ui::lcd_panel::Enfonces {
                a: self.machine.broche_basse(Machine::BOUTON_A),
                b: self.machine.broche_basse(Machine::BOUTON_B),
                c: self.machine.broche_basse(Machine::BOUTON_C),
                molette: self.machine.broche_basse(Machine::BOUTON_MOLETTE),
                profondeur: if archive.is_some() {0.} else {self.mouvement.profondeur()},
            };
        let angle = if archive.is_some() {0.} else {self.mouvement.angle()};
        let illustration = self.art.choix.as_ref();
        let commandes = if let Some((_,image))=illustration {
            crate::ui::lcd_panel::coque_png(
                ui,
                zone,
                image,
                lcd,
                angle,
                &habits,
                self.souris,
                boutons,
            )
        } else {
            LcdPanel::render(ui, zone, &self.machine.periph.display, self.machine.periph.display.my_lab,
                lcd,self.shell_color,angle,&habits,boutons,self.souris)
        };

        if archive.is_some() { return; }
        self.silhouette = (commandes.contour.clone(), commandes.antenne);

        // Les commandes vont sur les vraies broches : bouton A en P0.9, B en
        // P0.11, C en P0.10, appui de molette en P0.8, encodeur sur P2.0 et
        // P2.1.
        for (broche, etat) in [
            (Machine::BOUTON_A, commandes.bouton_a),
            (Machine::BOUTON_B, commandes.bouton_b),
            (Machine::BOUTON_C, commandes.bouton_c),
            (Machine::BOUTON_MOLETTE, commandes.molette),
        ] {
            // Le pointeur enfonce tient la broche, un clic bref declenche
            // une impulsion assez longue pour que le firmware la voie.
            if etat.maintenu {
                self.maintenir(broche);
            }
            if etat.clique {
                self.presser(broche);
            }
        }
        if self.machine.periph.display.my_lab { return; }
        if commandes.molette_tournee != 0 {
            if commandes.molette_saisie {
                // Le pointeur fournit déjà la position entre les crans.
                self.encodeur.tourner(commandes.molette_tournee);
            } else {
                self.tourner_molette(commandes.molette_tournee);
            }
        }
        let anime = self.mouvement.avancer(
            ctx.input(|i| i.time),
            commandes.molette_saisie,
            commandes.molette_reste,
            commandes.molette.maintenu || boutons.molette,
            commandes.molette.clique,
        );
        if anime { ctx.request_repaint(); }
    }

    /// Dossier ou vit le papier de la console courante.
    ///
    /// Il suit la console et non la partie : sur la vraie machine le papier est
    /// glisse dans la coque, il ne change pas quand le Tamagotchi change.
    fn dossier_du_papier(&self) -> Option<std::path::PathBuf> {
        let empreinte = self.machine.empreinte.as_ref()?;
        Some(crate::emulator::sauvegarde::dossier_du_dump(empreinte))
    }

    /// Relit le papier de la console courante et en refait la texture.
    fn recharger_le_papier(&mut self, ctx: &Context) {
        self.art.relire();
        self.espace.avant = None;
        self.art.choix = None;
        self.fond = crate::gui::fond::Habillage::default();
        self.fond_texture = None;
        self.chapeau_texture = None;
        self.coque_texture = None;
        let Some(dossier) = self.dossier_du_papier() else {
            let defaut = crate::app::illustrations::id_pour_coque(
                self.shell_color,
                self.machine.periph.display.my_lab,
            );
            self.art.charger(ctx, defaut);
            return;
        };
        self.fond = crate::gui::fond::Habillage::lire(&dossier);
        if let Some(c) = ShellColor::TOUTES
            .into_iter()
            .find(|c| c.nom() == self.fond.modele)
        {
            self.shell_color = c;
        }
        let my_lab = self.machine.periph.display.my_lab;
        if let Some(id) = self.fond.illustration_effective(self.machine.edition, my_lab) {
            if !self.art.charger(ctx, &id) {
                let defaut = crate::app::illustrations::id_par_defaut(self.machine.edition, my_lab);
                self.art.charger(ctx, defaut);
            }
        } else {
            self.art.choix = None;
        }
        self.espace.avant = None;
        self.recomposer_les_papiers(ctx);
    }

    /// Recuit les papiers dans leurs textures.
    ///
    /// A appeler des qu'un cadrage change : la transparence est calculee une
    /// fois ici, et non a chaque image.
    fn recomposer_les_papiers(&mut self, ctx: &Context) {
        use crate::gui::fond;
        let Some(dossier) = self.dossier_du_papier() else {
            return;
        };
        let charger = |nom: &str| -> Option<image::RgbaImage> {
            if nom.is_empty() {
                return None;
            }
            fond::charger_image(&dossier.join(nom)).ok()
        };
        let masque = charger(&self.fond.masque);
        let masque_faceplate = self
            .art
            .choix
            .as_ref()
            .and_then(|(_, ill)| ill.animee.as_ref())
            .and_then(|a| a.faceplate_masque.clone());

        self.fond_texture = charger(&self.fond.fichier).map(|papier| {
            let image = if let Some(ref mask_alpha) = masque_faceplate {
                fond::composer_avec_masque_alpha(
                    &papier,
                    &self.fond.papier,
                    mask_alpha,
                    self.fond.papier_opacite,
                    self.fond.papier_brillance,
                )
            } else {
                fond::composer_papier(
                    &papier,
                    &self.fond.papier,
                    masque.as_ref().map(|m| (m, &self.fond.masque_cadrage)),
                    self.fond.papier_opacite,
                    self.fond.papier_brillance,
                )
            };
            ctx.load_texture("papier_coque", image, egui::TextureOptions::LINEAR)
        });

        self.chapeau_texture = charger(&self.fond.chapeau_fichier).map(|papier| {
            let image = fond::composer(&papier, &self.fond.chapeau_cadrage, None);
            ctx.load_texture("papier_chapeau", image, egui::TextureOptions::LINEAR)
        });

        // Le fond de coque n'a pas de masque : c'est la forme de l'oeuf qui le
        // borne, et le masque sert a decouper le papier autour de l'ecran.
        self.coque_texture = charger(&self.fond.coque_fichier).map(|papier| {
            let image = fond::composer(&papier, &self.fond.coque_cadrage, None);
            ctx.load_texture("fond_coque", image, egui::TextureOptions::LINEAR)
        });
    }

    /// Fenetre de saisie du nom d'une nouvelle sauvegarde.
    ///
    /// Elle est dessinee dans tous les modes : le mode jeu n'a pas de panneau
    /// ou loger un champ de texte, et le menu contextuel se referme des qu'on
    /// clique dedans.
    /// Fenetre de confirmation avant d'effacer un emplacement.
    ///
    /// Une sauvegarde effacee ne se recupere pas : elle merite une question,
    /// posee avec le nom sous les yeux.
    fn dessiner_la_suppression(&mut self, ctx: &Context) {
        let Some(nom) = self.suppression_demandee.clone() else {
            return;
        };
        let mut ouverte = true;
        let mut effacer = false;
        let mut annuler = false;
        egui::Window::new(self.i18n.choisir("Supprimer cette sauvegarde", "Delete this save"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .open(&mut ouverte)
            .show(ctx, |ui| {
                ui.strong(self.i18n.t("save.warning"));
                ui.label(egui::RichText::new(&nom).strong());
                ui.label(
                    egui::RichText::new(self.i18n.choisir(
                        "La partie et tous ses points de reprise seront effaces. C'est definitif.",
                        "The game and all its recovery points will be erased. This cannot be undone.",
                    ))
                    .small(),
                );
                ui.horizontal(|ui| {
                    if ui
                        .button(
                            egui::RichText::new(self.i18n.choisir("Supprimer", "Delete"))
                                .color(egui::Color32::from_rgb(240, 140, 130)),
                        )
                        .clicked()
                    {
                        effacer = true;
                    }
                    if ui.button(self.i18n.choisir("Annuler", "Cancel")).clicked() {
                        annuler = true;
                    }
                });
            });

        if effacer {
            self.suppression_demandee = None;
            self.supprimer_l_emplacement(nom);
        } else if annuler || !ouverte {
            self.suppression_demandee = None;
        }
    }

    /// Efface un emplacement, apres confirmation.
    fn supprimer_l_emplacement(&mut self, nom: String) {
        if !self.arreter_partenaire(true) {
            return;
        }
        let Some(empreinte) = self.machine.empreinte.clone() else {
            return;
        };
        // On cesse d'ecrire dedans avant d'effacer : sinon la prochaine
        // sauvegarde automatique le recreerait dans la foulee. La console, elle,
        // continue de tourner : effacer un fichier n'est pas une raison de
        // couper la partie en cours sous les doigts de qui joue. Seule une
        // nouvelle partie redemarre, et elle demande un nom avant.
        let c_etait_la_partie_ouverte = self.emplacement_choisi == nom;
        if c_etait_la_partie_ouverte {
            self.invalider_session();
            self.machine.fermer_sauvegarde();
            self.reprises.fermer();
            self.emplacement_choisi.clear();
        }
        if let Err(e) = crate::emulator::sauvegarde::supprimer_emplacement(&empreinte, &nom) {
            self.status_msg = Some(format!(
                "{} : {}",
                self.i18n.choisir("Suppression impossible", "Could not delete"),
                e
            ));
            return;
        }
        self.rafraichir_emplacements();
        self.status_msg = Some(if c_etait_la_partie_ouverte {
            format!(
                "{} {} {}",
                self.i18n.choisir("Sauvegarde supprimee :", "Save deleted:"),
                nom,
                self.i18n.choisir(
                    ". La console continue de tourner mais plus rien ne l'enregistre : ouvrez un emplacement ou choisissez Nouvelle partie.",
                    ". The console keeps running but nothing is being saved: open a slot or choose New game.",
                )
            )
        } else {
            format!(
                "{} {}",
                self.i18n.choisir("Sauvegarde supprimee :", "Save deleted:"),
                nom
            )
        });
    }

    fn renommer(&mut self, nom: String) {
        if !self.arreter_partenaire(true) {
            return;
        }
        use crate::emulator::sauvegarde as saves;
        let Some(emp) = self.machine.empreinte.clone() else { return; };
        let avant = &self.emplacement_choisi;
        if self.machine.sauvegarde_active.as_ref() != Some(&saves::chemin(&emp, avant))
            || self.machine.ecrire_sauvegarde().is_err() {
            self.espace.erreur = Some(self.i18n.t("save.renamefailed"));
            return;
        }
        if let Err(e) = saves::renommer_emplacement(&saves::dossier_du_dump(&emp), avant, &nom) {
            self.espace.erreur = Some(self.i18n.t(if e.kind()==std::io::ErrorKind::AlreadyExists {
                "save.exists"
            } else { "save.renamefailed" }));
            return;
        }
        self.machine.sauvegarde_active = Some(saves::chemin(&emp, &nom));
        self.reprises.ouvrir(saves::dossier_reprises(&emp, &nom));
        self.espace.apercu=None;
        self.espace.survol=None;
        self.espace.vues.clear();
        self.espace.confirmation = None;
        saves::retenir_emplacement(&emp, &nom);
        self.invalider_session();
        self.emplacement_choisi = nom;
        self.rafraichir_emplacements();
        self.retenir_la_partie();
    }

    fn dessiner_la_saisie(&mut self, ctx: &Context) {
        use ButDeLaSaisie::*;
        let Some(mut nom) = self.saisie_sauvegarde.take() else { return; };
        let mut valider = false;
        let mut annuler = false;
        let titre = self.i18n.t(match self.but_de_la_saisie {
            EnregistrerSous => "save.dup",
            PartieNeuve => "home.new",
            Renommer => "save.rename",
        });
        let modal = egui::Modal::new(egui::Id::new("slot-name")).show(ctx, |ui| {
            ui.set_width((ctx.screen_rect().width()-60.).clamp(110.,300.));
            ui.heading(titre);
            ui.label(self.i18n.t("save.name"));
            let champ = ui.add(egui::TextEdit::singleline(&mut nom).char_limit(64).desired_width(ui.available_width()));
            if !champ.has_focus() { champ.request_focus(); }
            let propre = nettoyer_nom(&nom);
            let existe = self.emplacements.iter().any(|e| e.eq_ignore_ascii_case(&propre))
                || propre.eq_ignore_ascii_case(&self.emplacement_choisi);
            let valide = !propre.is_empty() && !existe && propre == nom.trim();
            if !propre.is_empty() && existe && nom != self.emplacement_choisi {
                ui.label(self.i18n.t("save.exists"));
            } else if propre != nom.trim() {
                ui.label(self.i18n.t("save.invalid"));
            } else if self.but_de_la_saisie == Renommer {
                ui.label(self.i18n.t("save.renamehint"));
            }
            ui.horizontal_wrapped(|ui| {
                let cle = if self.but_de_la_saisie == Renommer {"save.rename"} else {"save.create"};
                valider = ui.add_enabled(valide, egui::Button::new(self.i18n.t(cle))).clicked()
                    || (valide && ui.input(|i|i.key_pressed(egui::Key::Enter)));
                annuler = ui.button(self.i18n.t("save.cancel")).clicked();
            });
        });
        if valider {
            let propre = nettoyer_nom(&nom);
            match self.but_de_la_saisie {
                EnregistrerSous => self.creer_emplacement_depuis_partie_courante(propre),
                PartieNeuve => self.ouvrir_emplacement(propre),
                Renommer => self.renommer(propre),
            }
        } else if !annuler && !modal.should_close() {
            self.saisie_sauvegarde = Some(nom);
        }
    }

    /// Premier nom de partie libre, `partie-2`, `partie-3`, et ainsi de suite.
    ///
    /// Un menu contextuel n'est pas l'endroit ou saisir un nom : on en trouve
    /// un tout seul, et il se renomme depuis le panneau lateral.
    fn nom_de_partie_libre(&self) -> String {
        for numero in 2..1000 {
            let nom = format!("partie-{}", numero);
            if !self.emplacements.iter().any(|e| *e == nom) {
                return nom;
            }
        }
        "partie".to_string()
    }

    /// Pose un point de reprise tout de suite.
    fn poser_un_point(&mut self) {
        if self.reprises.prendre_manuel(&self.machine) {
            self.espace.filtre_jour = None;
            self.espace.calendrier_ouvert = false;
            let msg = self.i18n.t("save.created_ok");
            self.espace.information = Some(msg.clone());
            self.status_msg = Some(msg);
        } else {
            let msg = self.i18n.t(if self.reprises.actif() { "save.fail" } else { "save.no_slot" });
            self.espace.erreur = Some(msg.to_string());
            self.status_msg = Some(msg.to_string());
        }
    }

    /// Adopte un instantane venu d'ailleurs.
    fn importer_un_point(&mut self) {
        let Some(chemin) = rfd::FileDialog::new()
            .add_filter("Instantane", &["tamastate"])
            .set_title(self.i18n.choisir("Importer un instantane", "Import a snapshot"))
            .pick_file()
        else {
            return;
        };
        match self.reprises.adopter(&chemin, &self.machine) {
            Ok(ancien) => {
                let cle = if ancien { "save.legacy" } else { "save.created_ok" };
                self.espace.information = Some(self.i18n.t(cle));
                self.status_msg = self.espace.information.clone();
            }
            Err(cle) => {
                self.espace.erreur = Some(self.i18n.t(cle));
                self.status_msg = self.espace.erreur.clone();
            }
        }
    }

    /// Ecrit l'etat courant de la console dans un fichier choisi.
    ///
    /// Un instantane ne porte que les pages de flash modifiees : il ne veut
    /// rien dire sans son dump, et c'est pour cela qu'il retient le chemin de
    /// celui ci.
    fn exporter_l_etat(&mut self) {
        if self.machine.empreinte.is_none() {
            self.status_msg = Some(self.i18n.choisir("Charge une console avant d'exporter.", "Load a console before exporting.").to_string());
            return;
        }
        let defaut = format!(
            "{}-{}.tamastate",
            if self.emplacement_choisi.is_empty() { "partie" } else { &self.emplacement_choisi },
            chrono::Local::now().format("%Y%m%d-%H%M%S")
        );
        let Some(chemin) = rfd::FileDialog::new()
            .add_filter("Instantane", &["tamastate"])
            .set_file_name(defaut)
            .set_title(self.i18n.choisir("Exporter l'etat de la console", "Export console state"))
            .save_file()
        else {
            return;
        };
        match self.machine.instantane().ecrire(&chemin) {
            Ok(()) => self.status_msg = Some(self.i18n.choisir("Etat exporte.", "State exported.").to_string()),
            Err(e) => self.status_msg = Some(format!("{} : {}", self.i18n.choisir("Export impossible", "Export failed"), e)),
        }
    }

    /// Recopie un point de reprise vers un fichier choisi.
    fn exporter_un_point(&mut self, indice: usize) {
        let Some(source) = self.reprises.chemin_du_point(indice) else {
            return;
        };
        let defaut = self
            .reprises
            .points()
            .get(indice)
            .map(|p| format!("point-{}.tamastate", p.quand.format("%Y%m%d-%H%M%S")))
            .unwrap_or_else(|| "point.tamastate".to_string());
        let Some(cible) = rfd::FileDialog::new()
            .add_filter("Instantane", &["tamastate"])
            .set_file_name(defaut)
            .set_title(self.i18n.choisir("Exporter ce point de reprise", "Export this recovery point"))
            .save_file()
        else {
            return;
        };
        match std::fs::copy(&source, &cible) {
            Ok(_) => self.status_msg = Some(self.i18n.choisir("Point exporte.", "Recovery point exported.").to_string()),
            Err(e) => self.status_msg = Some(format!("{} : {}", self.i18n.choisir("Export impossible", "Export failed"), e)),
        }
    }

    /// Restaure un point de reprise et remet les commandes au repos.
    fn revenir_au_point(&mut self, indice: usize, sync_horloge: bool) {
        self.veille = Default::default();
        self.ancre_allure = None;
        let Some(etat) = self.reprises.restaurer(indice) else {
            self.espace.erreur=Some(self.i18n.t("save.snaperror"));
            self.status_msg = Some(self.i18n.choisir("Point de reprise illisible.", "Unreadable recovery point.").to_string());
            return;
        };
        if !etat.compatible(&self.machine) {
            self.espace.erreur = Some(self.i18n.t("save.incompatible"));
            return;
        }
        if !self.reprises.prendre_maintenant(&self.machine) {
            self.espace.erreur = Some(self.i18n.t("save.fail"));
            return;
        }
        self.reprises.reprendre();
        if self.pause_apres_reprise {
            self.vitesse = 0.0;
        } else if self.vitesse == 0.0 {
            self.vitesse = 1.0;
        }
        self.espace.apercu=None;
        self.espace.survol=None;
        self.espace.credit=None;
        self.espace.secours=false;
        self.espace.confirmation=None;
        let quand = self
            .reprises
            .points()
            .get(indice)
            .map(|p| p.quand.format("%H:%M").to_string())
            .unwrap_or_default();
        self.machine.restaurer(&etat);
        self.invalider_session();
        self.sram_miroir_base = None;
        let horloge_synchro = sync_horloge && self.synchroniser_horloge_apres_restauration();
        self.machine.periph.display.dirty = true;
        self.appuis.clear();
        self.maintenus.clear();
        self.tenus_distants.clear();
        self.encodeur.vider();
        self.historique.vider();
        self.debit_depart = (self.machine.cpu.cycles, std::time::Instant::now());
        self.status_msg = Some(if horloge_synchro {
            self.i18n.t_args("save.restored_synced", &[("time", &quand)])
        } else {
            format!("{} {}.", self.i18n.choisir("Console revenue a", "Console restored to"), quand)
        });
        if etat.empreinte.is_none() {
            self.espace.information = Some(self.i18n.t("save.legacy"));
        } else if horloge_synchro {
            self.espace.information = self.status_msg.clone();
        }
    }

    fn dessiner_langue(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(self.i18n.choisir("Langue :", "Language:"));
            for (langue, nom) in [(Language::Fr, "FR"), (Language::En, "EN"), (Language::Zh, "中文")] {
                if ui
                    .selectable_label(self.i18n.language() == langue, nom)
                    .clicked()
                {
                    self.changer_langue(langue);
                }
            }
        });
    }

    fn bouton_machines(&mut self, ui: &mut egui::Ui) {
        if ui.button(self.i18n.choisir("Machines…", "Machines…")).clicked() {
            self.machines_open = true;
            if ui
                .stack()
                .iter()
                .any(|stack| stack.info.kind == Some(egui::UiKind::Menu))
            {
                ui.close_kind(egui::UiKind::Menu);
            }
        }
    }

    fn dessiner_machines(&mut self, ctx: &Context) {
        if !self.machines_open {
            return;
        }
        let available = ctx.screen_rect().size();
        let dialog_size = egui::vec2(360.0, 320.0);
        if self.mode == Mode::Jeu && self.lcd_only()
            && (available.x < dialog_size.x || available.y < dialog_size.y)
            && self.machines_previous_size.is_none()
        {
            self.machines_previous_size = Some(available);
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(available.max(dialog_size)));
        }
        let mut open = !ctx.input(|input| input.key_pressed(egui::Key::Escape));
        egui::Window::new(self.i18n.choisir("Machines", "Machines"))
            .id(egui::Id::new("Machines"))
            .open(&mut open).collapsible(false).show(ctx, |ui| {
            ui.label(self.machine_profile.as_deref().unwrap_or(self.i18n.choisir("Principale", "Main")));
            ui.label(self.i18n.choisir("Nom : lettres minuscules, chiffres ou tirets", "Name: lowercase letters, digits or hyphens"));
            ui.text_edit_singleline(&mut self.machine_name_input);
            if ui.button(self.i18n.choisir("Ouvrir une machine", "Open machine")).clicked() {
                let name = self.machine_name_input.trim();
                self.machine_notice = match std::env::current_exe().and_then(|exe| {
                    std::process::Command::new(exe).arg(format!("--machine={name}")).spawn()
                }) {
                    Ok(mut child) => {
                        std::thread::spawn(move || { let _ = child.wait(); });
                        None
                    }
                    Err(error) => Some(error.to_string()),
                };
            }
            ui.separator();
            ui.label("UART");
            if let Some(port) = self.uart_bridge.machine_listening_port() {
                ui.label(format!("{} {port}", self.i18n.choisir("En attente sur le port", "Waiting on port")));
                if ui.button(self.i18n.choisir("Copier le port", "Copy port")).clicked() {
                    ui.ctx().copy_text(port.to_string());
                }
            } else if self.uart_bridge.machine_connected() {
                ui.label(self.i18n.choisir("Machine connectee", "Machine connected"));
            } else if self.uart_bridge.is_connected {
                ui.label(&self.uart_bridge.port_name);
            } else {
                if ui.button(self.i18n.choisir("Attendre une machine", "Listen for machine")).clicked() {
                    self.machine_notice = self.uart_bridge.listen_for_machine().err().map(|e| e.to_string());
                }
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.peer_port_input)
                        .hint_text(self.i18n.choisir("Port de l'autre machine", "Other machine's port"))
                        .desired_width(128.0));
                    let port = self.peer_port_input.trim().parse::<u16>().ok().filter(|&port| port != 0);
                    if ui.add_enabled(port.is_some(), egui::Button::new(self.i18n.choisir("Connecter", "Connect"))).clicked() {
                        if let Some(port) = port {
                            self.machine_notice = match self.uart_bridge.connect_to_machine(port) {
                                Ok(()) => {
                                    self.machine.periph.uart.vider_la_ligne();
                                    None
                                }
                                Err(error) => Some(error.to_string()),
                            };
                        }
                    }
                });
            }
            if (self.uart_bridge.is_connected || self.uart_bridge.machine_listening_port().is_some())
                && ui.button(self.i18n.choisir("Deconnecter", "Disconnect")).clicked()
            {
                self.uart_bridge.disconnect();
                self.machine.periph.uart.vider_la_ligne();
            }
            if let Some(error) = self.machine_notice.as_ref().or(self.uart_bridge.last_error.as_ref()) {
                ui.label(error);
            }
        });
        self.machines_open = open;
        if !open {
            if let Some(size) = self.machines_previous_size.take() {
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
            }
        }
    }

    /// Pose la fenetre pour le mode courant, une seule fois par changement.
    fn appliquer_le_mode(&mut self, ctx: &Context) {
        use egui::ViewportCommand as Cmd;
        if self.mode_applique == Some(self.mode) {
            return;
        }
        let meme_fenetre = matches!(self.mode_applique,Some(Mode::Accueil|Mode::Inspection)) && self.mode!=Mode::Jeu;
        self.mode_applique = Some(self.mode);
        self.retenir_la_partie();
        if meme_fenetre { return; }
        let screen = self.mode == Mode::Jeu && self.lcd_only();
        let lcd = &self.machine.periph.display;
        let native = egui::vec2(lcd.width as f32, lcd.height as f32);
        let min_size = if screen { native } else if self.mode == Mode::Jeu { egui::vec2(300.0, 380.0) } else {egui::vec2(340.,400.)};
        ctx.send_viewport_cmd(Cmd::MinInnerSize(min_size));
        let mut title = if self.machine.empreinte.is_some() {
            format!("{} · Capybara", self.lcd_resolution())
        } else {
            "Capybara".to_owned()
        };
        if let Some(profile) = &self.machine_profile {
            title.push_str(&format!(" · {profile}"));
        }
        ctx.send_viewport_cmd(Cmd::Title(title));
        match self.mode {
            Mode::Jeu => {
                // Sous macOS, une fenetre transparente garde une barre de titre
                // transparente des que les decorations sont actives. On ne
                // garde la transparence qu'en mode coque decoupee.
                #[cfg(target_os = "macos")]
                ctx.send_viewport_cmd(Cmd::Transparent(!self.lcd_only() && self.fond_transparent));
                // Le mode coque reste decoupe, l'ecran seul garde le cadre systeme.
                ctx.send_viewport_cmd(Cmd::Decorations(self.lcd_only()));
                ctx.send_viewport_cmd(Cmd::WindowLevel(if self.toujours_devant {
                    egui::viewport::WindowLevel::AlwaysOnTop
                } else {
                    egui::viewport::WindowLevel::Normal
                }));
                // Forme de la console : 6,5 sur 7,5, plus le debord de la
                // molette. La fenetre est donc presque carree.
                let z = self.zoom_jeu.clamp(0.5, 3.0);
                let size = if self.lcd_only() {
                    native * f32::from(self.screen_scale)
                } else {
                    egui::vec2(430.0, 450.0) * z
                };
                ctx.send_viewport_cmd(Cmd::InnerSize(size));
            }
            Mode::Inspection | Mode::Accueil => {
                #[cfg(target_os = "macos")]
                ctx.send_viewport_cmd(Cmd::Transparent(false));
                ctx.send_viewport_cmd(Cmd::Decorations(true));
                ctx.send_viewport_cmd(Cmd::WindowLevel(egui::viewport::WindowLevel::Normal));
                let dispo=ctx.input(|i|i.viewport().monitor_size).unwrap_or(egui::vec2(1200.,900.));
                let size=self.espace.taille.unwrap_or(egui::vec2(1060.,740.)).min(dispo*0.9);
                ctx.send_viewport_cmd(Cmd::InnerSize(size));
            }
        }
    }

    /// Decoupe la fenetre a la forme de la coque, sous Windows.
    ///
    /// C'est le systeme qui clippe : il ne dessine pas ce qui tombe hors de la
    /// region, et aucune carte graphique n'intervient. C'est le seul chemin qui
    /// marche partout.
    ///
    /// Les deux autres ont ete essayes et ne peuvent pas aboutir. La couleur de
    /// transparence exige une fenetre en couches, incompatible avec la chaine
    /// d'echange en mode flip qu'utilise wgpu. Et la composition par pixel
    /// depend du pilote : certaines cartes ne l'annoncent pas, meme sous
    /// Vulkan, et le mode jeu se retrouve dans un carre noir.
    ///
    /// La contrepartie est que la decoupe est nette : le contour perd le
    /// lissage qu'il a sur une machine ou la transparence marche.
    #[cfg(target_os = "windows")]
    fn decouper_la_fenetre(&mut self, ctx: &Context, frame: &eframe::Frame) {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};

        let actif = self.couleur_cle_active && self.mode == Mode::Jeu && !self.lcd_only();
        let (contour, antenne) = &self.silhouette;
        // Une empreinte de la geometrie : inutile de refaire la region tant que
        // la coque n'a ni bouge ni change de taille.
        let empreinte = if actif && contour.len() >= 3 {
            let p = |v: f32| (v * 8.0) as i64 as u64;
            let mut e = p(contour[0].x)
                ^ p(contour[contour.len() / 2].y).rotate_left(17)
                ^ p(antenne.max.x).rotate_left(33)
                ^ (contour.len() as u64).rotate_left(51)
                ^ p(ctx.pixels_per_point()).rotate_left(7);
            for r in &self.menus_ouverts {
                e ^= p(r.min.x).rotate_left(5)
                    ^ p(r.min.y).rotate_left(11)
                    ^ p(r.max.x).rotate_left(23)
                    ^ p(r.max.y).rotate_left(41);
            }
            e
        } else {
            0
        };
        if self.decoupe_posee == Some((actif, empreinte)) {
            return;
        }

        let Ok(poignee) = frame.window_handle() else {
            return;
        };
        let RawWindowHandle::Win32(w) = poignee.as_raw() else {
            return;
        };
        let hwnd = w.hwnd.get() as isize;

        #[link(name = "gdi32")]
        extern "system" {
            fn CreatePolygonRgn(points: *const i32, nombre: i32, mode: i32) -> isize;
            fn CreateRoundRectRgn(g: i32, h: i32, d: i32, b: i32, l: i32, t: i32) -> isize;
            fn CreateRectRgn(g: i32, h: i32, d: i32, b: i32) -> isize;
            fn CombineRgn(sortie: isize, a: isize, b: isize, mode: i32) -> i32;
            fn DeleteObject(objet: isize) -> i32;
        }
        #[link(name = "user32")]
        extern "system" {
            fn SetWindowRgn(hwnd: isize, region: isize, redessiner: i32) -> i32;
        }
        const ALTERNATE: i32 = 1;
        const RGN_OR: i32 = 2;

        if !actif || contour.len() < 3 {
            // Region nulle : la fenetre redevient rectangulaire.
            unsafe {
                SetWindowRgn(hwnd, 0, 1);
            }
            self.decoupe_posee = Some((actif, empreinte));
            return;
        }

        // Les points sont en points d'interface, la region en pixels.
        let echelle = ctx.pixels_per_point();
        let mut sommets: Vec<i32> = Vec::with_capacity(contour.len() * 2);
        for p in contour {
            sommets.push((p.x * echelle).round() as i32);
            sommets.push((p.y * echelle).round() as i32);
        }

        unsafe {
            let oeuf = CreatePolygonRgn(sommets.as_ptr(), contour.len() as i32, ALTERNATE);
            if oeuf == 0 {
                return;
            }
            let e = |v: f32| (v * echelle).round() as i32;
            // La roue deborde a droite de l'oeuf. Son arrondi suit celui du
            // dessin, et une marge d'un pixel evite un lisere sombre au
            // raccord avec la coque.
            if antenne.is_positive() {
                let arrondi = e(antenne.width() * 0.72).max(2);
                let roue = CreateRoundRectRgn(
                    e(antenne.min.x) - 1,
                    e(antenne.min.y) - 1,
                    e(antenne.max.x) + 2,
                    e(antenne.max.y) + 2,
                    arrondi,
                    arrondi,
                );
                if roue != 0 {
                    CombineRgn(oeuf, oeuf, roue, RGN_OR);
                    DeleteObject(roue);
                }
            }
            // Les menus, eux, ont des angles droits.
            for r in &self.menus_ouverts {
                let bloc = CreateRectRgn(
                    e(r.min.x) - 1,
                    e(r.min.y) - 1,
                    e(r.max.x) + 2,
                    e(r.max.y) + 2,
                );
                if bloc != 0 {
                    CombineRgn(oeuf, oeuf, bloc, RGN_OR);
                    DeleteObject(bloc);
                }
            }
            // La fenetre prend la region a sa charge : ne pas la detruire.
            SetWindowRgn(hwnd, oeuf, 1);
        }
        self.decoupe_posee = Some((actif, empreinte));
    }

    /// Lance la recherche de la cle sur le dump charge.
    ///
    /// Rien ne se passe si une recherche tourne deja ou si aucun dump n'est
    /// charge : la fonction est appelee aussi bien par le bouton que par
    /// l'import, et deux recherches en parallele ne serviraient a rien.
    fn demarrer_la_recherche_de_cle(&mut self) {
        use std::sync::atomic::{AtomicBool, AtomicU64};
        use std::sync::Arc;
        let dump = self.load_path_input.clone();
        if self.recherche_cle.is_some() || dump.is_empty() {
            return;
        }
        let avancement = Arc::new(AtomicU64::new(0));
        let arret = Arc::new(AtomicBool::new(false));
        let (envoi, reception) = std::sync::mpsc::channel();
        let a = Arc::clone(&avancement);
        let s = Arc::clone(&arret);
        std::thread::spawn(move || {
            let trouvee = std::fs::read(&dump).ok().and_then(|buf| {
                let fils =
                    std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
                crate::emulator::sonix::recherche_cle::chercher(&buf, fils, a, s)
            });
            let _ = envoi.send(trouvee);
        });
        self.depart_recherche = std::time::Instant::now();
        self.recherche_cle = Some((avancement, arret, reception));
    }

    /// Champ de la cle de la puce.
    ///
    /// Sans elle un dump chiffre ne demarre pas. Elle n'etait fournissable que
    /// par une variable d'environnement, qui ne survit pas a un double-clic, ou
    /// par un fichier a poser a la main : autant dire pas du tout pour qui
    /// ouvre le logiciel pour la premiere fois.
    fn dessiner_la_cle(&mut self, ui: &mut egui::Ui) {
        let connue = crate::emulator::sauvegarde::lire_cle_commune().is_some();
        ui.horizontal_wrapped(|ui| {
            ui.label(self.i18n.choisir("Cle de la puce :", "Device key:"));
            ui.add(
                egui::TextEdit::singleline(&mut self.saisie_cle)
                    .desired_width(120.0)
                    .hint_text("5AAF34FB"),
            );
            if ui.button(self.i18n.choisir("Enregistrer", "Save")).clicked() {
                let saisie = self.saisie_cle.clone();
                match crate::emulator::sauvegarde::ecrire_cle_commune(&saisie) {
                    Ok(()) => {
                        self.status_msg = Some(
                            self.i18n
                                .choisir("Cle enregistree. Rechargez le dump.", "Key saved. Load the dump again.")
                                .to_string(),
                        );
                        // Le dump deja charge est relu tout de suite : sans
                        // cela il faudrait deviner qu'il faut le recharger.
                        let chemin = self.load_path_input.clone();
                        if !chemin.is_empty() {
                            self.load_firmware(std::path::PathBuf::from(chemin));
                        }
                    }
                    Err(e) => {
                        self.status_msg = Some(format!(
                            "{} : {}",
                            self.i18n.choisir("Cle refusee", "Key rejected"),
                            e
                        ))
                    }
                }
            }
            if connue {
                ui.label(
                    egui::RichText::new(self.i18n.choisir("enregistree", "saved"))
                        .small()
                        .color(egui::Color32::from_rgb(140, 220, 150)),
                );
            }
        });

        // La cle se retrouve depuis le dump lui meme. La cle AES est en clair
        // dans la table de chargement ; le seul secret est la deviceKey, trente
        // deux bits, qui ne sert qu'a masquer un IV. Quatre milliards de
        // candidats, deux blocs chacun, et la table des vecteurs du coeur pour
        // dire lequel est le bon. Rien de la cle n'est ecrit dans le logiciel :
        // c'est votre dump qui rend la sienne.
        let en_cours = self.recherche_cle.is_some();
        if !en_cours {
            let dump = self.load_path_input.clone();
            if ui
                .add_enabled(
                    !dump.is_empty(),
                    egui::Button::new(self.i18n.choisir(
                        "Chercher la cle dans le dump",
                        "Find the key in the dump",
                    )),
                )
                .on_hover_text(self.i18n.choisir(
                    "La cle se deduit de votre propre dump, en une minute environ. Rien n'est telecharge et rien n'est fourni.",
                    "The key is worked out from your own dump, in about a minute. Nothing is downloaded and nothing is supplied.",
                ))
                .clicked()
            {
                self.demarrer_la_recherche_de_cle();
            }
        } else if let Some((avancement, arret, _)) = &self.recherche_cle {
            use std::sync::atomic::Ordering;
            let essayes = avancement.load(Ordering::Relaxed);
            let part = (essayes as f64 / 4_294_967_296.0).clamp(0.0, 1.0);
            let ecoule = self.depart_recherche.elapsed().as_secs_f64();
            // Le reste s'estime sur la cadence deja tenue. La cle peut tomber
            // bien avant la fin : elle est cherchee dans l'ordre, pas au hasard.
            let restant = if part > 0.02 { ecoule * (1.0 - part) / part } else { 0.0 };
            ui.label(
                egui::RichText::new(self.i18n.choisir(
                    "Recherche de la cle dans votre dump. La console demarrera toute seule des qu'elle est trouvee.",
                    "Looking for the key in your dump. The console will start on its own once it is found.",
                ))
                .small(),
            );
            ui.add(
                egui::ProgressBar::new(part as f32)
                    .desired_width(240.0)
                    .text(if restant > 1.0 {
                        format!(
                            "{:.0} %   {} {:.0} s",
                            part * 100.0,
                            self.i18n.choisir("au plus", "at most"),
                            restant
                        )
                    } else {
                        format!("{:.0} %", part * 100.0)
                    }),
            );
            if ui.small_button(self.i18n.choisir("Arreter", "Stop")).clicked() {
                arret.store(true, Ordering::Relaxed);
            }
            // Sans cela la jauge ne bougerait qu'au prochain evenement.
            ui.ctx().request_repaint();
        }

        ui.label(
            egui::RichText::new(self.i18n.choisir(
                "Elle est gravee dans les fusibles de votre console et se lit en SWD. Elle n'est ni fournie ni distribuee.",
                "It is burned into your console's fuses and read over SWD. It is neither shipped nor distributed.",
            ))
            .small()
            .color(egui::Color32::GRAY),
        );
    }

    /// Mode jeu : la console seule, decoupee, deplacable sur le bureau.
    fn dessiner_jeu(&mut self, ctx: &Context) {
        CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                let zone = ui.available_rect_before_wrap();

                // Le fond sert de poignee. Il est alloue avant la console pour
                // que les boutons et l'ecran gardent la priorite du pointeur :
                // egui donne la main au dernier element pose.
                // Les menus vivent dans la meme fenetre que la coque : sans
                // les ajouter a la decoupe, la region les tranche au bord de
                // l'oeuf et il n'en reste qu'un morceau.
                self.menus_ouverts = ctx.memory(|m| {
                    m.areas()
                        .visible_layer_ids()
                        .into_iter()
                        .filter(|couche| couche.order != egui::Order::Background)
                        .filter_map(|couche| m.area_rect(couche.id))
                        .filter(|r| r.is_positive())
                        .collect()
                });

                let fond = ui.allocate_rect(zone, egui::Sense::click_and_drag());
                if fond.drag_started() && !self.lcd_only() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }


                self.rafraichir_la_texture(ctx);
                if self.lcd_only() {
                    self.dessiner_ecran_seul(ctx, ui, zone, &fond);
                } else {
                    self.dessiner_la_console(ctx, ui, zone);
                }

                egui::Popup::context_menu(&fond)
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui|{
                    ui.set_width((zone.width()-16.).clamp(278.,296.));
                    ui.spacing_mut().item_spacing=egui::vec2(5.,4.);
                    ui.spacing_mut().button_padding=egui::vec2(7.,4.);
                    ui.spacing_mut().interact_size.y=22.;
                    self.barre_menu_jeu(ui);
                    ui.separator();
                    egui::ScrollArea::vertical().max_height((zone.height()-62.).max(60.)).show(ui,|ui|{
                        self.menu_jeu(ui);
                    });
                });
            });
    }
}

impl eframe::App for TamagotchiApp {
    /// Derniere recopie avant de fermer la fenetre.
    ///
    /// L'ecriture periodique est espacee d'une seconde : sans ce dernier
    /// passage, la derniere sauvegarde du jeu pourrait rester en memoire.
    fn on_exit(&mut self) {
        if let Some(recorder) = &mut self.recorder { let _ = recorder.finish(); }
        if let Some(e) = self.enregistreur.take() {
            e.terminer(&self.machine);
        }
        self.arreter_partenaire(true);
        self.uart_bridge.disconnect();
        let _ = self.machine.ecrire_sauvegarde();
        // Les reglages de son ont pu changer sans qu'on ouvre d'emplacement :
        // c'est ici qu'ils sont surs d'etre retenus.
        self.retenir_la_partie();
        if let Some(position) = self.last_window_position {
            crate::window_position::save(position);
        }
    }

    /// Fond de la fenetre. Transparent en mode jeu : c'est ce qui decoupe la
    /// coque sur le bureau, le reste de la surface ne peignant rien.
    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        // Un fond transparent que la carte refuse de composer devient un carre
        // noir. Mieux vaut alors une fenetre ordinaire qu'un trou : le reglage
        // permet de retomber dessus sans rien deviner.
        if self.mode == Mode::Jeu && self.fond_transparent && !self.lcd_only() {
            [0.0, 0.0, 0.0, 0.0]
        } else {
            visuals.panel_fill.to_normalized_gamma_f32()
        }
    }

    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        if self.reprises.prendre_erreur() {
            self.espace.erreur = Some(self.i18n.t("save.journal_error"));
            self.status_msg = self.espace.erreur.clone();
        }
        if ctx.input(|i| i.viewport().close_requested())
            && (!self.arreter_partenaire(true) || self.machine.ecrire_sauvegarde().is_err())
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            if self.partenaire.is_none() {
                self.espace.erreur = Some(self.i18n.t("save.write_error"));
            }
            self.vitesse = 0.;
            return;
        }
        if let Some(rect) = ctx.input(|input| input.viewport().outer_rect) {
           self.last_window_position = Some(rect.min);
        }
        let now = std::time::Instant::now();
        // Les papiers sont relus avant tout dessin. Liberes plus tard dans la
        // meme image, leurs anciennes textures seraient detruites alors que le
        // rendu en cours les reference encore, et wgpu rejette la soumission.
        if self.papier_a_relire {
            self.papier_a_relire = false;
            self.recharger_le_papier(ctx);
        }
        #[cfg(target_os = "windows")]
        self.decouper_la_fenetre(ctx, _frame);
        // Resultat de la recherche de cle, s'il est arrive.
        if let Some((_, _, reception)) = &self.recherche_cle {
            if let Ok(resultat) = reception.try_recv() {
                self.recherche_cle = None;
                match resultat {
                    Some(cle) => {
                        let texte = format!("{cle:08X}");
                        self.saisie_cle = texte.clone();
                        // A cote de son dump, pas seulement dans le fichier
                        // commun : un dump importe plus tard peut avoir une
                        // autre cle, et ecraser la commune rendrait le premier
                        // illisible.
                        let dump = std::path::PathBuf::from(&self.load_path_input);
                        let _ = crate::emulator::sauvegarde::ecrire_cle_du_dump(&dump, &texte);
                        self.status_msg = Some(format!(
                            "{} {}",
                            self.i18n.choisir("Cle trouvee :", "Key found:"),
                            texte
                        ));
                        let chemin = self.load_path_input.clone();
                        if !chemin.is_empty() {
                            self.load_firmware(std::path::PathBuf::from(chemin));
                        }
                    }
                    None => {
                        self.status_msg = Some(
                            self.i18n
                                .choisir(
                                    "Aucune cle ne convient pour ce dump.",
                                    "No key fits this dump.",
                                )
                                .to_string(),
                        )
                    }
                }
            }
        }
        // Resultat de la recherche de cle, s'il est arrive.
        if let Some((_, _, reception)) = &self.recherche_cle {
            if let Ok(resultat) = reception.try_recv() {
                self.recherche_cle = None;
                match resultat {
                    Some(cle) => {
                        let texte = format!("{cle:08X}");
                        self.saisie_cle = texte.clone();
                        let _ = crate::emulator::sauvegarde::ecrire_cle_commune(&texte);
                        self.status_msg = Some(format!(
                            "{} {}",
                            self.i18n.choisir("Cle trouvee :", "Key found:"),
                            texte
                        ));
                        let chemin = self.load_path_input.clone();
                        if !chemin.is_empty() {
                            self.load_firmware(std::path::PathBuf::from(chemin));
                        }
                    }
                    None => {
                        self.status_msg = Some(
                            self.i18n
                                .choisir(
                                    "Aucune cle ne convient pour ce dump.",
                                    "No key fits this dump.",
                                )
                                .to_string(),
                        )
                    }
                }
            }
        }
        if let Some(action) = self.tray.as_ref().and_then(|tray| tray.action()) {
            match action {
                crate::tray::ActionTray::Afficher => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                crate::tray::ActionTray::Reduire => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                }
                crate::tray::ActionTray::Quitter => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
        // Fermer ferme. La fenetre se cachait ici au lieu de se fermer, en
        // comptant sur l'icone de la zone de notification pour la faire
        // revenir ou quitter. Mais une fenetre invisible ne recoit plus de
        // demandes de dessin : cette methode cessait d'etre appelee, le choix
        // du menu de l'icone n'etait jamais relu, et l'application devenait
        // infermable. L'icone reste, elle met la fenetre au premier plan ou
        // quitte, et la fenetre ne disparait plus sous le tapis.
        let diagnostic_uart = self.mode == Mode::Inspection && self.onglet == Onglet::Uart;
        self.machine.regler_diagnostic_uart(diagnostic_uart);
        self.uart_bridge.regler_diagnostic(diagnostic_uart);
        let _dt = (now - self.last_frame_time).as_secs_f32().min(0.1);
        self.last_frame_time = now;

        if self.recherche_cle.is_some() || self.recorder.is_some() || self.port_web.is_some() || self.uart_bridge.is_connected {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }

        // 1. Entrees. Une touche tenue tient la broche basse aussi longtemps
        //    qu'elle reste enfoncee : c'est ce que le jeu attend pour son appui
        //    long, celui qui ouvre le menu principal.
        //
        // La console ne doit rien entendre pendant qu'un menu ou un champ de
        // saisie est ouvert : taper un nom de partie appuyait sur A et sur C,
        // et derouler le menu du clic droit faisait tourner la molette.
        let mut interface_occupee = self.mode == Mode::Accueil || ctx.wants_keyboard_input()
            || self.machines_open
            || self.saisie_sauvegarde.is_some()
            || self.suppression_demandee.is_some()
            || egui::Popup::is_any_open(ctx)
            || !ctx.input(|i| i.focused);
        if interface_occupee {
            // Les broches tenues sont relachees : sans cela un bouton reste
            // enfonce au moment ou le menu s'ouvre le resterait pour toujours.
            self.maintenus.clear();
            self.appliquer_entrees();
        }
        // Une touche attendue pour un remappage est prise ici, avant que le
        // reste ne la lise : sans cela, la frappe qui choisit le bouton A
        // appuierait aussi dessus.
        if let Some(commande) = self.capture_touche {
            let frappee = ctx.input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::Key { key, pressed: true, .. } => Some(*key),
                    _ => None,
                })
            });
            if let Some(touche) = frappee {
                self.capture_touche = None;
                if touche != Key::Escape {
                    self.touches.ajouter(commande, touche);
                    self.retenir_la_partie();
                }
            }
            interface_occupee = true;
        }
        let key_f10 = !interface_occupee && ctx.input(|i| i.key_pressed(Key::F10));
        // Fleche haut tourne vers la droite, fleche bas vers la gauche, comme
        // la molette de la console.
        let molette = if interface_occupee {
            0
        } else {
            let droite = self.touches.cles(crate::touches::Commande::TournerDroite);
            let gauche = self.touches.cles(crate::touches::Commande::TournerGauche);
            ctx.input(|i| {
                (droite.iter().any(|k| i.key_pressed(*k)) as i32)
                    - (gauche.iter().any(|k| i.key_pressed(*k)) as i32)
            })
        };
        // Chaque touche tient sa broche tant qu'elle est enfoncee, et plusieurs
        // touches tenues ensemble donnent les combinaisons de la console :
        // molette maintenue plus B pour le menu special, A plus C pour la
        // remise a zero.
        let touches = [
            (Machine::BOUTON_A, crate::touches::Commande::BoutonA),
            (Machine::BOUTON_B, crate::touches::Commande::BoutonB),
            (Machine::BOUTON_C, crate::touches::Commande::BoutonC),
            (Machine::BOUTON_MOLETTE, crate::touches::Commande::Molette),
        ];
        for (broche, commande) in touches {
            let keys = self.touches.cles(commande);
            if !interface_occupee && ctx.input(|i| keys.iter().any(|k| i.key_down(*k))) {
                self.maintenir(broche);
            }
        }
        if molette != 0 {
            self.tourner_molette(molette);
        }

        if key_f10 {
            self.machine.is_running = false;
            self.machine.step();
        }

        // 2. Avance de l'emulation, bornee en temps pour que l'interface reste
        //    reactive. Le coeur tourne a environ dix-neuf millions de pas par
        //    seconde, soit un cinquieme de la console.
        // Commandes venues du navigateur : elles passent par les memes broches
        // que la fenetre.
        let recues: Vec<crate::web::Commande> = {
            let mut partage = self.partage.lock().unwrap();
            std::mem::take(&mut partage.commandes)
        };
        let commande_web_recue = !recues.is_empty();
        for commande in recues {
            match commande {
                crate::web::Commande::Presser(broche) => self.presser(broche),
                // Le navigateur ne peut pas repeter son maintien a chaque image :
                // il annonce le debut et la fin, et c'est nous qui tenons entre
                // les deux.
                crate::web::Commande::Tenir(broche, true) => {
                    self.tenus_distants.insert(broche);
                }
                crate::web::Commande::Tenir(broche, false) => {
                    self.tenus_distants.remove(&broche);
                }
                crate::web::Commande::Long(broche, secondes) => {
                    self.presser_duree(broche, Self::SECONDE_CONSOLE * secondes as u64);
                }
                crate::web::Commande::Tourner(sens) => self.tourner_molette(sens),
                crate::web::Commande::Reculer => self.reculer(),
                crate::web::Commande::Charger(chemin) => {
                    self.load_firmware(std::path::PathBuf::from(chemin));
                }
                crate::web::Commande::Vitesse(ms) => self.budget_ms = ms,
                crate::web::Commande::Temps(pourcent) => {
                    self.vitesse = pourcent.min(400) as f32 / 100.0;
                    self.ancre_allure = None;
                }
                crate::web::Commande::Son(actif) => {
                    self.audio.enabled = actif;
                    if !actif {
                        self.audio.silence_buzzer();
                    }
                    self.retenir_la_partie();
                }
                crate::web::Commande::Volume(volume) => {
                    self.audio.volume = volume.min(100) as f32 / 100.0;
                    self.retenir_la_partie();
                }
                crate::web::Commande::SauverEtat(chemin) => {
                    let etat = self.machine.instantane();
                    self.status_msg = Some(match etat.ecrire(std::path::Path::new(&chemin)) {
                        Ok(()) => format!(
                            "{} {}",
                            self.i18n.choisir("Etat ecrit dans", "State written to"),
                            chemin
                        ),
                        Err(e) => format!(
                            "{} : {}",
                            self.i18n.choisir("Ecriture impossible", "Write failed"),
                            e
                        ),
                    });
                }
                crate::web::Commande::ChargerEtat(chemin) => {
                    self.status_msg =
                        Some(self.restaurer_fichier(std::path::Path::new(&chemin)));
                }
            }
        }
        // Quand l'emulation est en pause, aucune nouvelle trame d'ecran ne
        // vient republier les reglages. Une commande web doit pourtant voir
        // son nouvel etat des la requete suivante.
        if commande_web_recue {
            self.publier();
        }
        for broche in self.tenus_distants.clone() {
            self.maintenir(broche);
        }

        self.suivre_l_enregistrement();
        // Seul le mode temps réel suit la montre pendant une suspension.
        if let Some(duree) = self.veille.intervalle(
            std::time::SystemTime::now(), self.machine.is_running && self.vitesse == 1.0,
        ) {
            self.machine.periph.snsys.avancer_horloge(duree);
            self.ancre_allure = None;
            if let Some(e) = self.enregistreur.as_mut() {
                e.horloge(duree);
            }
        }
        self.appliquer_entrees();
        // Les octets deja arrives sont remis au controleur avant sa tranche
        // d'execution. Le port reste non bloquant, donc une liaison silencieuse
        // ne ralentit pas l'emulation.
        self.uart_bridge.poll_serial(&mut self.machine.periph.uart);
        let debut_emulation = std::time::Instant::now();
        if self.machine.is_running && self.vitesse > 0.0 {
            let debut = std::time::Instant::now();
            let limite =
                std::time::Duration::from_millis(budget_d_une_image(self.budget_ms, self.vitesse));
            // Une seconde de console vaut 96 millions de cycles : c'est ce que
            // le firmware declare en armant son SysTick a 95999 pour une
            // milliseconde.
            let par_seconde =
                crate::emulator::peripherals::snsys::CYCLES_PAR_SECONDE as f64;
            let cible = if self.vitesse.is_finite() {
                self.cible_de_l_allure(debut, par_seconde)
            } else {
                self.ancre_allure = None;
                f64::INFINITY
            };
            let mut avant = self.machine.cpu.cycles;
            while (self.cycles_emules as f64) < cible && debut.elapsed() < limite {
                // Les broches sont relues avant chaque appel : l'encodeur les
                // change entre deux appels, pas seulement en debut d'image.
                if let Some(e) = self.enregistreur.as_mut() {
                    e.entrees(crate::emulator::enregistrement::masque_des_broches(&self.machine));
                }
                let resultat = self.machine.run_frame();
                if let Some(e) = self.enregistreur.as_mut() {
                    e.trame(&self.machine);
                }
                let apres = self.machine.cpu.cycles;
                self.cycles_emules += avance_du_coeur(avant, apres);
                // Les phases d'un cran durent quelques millisecondes de
                // console, une image en dure seize : les voies changent donc
                // en cours de tranche, pas une fois par image.
                self.poser_l_encodeur();
                avant = apres;
                if !matches!(resultat, crate::emulator::StepResult::Ok(_)) {
                    break;
                }
                // Le lien serie est servi ici, pas seulement autour de la
                // tranche. L'outil de transfert attend un acquittement avant
                // d'envoyer la suite, et il abandonne vite : le faire attendre
                // une image entiere de chaque cote suffisait a lui faire
                // repeter son ordre, que la console refusait alors a juste
                // titre puisqu'elle attendait des donnees. Le pont ne bloque
                // plus sur le port, cet appel ne coute qu'un verrou.
                self.uart_bridge.poll_serial(&mut self.machine.periph.uart);
                self.avancer_partenaire();
                // La melodie se suit ici, pas une fois par image : elle change
                // de note plusieurs fois en cent cinquante millisecondes, et un
                // releve par image n'en attraperait que des morceaux, dans le
                // desordre.
                let note = self.note_jouee();
                if (note - self.note_courante).abs() > 0.5 {
                    let duree = self.machine.cpu.cycles.saturating_sub(self.note_depuis);
                    self.notes.push((self.note_courante, duree));
                    self.note_courante = note;
                    self.note_depuis = self.machine.cpu.cycles;
                }
            }
            if let Some(e) = self.enregistreur.as_mut() {
                e.fin_de_tranche(&self.machine);
            }
            if self.maintien_auto
                && !self.machine.periph.display.my_lab
                && self.dernier_maintien.elapsed() >= std::time::Duration::from_secs(1)
            {
                self.dernier_maintien = std::time::Instant::now();
                crate::emulator::compagnon::maintenir_en_vie_sram(
                    &self.machine.bus.flash.data,
                    &mut self.machine.bus.sram.data,
                    self.machine.edition,
                    &mut self.sram_miroir_base,
                );
            }
            self.historique.suivre(&self.machine);
            // Les points de reprise, eux, sont horodates et ecrits sur le
            // disque : un par minute, elagues avec l'age.
            if let Some(table) = self.table_scenes.as_ref().filter(|_| !self.machine.periph.display.my_lab) {
                if let Some((id, avant)) = crate::emulator::scenes::lire(&self.machine.bus.sram.data, self.machine.edition) {
                    if let Some(nom) = table.observation(id, Some(avant)) {
                        self.reprises.surveiller(nom, table);
                    }
                }
            }
            self.reprises.suivre(&self.machine);
            // Sans cela l'interface ne se redessine qu'aux evenements, et
            // l'animation de la console s'arrete des qu'on lache la souris.
            ctx.request_repaint();
        } else {
            // En pause ou arretee, la console ne doit rien rattraper a la
            // reprise : le repere repartira de cet instant.
            self.ancre_allure = None;
        }
        // Recopie sans attendre les octets que le firmware vient d'emettre.
        self.uart_bridge.poll_serial(&mut self.machine.periph.uart);
        self.relayer_uart_partenaire();
        // La partie suit le jeu sur le disque : eteindre l'ordinateur ne coute
        // plus rien, la console retrouve son personnage au prochain lancement.
        self.tenir_la_sauvegarde();

        // Le buzzer de la console : PWM materiel quand il est configure,
        // sinon frequences du moteur audio des anciens firmwares. La suite de
        // notes relevee pendant la tranche est rendue d'un bloc, a l'echelle du
        // temps reellement ecoule : l'ordre et les durees relatives sont donc
        // ceux de la console, meme quand l'emulation traine.
        let reste = self.machine.cpu.cycles.saturating_sub(self.note_depuis);
        if reste > 0 {
            self.notes.push((self.note_courante, reste));
            self.note_depuis = self.machine.cpu.cycles;
        }
        if self.notes.iter().any(|n| n.0 > 0.0) {
            self.audio.buzzer_notes(&self.notes, _dt.max(0.001));
            ctx.request_repaint();
        } else {
            self.audio.silence_buzzer();
        }
        if let Some(recorder) = self.recorder.as_ref() {
            let _ = recorder.update_audio_notes(&self.notes, _dt.max(0.001),
                self.audio.volume, self.audio.hauteur, self.audio.enabled);
        }
        self.notes.clear();
        self.update_capture();

        // La table des scenes, une fois pour toutes, des que la fenetre XIP est
        // programmee. Avant cela les pointeurs de noms ne visent rien.
        if self.table_scenes.is_none() && self.machine.periph.xip.is_enabled() {
            self.table_scenes = crate::emulator::scenes::TableScenes::reperer(
                &self.machine.bus.flash.data,
                self.machine.periph.xip.base,
            );
        }

        // Ce que l'interface prend a l'emulation : tout ce qui n'est pas la
        // tranche d'execution, moyenne sur les dernieres images.
        let emulation_ms = debut_emulation.elapsed().as_secs_f64() * 1000.0;
        let image_ms = _dt as f64 * 1000.0;
        self.cout_ui = self.cout_ui * 0.9 + (image_ms - emulation_ms).max(0.0) * 0.1;

        // Debit reel, mesure sur une demi-seconde.
        let ecoule = self.debit_depart.1.elapsed().as_secs_f64();
        if ecoule >= 0.5 {
            let faits = self.machine.cpu.cycles.saturating_sub(self.debit_depart.0);
            self.debit = faits as f64 / ecoule;
            self.debit_depart = (self.machine.cpu.cycles, std::time::Instant::now());
        }

        // Support Drag and Drop of firmware files onto the emulator
        ctx.input(|i| {
            if let Some(dropped) = i.raw.dropped_files.first() {
                if let Some(path) = &dropped.path {
                    self.load_firmware(path.clone());
                }
            }
        });

        if self.machine.is_running {
            if let Some(mode) = self.restoring_mode.take() {
                self.mode = mode;
            }
        }
        if self.mode == Mode::Jeu && self.lcd_only() && !self.machines_open && !ctx.wants_keyboard_input() {
            for (key, scale) in [(egui::Key::Num1, 1), (egui::Key::Num2, 2), (egui::Key::Num3, 3), (egui::Key::Num4, 4)] {
                if ctx.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, key)) {
                    self.screen_scale = scale;
                    self.mode_applique = None;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
                }
            }
        }
        self.appliquer_le_mode(ctx);
        self.dessiner_machines(ctx);
        self.dessiner_la_saisie(ctx);
        self.dessiner_la_suppression(ctx);
        if self.mode==Mode::Jeu {
            self.dessiner_jeu(ctx);
            return;
        }
        if self.mode==Mode::Inspection{
            let repaint=ctx.clone();
            self.maj.verifier_si_jamais(move||repaint.request_repaint());
        }
        self.bureau(ctx);
        // 6. Modals
        GuiWidgets::render_flash_inspector_modal(
            ctx,
            &self.i18n,
            &mut self.active_modal,
            &self.flash_inspector,
        );
    }
}

#[cfg(test)]
mod tests_vitesse {
    use super::budget_d_une_image;

    #[test]
    fn le_budget_suit_la_vitesse_demandee() {
        assert_eq!(budget_d_une_image(40, 1.0), 40);
        assert_eq!(budget_d_une_image(40, 2.0), 80);
        assert_eq!(budget_d_une_image(40, 4.0), 160);
    }

    #[test]
    fn le_budget_est_borne_pour_garder_l_interface() {
        assert_eq!(budget_d_une_image(40, 8.0), 200);
        assert_eq!(budget_d_une_image(0, 1.0), 1);
    }
}

mod horloge;
mod mouvement;


pub(crate) mod illustrations;

mod bureau;
mod couches;
mod outils;
mod parties;

mod raccourcis;
mod portefeuille;
mod liaison;
