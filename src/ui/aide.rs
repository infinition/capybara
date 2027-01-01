//! Mode d'emploi, et liens du projet.
//!
//! Le texte vit dans les trois langues cote a cote plutot que dans un fichier a
//! part : il est court, il suit le logiciel, et rien ne peut se desynchroniser
//! entre une version et l'autre.

use egui::{Color32, CollapsingHeader, RichText, Ui};

use crate::i18n::{I18n, Language};
use crate::maj::{ErreurMaj, EtatMaj, Maj, DEPOT, DERNIERE_RELEASE, SOUTIEN};

/// Titres (FR, EN, ZH) et corps (FR, EN, ZH).
struct Section {
    titre_fr: &'static str,
    titre_en: &'static str,
    titre_zh: &'static str,
    corps_fr: &'static str,
    corps_en: &'static str,
    corps_zh: &'static str,
}

fn texte<'a>(i18n: &I18n, fr: &'a str, en: &'a str, zh: &'a str) -> &'a str {
    match i18n.language() {
        Language::Fr => fr,
        Language::En => en,
        Language::Zh => zh,
    }
}

const SECTIONS: &[Section] = &[
    Section {
        titre_fr: "Le dump de votre console",
        titre_en: "Your console dump",
        titre_zh: "您的主机固件转储",
        corps_fr: "Capybara n'est livre avec aucun firmware ni aucun fichier graphique ou sonore tiers. Il vous faut l'image memoire de votre propre console, un fichier .bin de 16 Mo lu sur sa puce de flash. Toutes les editions Tamagotchi Paradise (Land, Water, Sky, Jade Forest, White Glacier, Orange Tropical et Neon Planets) ainsi que My Lab sont prises en charge.\n\nSi votre dump est chiffre, importez le simplement : Capybara retrouve sa cle de 32 bits tout seul en moins d'une minute, avec une barre de progression, puis demarre des qu'elle est trouvee. Si vous connaissez deja la cle, collez la dans le champ dedie. Elle est enregistree a cote de son dump.\n\nUn dump importe est recopie dans le dossier de donnees : il reste disponible au lancement suivant meme si le fichier d'origine est deplace. Sur My Lab, vous pouvez choisir un dossier local pour simuler la carte SD.",
        corps_en: "Capybara ships with no firmware and no third-party graphic or audio assets. You need the 16 MB memory image of your own console, read from its flash chip. All Tamagotchi Paradise editions (Land, Water, Sky, Jade Forest, White Glacier, Orange Tropical and Neon Planets) as well as My Lab are supported.\n\nIf your dump is encrypted, simply import it: Capybara recovers its 32-bit key on its own in under a minute, showing a progress bar, and boots as soon as it is found. If you already know the key, paste it into the field. It is stored next to its dump.\n\nAn imported dump is copied into the data folder so it stays available even if the original file moves. On My Lab, pick any local folder to stand in for the SD card.",
        corps_zh: "Capybara 不附带任何固件或第三方图像与音频资源。您需要提供从自己主机闪存芯片读取的 16 MB 转储文件（.bin）。目前支持所有 Tamagotchi Paradise 版本（Land、Water、Sky、Jade Forest、White Glacier、Orange Tropical、Neon Planets）以及 My Lab。\n\n如果转储已加密，直接导入即可：Capybara 会在一分钟内自动找回 32 位密钥并显示进度，找到后立即启动。如果您已知密钥，也可以直接粘贴到输入框中，程序会将其保存在对应固件旁。\n\n导入的固件会复制到数据目录，原文件移动也不影响使用。My Lab 模式下可指定本地文件夹作为模拟 SD 卡。",
    },
    Section {
        titre_fr: "Accueil, Mes parties et points de reprise",
        titre_en: "Home, My Saves and recovery points",
        titre_zh: "主页、我的存档与恢复点",
        corps_fr: "L'Accueil classe vos consoles importees par famille (Edition Paradise, My Lab) avec filtrage en un clic et apercu de leur habillage.\n\nDans Mes parties, chaque emplacement affiche la miniature du personnage, son nom, son niveau, ses jauges et son etat de sante. Vous pouvez creer, dupliquer, renommer ou supprimer une partie. Au lancement, Capybara reprend automatiquement votre derniere partie et fait avancer l'horloge du temps ecoule.\n\nLes points de reprise (.tamastate) figent toute la machine (coeur, memoire et peripheriques) : historique fin sur 12 heures puis un point automatique par jour sur 30 jours, avec apercu, miniature du personnage, filtre calendrier (jour precedent/suivant) et filtre Proteges. Ils peuvent etre proteges, exportes ou importes. Par defaut, la reprise repart sans pause (option reglable dans Reglages).",
        corps_en: "Home groups your imported consoles by family (Paradise Edition, My Lab) with one-click filtering and a preview of each console's shell.\n\nIn My Saves, each slot displays the character thumbnail, name, planet level, gauges and health status. You can create, duplicate, rename or delete saves. On launch, Capybara resumes your last game automatically and advances the clock by elapsed time.\n\nRecovery points (.tamastate) freeze the whole machine (core, memory and peripherals): fine-grained history for 12 hours plus one daily checkpoint for 30 days, with screen previews, character thumbnails, calendar day filter (previous/next day) and Protected filter. They can be protected, exported or imported. Resuming plays immediately by default (configurable in Settings).",
        corps_zh: "主页按系列（Paradise 系列、My Lab）分类展示已导入的主机，支持一键筛选并预览各自的外观。\n\n在“我的存档”中，每个槽位都会显示角色缩略图、名称、等级、各项数值与健康状态，支持新建、复制、重命名与删除。启动时会自动续玩上次存档并按实际经过时间推进时钟。\n\n恢复点（.tamastate）保存完整整机状态（12 小时精细记录，外加 30 天每日自动快照），附带画面与角色预览、日历按天筛选（支持前一天/后一天切换）及已保护筛选，可锁定保护或导入导出。恢复后默认直接继续运行（可在设置中改为暂停）。",
    },
    Section {
        titre_fr: "Jouer et menu contextuel",
        titre_en: "Playing and context menu",
        titre_zh: "游玩与右键菜单",
        corps_fr: "Clavier par defaut : A ou Fleche gauche, B ou Espace, C ou Fleche droite. Fleche haut et Fleche bas (ou la molette / trackpad) tournent la molette de zoom. Les touches tenues se combinent : molette plus B ouvre le menu special, A plus C reinitialise. Toutes les touches et boutons de souris se redefinissent dans Commandes.\n\nEn mode jeu, la console flotte sans bordure sur le bureau. Un clic droit ouvre le menu contextuel avec une barre d'icones fixe en haut (Accueil, Pause/Lecture, langue FR/EN/ZH, taille -/+, Ecran seul, Son, Toujours devant, Reduire, Fermer) et l'acces rapide aux sauvegardes, points de reprise (avec apercu complet au survol), captures PNG/GIF/MP4 et reglages.\n\nAu survol de l'apercu dans la fenetre principale, des boutons discrets (-, +, Ecran seul) apparaissent egalement. En mode Ecran seul, un bouton visible sous la dalle permet de revenir a la coque a tout moment.",
        corps_en: "Default keys: A or Left arrow, B or Space, C or Right arrow. Up and Down arrows (or mouse wheel / trackpad) turn the zoom dial. Held keys combine: dial plus B opens the special menu, A plus C resets. Every key and mouse button can be remapped in Controls.\n\nIn game mode, the console floats borderless on your desktop. Right-click opens the context menu with a sticky top icon bar (Home, Pause/Play, FR/EN/ZH language toggle, size -/+, Screen only, Sound, Always on top, Minimize, Close) plus quick access to saves, recovery points (with rich hover previews), PNG/GIF/MP4 captures and settings.\n\nHovering the console preview in the main window also reveals quick (-, +, Screen only) buttons. In Screen only mode, a button right below the LCD switches back to the full shell at any time.",
        corps_zh: "默认按键：A 或左方向键、B 或空格、C 或右方向键；上下方向键或滚轮/触控板旋转缩放旋钮。长按可组合：旋钮加 B 打开特殊菜单，A 加 C 重置。所有键位与鼠标按键均可在“控制”中自定义。\n\n游玩模式下主机无边框悬浮在桌面。右键菜单顶部配有固定图标栏（主页、暂停/继续、FR/EN/中文 切换、缩放 -/+、仅画面、声音、置顶、最小化、关闭），下方可快速切换存档、悬停预览恢复点详情、截图录屏（PNG/GIF/MP4）及设置。\n\n在主窗口中悬停主机预览也会出现快捷缩放与仅画面按钮；仅画面模式下屏幕下方常驻返回外观按钮。",
    },
    Section {
        titre_fr: "Atelier et personnalisation des coques",
        titre_en: "Workshop and shell customization",
        titre_zh: "工坊与外观定制",
        corps_fr: "Dans Atelier, chaque console dispose de coques illustrees par defaut (illustrations Paradise par @katubug et coque My Lab) avec boutons et molette animes, ainsi que des coques vectorielles classiques entierement personnalisables.\n\nVous pouvez importer votre propre image PNG comme faceplate autour de l'ecran, telecharger le gabarit PNG aux dimensions exactes (Paradise ou My Lab) pour la dessiner dans un editeur d'image, ajuster son cadrage, son opacite et ajouter un effet de plaque transparente brillante.\n\nLe titre imprime au dessus de l'ecran (texte, taille, position, couleur) et tous les reglages de couleurs, masques ou reliefs des coques classiques sont enregistres separement pour chaque console.",
        corps_en: "In Workshop, every console comes with illustrated shells by default (Paradise shell art by @katubug and My Lab shell) featuring animated buttons and dial, alongside classic vector shells with full layer customization.\n\nYou can import your own PNG faceplate around the LCD, download the exact-size PNG template (Paradise or My Lab) to design one in any image editor, adjust framing and opacity, and add a glossy clear cover reflection.\n\nThe printed title above the screen (text, size, position, colour) as well as all colours, masks and relief sliders for classic shells are saved per console.",
        corps_zh: "在“工坊”中，每台主机默认配备带动画按键与旋钮的插画外观（Paradise 插画由 @katubug 绘制，并配有 My Lab 专属外观），同时保留可逐层自定义颜色与遮罩的经典矢量外观。\n\n您可以导入自定义 PNG 面板，或下载精确尺寸的 PNG 模板（支持 Paradise 与 My Lab）自行绘制，并实时调节裁切、面板不透明度以及高光透明盖板反光效果。\n\n屏幕上方的印刷标题与所有外观设置都会按主机单独保存。",
    },
    Section {
        titre_fr: "Bonus & Jeu (soins, gènes, objets ARC2, missions et stickers)",
        titre_en: "Bonus & Play (care, genes, ARC2 items, missions and stickers)",
        titre_zh: "扩展与玩法（照料、基因、ARC2 道具、任务与贴纸）",
        corps_fr: "L'onglet Bonus & Jeu rassemble des outils surs sur la sauvegarde active, toujours precedes d'un point de retour protege :\n\n- General : Gotchi Points (ajouts ou montant exact, y compris sur My Lab), soins rapides, appeler ou faire partir la nounou, reveiller ou endormir le Tama, mode Maintien en vie automatique (auto-soin en direct sans redemarrage, aussi accessible au clic droit), declenchement de l'evolution, niveau de planete, editeur d'espece/yeux/couleurs avec apercu en direct, et resurrection directe d'un ancien Tama.\n- Champs & Etoiles : apercu des residents et etoiles souvenirs, echange (Swap) avec un adulte du champ, deplacement entre champs.\n- Objets : deux sous-onglets pour gerer le Sac d'objets (miniatures ROM) et les Objets Labo ARC2 (scan automatique de vos propres dumps locaux, installation sur 40 slots distincts, et Atelier ARC2 pour personnaliser nom, prix et sprites depuis vos images PNG ou exporter en .bin).\n- Missions & Livre : les 22 missions avec sprites et barres de progression, plus le Carnet Labo / Microscope (Lab Stickers) pour debloquer les vignettes par personnage ou tout debloquer en un clic.\n- Horloge & Visites : synchronisation en un clic avec l'heure du PC (aussi disponible dans Reglages et optionnelle apres restauration), decalage horaire et import/export de visiteurs .ghost.",
        corps_en: "The Bonus & Play tab groups safe save-editing tools for the active game, always backed by a protected recovery point first:\n\n- General: Gotchi Points (quick add or exact value, including My Lab), instant care, call or dismiss Tama Sitter, wake up or put to sleep, Automatic life support mode (live background auto-care without restarting, also toggled from the context menu), trigger evolution, planet level, live species/eyes/colour editor, and direct revival of past Tamas.\n- Fields & Stars: inspect field residents and memorial stars, swap your active adult with a field resident, or move residents across fields.\n- Items: two sub-tabs for your Item Bag (with ROM icons) and ARC2 Lab Items (automatic local scan of your own imported dumps, 40 distinct slots, plus the ARC2 Studio to edit names, prices and replace sprites from PNG images or export .bin files).\n- Missions & Book: all 22 missions with ROM icons and progress bars, plus the Lab Log / Microscope (Lab Stickers) to toggle individual entries or unlock all in one click.\n- Clock & Visits: one-click PC clock sync (also in Settings and optionally on restore), time shifts, and .ghost visitor import/export.",
        corps_zh: "“扩展与玩法”汇总了针对当前存档的安全编辑功能，所有修改前都会自动创建受保护的恢复点：\n\n- 常规：Gotchi Points（快捷增加或自定义数值，支持 My Lab）、一键照料、呼叫或送走保姆、唤醒或哄睡、自动维持存活模式（后台实时照料不重启，也可在右键菜单切换）、触发进化、调整星球等级、物种/眼睛/配色实时预览编辑器，以及直接复活纪念星中的角色。\n- 场地与纪念星：查看各场地居民与纪念星、与场地中的成体互换（Swap）或跨场地移动。\n- 道具：拆分为“道具背包”（ROM 缩略图）与“ARC2 实验室道具”两个子标签，自动扫描您本地导入固件中的 ARC2 道具，支持 40 个独立槽位，并可在 ARC2 工坊修改名称、价格、替换 PNG 精灵图或导出 .bin。\n- 任务与图鉴：带 ROM 图标与进度条的 22 项任务，以及实验室图鉴 / 显微镜贴纸（Lab Stickers）逐项或一键全解锁。\n- 时钟与拜访：一键同步电脑时间（设置页与恢复存档时均可选）、时间偏移与 .ghost 访客导入导出。",
    },
    Section {
        titre_fr: "Playdate & Breed locale et liaison série UART",
        titre_en: "Local Playdate & Breed and UART serial link",
        titre_zh: "本地联机互动 / 繁殖与 UART 串口桥接",
        corps_fr: "Dans Bonus & Jeu > Playdate & Breed, vous pouvez relier en un clic votre console active a une autre sauvegarde Paradise locale (ou a une copie visiteur temporaire deja prete) via un cable virtuel en memoire. Ouvrez le menu Connexion sur les deux consoles pour lancer un rendez-vous (Playdate), une reproduction (Breed) ou un echange de cadeaux.\n\nPour connecter un outil externe ou une seconde instance, l'onglet Outils avances > UART fournit un pont serie bidirectionnel a 460800 bauds (port virtuel PTY sur macOS/Linux ou paire COM sur Windows) ainsi qu'un mode multi-machines.",
        corps_en: "In Bonus & Play > Playdate & Breed, link your active console in one click to another initialized local Paradise save (or an instant ready-to-connect temporary visitor copy) over an in-memory virtual cable. Open the Connect menu on both consoles for Playdates, Breeding or Gifts.\n\nTo connect an external tool or a second instance, Advanced Tools > UART provides a bidirectional 460800 baud serial bridge (virtual PTY on macOS/Linux or virtual COM pair on Windows) as well as multi-machine profiles.",
        corps_zh: "在“扩展与玩法 > 互动与繁殖”中，可通过内存虚拟连线一键连接另一个已初始化的本地 Paradise 存档，或直接启动一个就绪的临时访客副本。在两台主机上打开连接菜单即可进行约会互动（Playdate）、繁殖（Breed）或互赠礼物。\n\n如需对接外部工具或多开实例，“高级工具 > UART”提供 460800 波特双向串口桥接（macOS/Linux 虚拟 PTY，Windows 虚拟 COM 串口对）及多机配置支持。",
    },
    Section {
        titre_fr: "Où vont les fichiers",
        titre_en: "Where files go",
        titre_zh: "文件存储位置",
        corps_fr: "Tout vit dans le dossier de donnees du systeme, jamais a cote de l'executable : un programme deplace garde ses parties, et un dossier en lecture seule ne bloque rien.\n\nSous Windows dans %APPDATA%\\Capybara\\data, sous macOS dans ~/Library/Application Support/Capybara, sous Linux dans ~/.local/share/capybara. On y trouve les dumps importes, les sauvegardes, les points de reprise, les habillages et les captures de liaison.",
        corps_en: "Everything lives in the system data folder, never next to the executable: moving the program keeps your games, and a read-only folder blocks nothing.\n\nOn Windows in %APPDATA%\\Capybara\\data, on macOS in ~/Library/Application Support/Capybara, on Linux in ~/.local/share/capybara. It holds imported dumps, saves, recovery points, shell styles and link captures.",
        corps_zh: "所有用户数据均保存在系统数据目录中，不会写在可执行文件旁，移动程序也不会丢失存档。\n\nWindows 位于 %APPDATA%\\Capybara\\data，macOS 位于 ~/Library/Application Support/Capybara，Linux 位于 ~/.local/share/capybara，内含导入的固件、存档、恢复点、外观配置与串口记录。",
    },
];

/// Dessine l'onglet d'aide, sections repliees et bloc a propos.
pub fn dessiner(ui: &mut Ui, i18n: &I18n, maj: &Maj) {
    ui.label(
        RichText::new(texte(i18n, "Mode d'emploi", "User guide", "使用指南"))
            .strong()
            .size(16.0),
    );
    ui.label(
        RichText::new(texte(
            i18n,
            "L'essentiel, dans l'ordre ou l'on s'en sert.",
            "The essentials, in the order you need them.",
            "按使用顺序整理的要点说明。",
        ))
        .small(),
    );
    ui.add_space(6.0);

    for sec in SECTIONS {
        CollapsingHeader::new(
            RichText::new(texte(i18n, sec.titre_fr, sec.titre_en, sec.titre_zh)).strong(),
        )
        .default_open(false)
        .show(ui, |ui| {
            ui.label(texte(i18n, sec.corps_fr, sec.corps_en, sec.corps_zh));
        });
    }

    ui.add_space(10.0);
    a_propos(ui, i18n, maj);
}

/// Traduit une erreur de verification des mises a jour.
pub fn libelle_erreur(i18n: &I18n, err: &ErreurMaj) -> String {
    match err {
        ErreurMaj::ReponseIllisible => i18n
            .choisir("reponse illisible", "Unreadable response")
            .to_string(),
        ErreurMaj::AucunePublication => i18n
            .choisir("aucune publication", "No release found")
            .to_string(),
        ErreurMaj::Reseau(detail) => detail.clone(),
    }
}

fn pastille(ui: &mut Ui, couleur: Color32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
    ui.painter().circle_filled(rect.center(), 4.0, couleur);
}

/// Indicateur compact de version et de mise a jour pour la barre des reglages.
pub fn dessiner_indicateur_maj(ui: &mut Ui, i18n: &I18n, maj: &Maj) {
    let version = Maj::version_installee();
    let etat = maj.etat();
    ui.horizontal(|ui| {
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
        match etat {
            EtatMaj::Jamais => {
                pastille(ui, Color32::GRAY);
                ui.label(RichText::new(format!("v{version}")).small());
                if ui
                    .small_button(i18n.choisir("Verifier", "Check"))
                    .on_hover_text(i18n.choisir(
                        "Interroge le depot et dit seulement s'il existe une version plus recente. Rien n'est telecharge.",
                        "Asks the repository and only says whether a newer version exists. Nothing is downloaded.",
                    ))
                    .clicked()
                {
                    let ctx = ui.ctx().clone();
                    maj.verifier_avec_repaint(move || ctx.request_repaint());
                }
                ui.hyperlink_to(
                    i18n.choisir("Derniere release", "Latest release"),
                    DERNIERE_RELEASE,
                );
            }
            EtatMaj::EnCours => {
                ui.spinner();
                ui.label(
                    RichText::new(format!(
                        "v{version} ({})",
                        i18n.choisir("Verification...", "Checking...")
                    ))
                    .small(),
                );
            }
            EtatMaj::AJour => {
                pastille(ui, Color32::from_rgb(110, 210, 125));
                ui.label(
                    RichText::new(format!(
                        "v{version} · {}",
                        i18n.choisir("A jour", "Up to date")
                    ))
                    .small()
                    .color(Color32::from_rgb(140, 220, 150)),
                );
                if ui
                    .small_button(i18n.choisir("Verifier", "Check"))
                    .on_hover_text(i18n.choisir(
                        "Verifier a nouveau sur GitHub s'il existe une nouvelle version.",
                        "Re-check GitHub for a newer release.",
                    ))
                    .clicked()
                {
                    let ctx = ui.ctx().clone();
                    maj.verifier_avec_repaint(move || ctx.request_repaint());
                }
                ui.hyperlink_to(
                    i18n.choisir("Derniere release", "Latest release"),
                    DERNIERE_RELEASE,
                );
            }
            EtatMaj::Disponible {
                version: nouvelle,
                page,
            } => {
                pastille(ui, Color32::from_rgb(240, 190, 75));
                ui.label(
                    RichText::new(format!(
                        "v{version} -> v{nouvelle} ({})",
                        i18n.choisir("Nouvelle version", "Update available")
                    ))
                    .small()
                    .strong()
                    .color(Color32::from_rgb(240, 200, 100)),
                );
                ui.hyperlink_to(
                    format!(
                        "{} (v{nouvelle})",
                        i18n.choisir("Derniere release", "Latest release")
                    ),
                    page,
                );
            }
            EtatMaj::Echec(err) => {
                pastille(ui, Color32::from_rgb(230, 130, 120));
                ui.label(
                    RichText::new(format!(
                        "v{version} · {}",
                        i18n.choisir("Verification impossible", "Update check failed")
                    ))
                    .small()
                    .color(Color32::from_rgb(230, 150, 140)),
                )
                .on_hover_text(libelle_erreur(i18n, &err));
                if ui
                    .small_button(i18n.choisir("Reessayer", "Retry"))
                    .clicked()
                {
                    let ctx = ui.ctx().clone();
                    maj.verifier_avec_repaint(move || ctx.request_repaint());
                }
                ui.hyperlink_to(
                    i18n.choisir("Derniere release", "Latest release"),
                    DERNIERE_RELEASE,
                );
            }
        }
    });
}

/// Version installee, verification des mises a jour et liens du projet.
fn a_propos(ui: &mut Ui, i18n: &I18n, maj: &Maj) {
    ui.group(|ui| {
        ui.label(RichText::new(i18n.choisir("A propos", "About")).strong());
        ui.label(RichText::new(format!("Capybara v{}", Maj::version_installee())).small());
        ui.horizontal_wrapped(|ui| {
            if ui
                .button(i18n.choisir("Verifier les mises a jour", "Check for updates"))
                .on_hover_text(i18n.choisir(
                    "Interroge le depot et dit seulement s'il existe une version plus recente. Rien n'est telecharge.",
                    "Asks the repository and only says whether a newer version exists. Nothing is downloaded.",
                ))
                .clicked()
            {
                let ctx = ui.ctx().clone();
                maj.verifier_avec_repaint(move || ctx.request_repaint());
            }
            ui.hyperlink_to(
                i18n.choisir("Derniere release", "Latest release"),
                DERNIERE_RELEASE,
            );
            ui.hyperlink_to(i18n.choisir("Depot GitHub", "GitHub repository"), DEPOT);
            ui.hyperlink_to(
                i18n.choisir("Vous aimez ? Soutenir mon travail", "You like it? Support my work"),
                SOUTIEN,
            );
        });
        match maj.etat() {
            EtatMaj::Jamais => {}
            EtatMaj::EnCours => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new(i18n.choisir("Verification...", "Checking...")).small());
                });
            }
            EtatMaj::AJour => {
                ui.horizontal(|ui| {
                    pastille(ui, Color32::from_rgb(110, 210, 125));
                    ui.label(
                        RichText::new(i18n.choisir(
                            "Vous avez la derniere version.",
                            "You have the latest version.",
                        ))
                        .small()
                        .color(Color32::from_rgb(140, 220, 150)),
                    );
                });
            }
            EtatMaj::Disponible { version, page } => {
                ui.horizontal_wrapped(|ui| {
                    pastille(ui, Color32::from_rgb(240, 190, 75));
                    ui.label(
                        RichText::new(format!(
                            "{} v{}",
                            i18n.choisir("Version disponible :", "Version available:"),
                            version
                        ))
                        .small()
                        .color(Color32::from_rgb(240, 200, 100)),
                    );
                    ui.hyperlink_to(i18n.choisir("Voir la publication", "See the release"), page);
                });
            }
            EtatMaj::Echec(err) => {
                ui.horizontal_wrapped(|ui| {
                    pastille(ui, Color32::from_rgb(230, 130, 120));
                    ui.label(
                        RichText::new(format!(
                            "{} {}",
                            i18n.choisir("Verification impossible :", "Check failed:"),
                            libelle_erreur(i18n, &err)
                        ))
                        .small()
                        .color(Color32::from_rgb(230, 150, 140)),
                    );
                });
            }
        }
    });
}
