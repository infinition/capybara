<div align="center">

<img src=".github/capybara.png" alt="Capybara" width="160">

# Capybara

**A bare-metal emulator for the Sonix SNC73410, compatible with Tamagotchi Paradise and My Lab firmware.**

https://infinition.github.io/capybara/

[![License: GPL v3](https://img.shields.io/badge/License-GPLv3-blue.svg)](LICENSE)
[![Release](https://img.shields.io/github/v/release/infinition/capybara?include_prereleases)](https://github.com/infinition/capybara/releases)

[English](#english) | [Français](#francais) | [简体中文](#zhongwen)

</div>

---

<a name="english"></a>

## English

Capybara runs the real factory firmware of a Tamagotchi Paradise on your computer. It is not a reimplementation of the game. It is an ARMv7-M core written from scratch in Rust, with the undocumented SNC73410 peripherals modelled from hardware measurement.

The firmware boots, the egg hatches, the clock keeps running while the window is closed, the gauges fall, the console sleeps and wakes, and your save survives a reboot of your computer. All editions are supported, including **Land, Water, Sky, Jade Forest, White Glacier, Orange Tropical, and Neon Planets**.

**My Lab** firmware runs too, in its own white-and-turquoise illustrated egg shell (native 160 x 128 landscape LCD, three buttons, no dial), with a local folder standing in for the console's SD card.

<div align="center">
<img src="assets/screenshots/console.png" alt="Capybara Home view with dark UI and illustrated shells" width="880">
</div>

<p align="center"><i>Console library grouped by family on the left, live interactive shell on the right.</i></p>

### What you need first

Capybara ships no game data, and never will. You supply one thing: **a flash dump of your own console**, 16 MB, read from its memory chip.

That dump is encrypted, but you have nothing else to find. Import it and Capybara works out its key on its own, in about a minute, with a progress bar. The console starts the moment the key turns up.

<details>
<summary>How that works, if you are curious</summary>

The AES key is not the secret. It sits in the dump's load table in clear. What is missing is a thirty-two bit device value, and it does nothing but mask an initialisation vector before one encryption pass. Everything else, key schedules included, is computed once.

Four billion candidates remain, two AES blocks each, and the core's vector table tells which one is right: a stack pointer in RAM followed by three odd handler addresses. Noise does not satisfy all four at once. That runs at about twenty-six million candidates per second on eight threads.

Nothing of the key is written into the software or into this repository. Your dump yields its own, and a key found this way is filed beside that dump, so another dump with another key never overwrites it.

</details>

**Why it works this way.** Tamagotchi Paradise is a product still on sale, not an abandoned one. Nothing here replaces buying it, and nothing here lets you play without it: you must physically own a console, open it, and read its own memory. What Capybara gives back is what you already paid for, on a screen that does not run on a coin cell.

Without a dump, the application opens and asks for one.

### Getting started

1. Download an executable from [Releases](https://github.com/infinition/capybara/releases), or build one from source.
2. On macOS (ad-hoc signed open-source build), clear quarantine once after dragging `Capybara.app` to Applications:
   ```sh
   xattr -cr /Applications/Capybara.app
   ```
3. Open Capybara and import your 16 MB `.bin` dump. It is copied into the system data folder so it stays available even if the original moves.
4. Wait for the key recovery bar if your dump is encrypted (or paste your key directly if you already know it).
5. Play. The console resumes its last game on its own the next time you open it, like a real device switched back on.

The built-in **Help** tab explains every feature in English, French and Chinese.

### What it does

**Playing & floating game mode.** A or Left arrow, B or Space, C or Right arrow, Up and Down (or mouse wheel / trackpad with smooth inertia filtering) turn the dial. Held keys combine, which is how you open the special menu or reset. Every key and mouse button can be remapped in **Controls**.

Game mode drops the window frame and leaves the console floating on the desktop, cut to its exact silhouette. Right-clicking opens a compact context menu with a **sticky top icon bar** (Home, Pause/Play, `-`/`+` size, Screen only, Sound, Always on top, Minimize, Close) so frequent actions never require scrolling. Hovering the console in the main window also reveals quick `-`, `+` and Screen-only buttons.

<div align="center">
<img src="assets/screenshots/game-mode.png" alt="Floating game mode and compact context menu" width="460">
</div>

> **If you see a black square around the console on Windows.** Cutting the shell out of the desktop requires per-pixel transparency from the graphics driver. If your driver refuses it, open **Settings** and tick **Cut the window to the shape of the shell** so Windows clips the window directly. macOS composes transparency natively; on Linux without a compositor, disable transparent background in the same panel.

**My Saves & Recovery points.** Each save slot shows the live character portrait decoded from your dump, its name, planet level, hunger/happiness gauges, age and health status. You can create, duplicate, rename or delete slots.

Recovery points (`.tamastate`) freeze the entire machine (core, RAM, flash and peripherals): fine-grained history for 12 hours plus one daily snapshot for 30 days, with screen previews, character thumbnails, a calendar day filter (with previous/next day navigation) and a Protected filter. They can be protected against rotation, exported or imported, and resume immediately without pausing by default (configurable in **Settings**).

<div align="center">
<img src="assets/screenshots/saves.png" alt="My Saves with character thumbnails, stats and recovery points" width="880">
</div>

**Workshop (Illustrated & Classic Shells).** By default, Capybara uses illustrated shells with animated buttons and a rotating dial (Paradise shells illustrated by `@katubug`, plus a matching illustrated My Lab shell). You can import your own PNG faceplate around the LCD, download the exact-size PNG template (Paradise or My Lab) to draw one in Photoshop, GIMP or Procreate, and fine-tune framing, **faceplate opacity**, and a **glossy clear cover** reflection slider. Printed title text, position, size and colour are editable per console. Classic customizable vector shells (with colours, masks, relief and shadows) remain available at any time.

<div align="center">
<img src="assets/screenshots/workshop.png" alt="Workshop with illustrated shells, faceplate template and glossy cover sliders" width="880">
</div>

**Bonus & Play.** A dedicated gameplay toolkit for your active save, automatically creating a protected recovery point before every change:

- **General**: Gotchi Points (quick add or exact value, supported on both Paradise and My Lab), instant care & heal, **Call / Dismiss Tama Sitter**, **Wake up / Put to sleep**, **Automatic life support** (live SRAM auto-care without restarting the console), trigger natural evolution, direct planet level control, direct revival of past Tamas, and a live **Species, Eyes & Body Colour editor** with real-time 64 x 64 ROM portrait preview.
- **Fields & Stars**: view field residents and memorial stars with ROM portraits, swap your active adult with a resident, or move residents across fields.
- **Items (Item Bag & ARC2 Lab Items)**: two dedicated sub-tabs. Manage your full Item Bag with ROM icons, or browse **ARC2 Lab Items** automatically scanned from your own local dumps (My Lab and Paradise, zero third-party assets bundled in Capybara). Install up to 40 distinct items, or open the **ARC2 Studio** to edit names, buy/sell prices, replace any sprite from a PNG image, install as a distinct new item or export `.bin`.
- **Missions & Book**: all 22 missions displayed as visual cards with ROM sprites and live progress bars, plus the **Lab Log / Microscope (Lab Stickers)** gallery to toggle individual character stickers or unlock all in one click.
- **Clock & Visits**: one-click **Sync clock with PC** (also in **Settings**) without offline ageing, manual time shifts, and `.ghost` visitor export/import.

<div align="center">
<img src="assets/screenshots/bonus-general.png" alt="Bonus & Play general tools and species/genes editor" width="880">
</div>

<div align="center">
<img src="assets/screenshots/bonus-items.png" alt="Item gallery and ARC2 custom item studio" width="880">
</div>

<div align="center">
<img src="assets/screenshots/bonus-missions.png" alt="Visual Missions and Lab Log Stickers" width="880">
</div>

**Local Playdate & Breed + UART Serial Link.** In **Bonus & Play > Playdate & Breed**, connect your active console in one click to another initialized local Paradise save (or launch an instant ready-to-connect temporary visitor copy) over an in-memory virtual cable for Playdates, Breeding or Gift exchanges without opening a second window.

<div align="center">
<img src="assets/screenshots/bonus-link.png" alt="In-memory Playdate and Breed virtual cable" width="880">
</div>

The hardware 460800 baud UART1 controller and host bridge remain available in **Advanced Tools > UART**: create a virtual PTY directly on macOS/Linux, pair virtual COM ports on Windows, or run multiple independent machine profiles.

**Captures, Screen only & Browser view.** Take crisp 4x PNG screenshots, 10 fps GIFs, or 30 fps MP4 videos with emulated game audio (via FFmpeg). Switch to **Screen only** (1x to 4x) with a dedicated return button below the LCD, or start the local web server to watch and play from a phone on your local network.

### Where your files go

Everything lives in the system data folder, never next to the executable:

| System | Folder |
|---|---|
| Windows | `%APPDATA%\Capybara\data` |
| macOS | `~/Library/Application Support/Capybara` |
| Linux | `~/.local/share/capybara` |

It holds imported dumps, saves, recovery points, shell styles and serial captures.

### Status

| Area | State |
|---|---|
| ARMv7-M core, Thumb-2 | Runs the factory firmware faster than real time |
| Display, 128 x 128 & 160 x 128 RGB565 | Complete |
| Buttons, wheel, deep sleep and hardware wake | Complete |
| Real-time clock, calendar, PC clock sync | Complete |
| Persistent saves, portraits and recovery points | Complete |
| Sound | Complete |
| Serial link (`0x4000B000`) & local Playdate/Breed | Complete (in-memory virtual cable + 460800 baud host PTY/COM bridge) |
| Paradise editions | All editions tested: Land, Water, Sky, Jade Forest, White Glacier, Orange Tropical, Neon Planets |
| My Lab | Tested: boots and plays in its illustrated shell with folder-backed read-only SD card |

If you find a bug or unexpected behaviour on any edition, please report it on [GitHub Issues](https://github.com/infinition/capybara/issues).

### Build

```sh
cargo build --release
```

The binary lands in `target/release/capybara`.

For an Apple Silicon macOS application bundle:

```sh
sh scripts/package-macos.sh
```

The bundle lands in `target/macos/Capybara.app` with an icon and ad-hoc signature. To create a local DMG:

```sh
sh scripts/make_macos_dmg.sh
```

### For contributors

Forty-nine hardware analysis probes live in `examples/`, taking `<dump.bin> <key hex>`. Tests requiring local dumps read `SONIX_DEVICE_KEY` and `SONIX_DUMPS` and skip cleanly when unset.

To check that a change keeps the emulation exact, record play sessions and replay them headless. Start the app with the environment variable `CAPYBARA_ENREGISTRER` set to a folder: each session is saved in a dated subfolder, as a starting state and a log of inputs with checkpoints. `cargo run --release --example rejouer -- <dump.bin> <key hex> <session folder>` replays one and prints `REPLAY MATCHES` or the mismatches. `golden_make` turns a cold boot, a recovery point or a recorded session into a golden reference whose checkpoints also hash memory and registers: make references with a build from before a change, then replay them with the change. A session holds your console's state and replays only with the dump it was recorded on, so keep sessions with your dumps rather than in the repository.

### Support

If this work is useful to you:

<a href="https://www.buymeacoffee.com/infinition"><img src="https://img.shields.io/badge/Buy%20me%20a%20coffee-infinition-yellow" alt="Buy me a coffee"></a>

### Legal Notice

Capybara is an independent work of reverse engineering for interoperability. It is not affiliated with, endorsed by, or connected to Bandai. Tamagotchi and Tamagotchi Paradise are trademarks of Bandai. No firmware, no ROM, no key and no graphic or sound asset from the console is contained in this repository or in the published executables. Everything it needs is read at runtime from a device you own.

Distributed under the GNU General Public License v3.0. See [LICENSE](LICENSE).

---

<a name="francais"></a>

## Français

Capybara fait tourner le vrai firmware d'usine d'un Tamagotchi Paradise sur votre ordinateur. Ce n'est pas une réimplémentation du jeu : c'est un cœur ARMv7-M écrit de zéro en Rust, avec les périphériques non documentés du SNC73410 modélisés à la mesure.

Le firmware démarre, l'œuf éclot, l'horloge continue de tourner fenêtre fermée, les jauges descendent, la console s'endort et se réveille, et votre sauvegarde survit à l'extinction de l'ordinateur. Toutes les éditions sont prises en charge : **Land, Water, Sky, Jade Forest, White Glacier, Orange Tropical et Neon Planets**.

Le firmware **My Lab** tourne également, dans sa propre coque œuf illustrée blanc et turquoise (écran paysage natif 160 x 128, trois boutons, sans molette), avec un dossier local faisant office de carte SD.

<div align="center">
<img src="assets/screenshots/console.png" alt="Accueil Capybara en mode sombre avec coques illustrées" width="880">
</div>

<p align="center"><i>Bibliothèque de consoles classées par famille à gauche, aperçu interactif en direct à droite.</i></p>

### Ce qu'il vous faut d'abord

Capybara ne distribue aucune donnée de jeu, et ne le fera jamais. Vous fournissez une seule chose : **un dump de la flash de votre propre console**, 16 Mo, lu sur sa puce mémoire.

Ce dump est chiffré, mais vous n'avez rien d'autre à trouver. Importez-le et Capybara retrouve sa clé tout seul, en une minute environ, avec une barre de progression. La console démarre dès que la clé est trouvée.

<details>
<summary>Comment cela fonctionne</summary>

La clé AES est en clair dans la table de chargement du dump. Il ne manque qu'une valeur d'appareil de 32 bits qui sert uniquement à masquer un vecteur d'initialisation avant une passe de chiffrement. Quatre milliards de candidats sont testés en moins d'une minute sur plusieurs cœurs, vérifiés par la table des vecteurs ARMv7-M. Aucune clé n'est stockée dans le logiciel ni dans le dépôt.

</details>

**Pourquoi ce choix.** Tamagotchi Paradise est un produit toujours commercialisé. Rien ici ne remplace son achat : il faut posséder physiquement un boîtier et lire sa propre mémoire. Sans dump, l'application s'ouvre simplement pour vous inviter à en importer un.

### Premiers pas

1. Téléchargez un exécutable dans [Releases](https://github.com/infinition/capybara/releases), ou compilez depuis les sources.
2. Sur macOS (build open source signé en ad-hoc), levez la quarantaine une fois après avoir glissé `Capybara.app` dans Applications :
   ```sh
   xattr -cr /Applications/Capybara.app
   ```
3. Ouvrez Capybara et importez votre dump `.bin` de 16 Mo. Il est copié dans le dossier de données système pour rester disponible même si l'original bouge.
4. Laissez la jauge retrouver la clé si le dump est chiffré (ou collez votre clé directement si vous la connaissez).
5. Jouez. La console reprend automatiquement sa dernière partie au lancement suivant.

L'onglet **Aide** intégré détaille toutes les fonctionnalités en français, anglais et chinois.

### Fonctionnalités

**Jeu et mode bureau flottant.** A ou Flèche gauche, B ou Espace, C ou Flèche droite ; Flèche haut/bas ou molette / trackpad (avec filtrage d'inertie fluide) tournent la molette de zoom. Toutes les touches et boutons de souris se redéfinissent dans **Commandes**.

Le mode jeu retire le cadre de la fenêtre et laisse la console flotter sur le bureau, découpée à sa silhouette. Un clic droit ouvre le menu contextuel doté d'une **barre d'icônes fixe en haut** (Accueil, Pause/Lecture, taille `-`/`+`, Écran seul, Son, Toujours devant, Réduire, Fermer) pour accéder à l'essentiel sans défiler. Le survol de la console dans la fenêtre principale affiche aussi des boutons rapides `-`, `+` et Écran seul.

<div align="center">
<img src="assets/screenshots/game-mode.png" alt="Mode jeu flottant et menu contextuel compact" width="460">
</div>

> **Si un carré noir entoure la console sous Windows.** Ouvrez **Réglages** et cochez **Découper la fenêtre à la forme de la coque** pour utiliser le découpage natif de Windows. macOS compose la transparence nativement ; sous Linux sans compositeur, désactivez le fond transparent dans le même panneau.

**Mes parties et points de reprise.** Chaque emplacement affiche la miniature du Tama décodée depuis votre dump, son nom, le niveau de planète, ses jauges, son âge et son état de santé. Création, duplication, renommage et suppression sont intégrés.

Les points de reprise (`.tamastate`) figent toute la machine : historique fin pendant 12 heures puis un point automatique par jour pendant 30 jours, avec aperçu d'écran, miniature, filtre calendrier (jour précédent/suivant) et filtre Protégés. Ils peuvent être protégés, exportés ou importés, et reprennent sans pause par défaut (réglable dans **Réglages**).

<div align="center">
<img src="assets/screenshots/saves.png" alt="Mes parties avec miniatures de Tamas, jauges et points de reprise" width="880">
</div>

**Atelier (Coques illustrées et classiques).** Capybara utilise par défaut des coques illustrées avec boutons et molette animés (coques Paradise illustrées par `@katubug`, ainsi qu'une coque illustrée assortie pour My Lab). Vous pouvez importer votre propre image PNG comme faceplate, télécharger le gabarit PNG exact (Paradise ou My Lab) pour la créer dans votre éditeur d'image, régler le cadrage, l'**opacité de la faceplate** et un effet de **plaque transparente brillante**. Le texte du titre, sa taille, sa position et sa couleur se règlent par console. Les coques vectorielles classiques personnalisables (couleurs, masques, relief, ombres) restent disponibles à tout moment.

<div align="center">
<img src="assets/screenshots/workshop.png" alt="Atelier de coques, faceplate et reflet plaque brillante" width="880">
</div>

**Bonus & Jeu.** Un ensemble d'outils sûrs sur la partie en cours, toujours précédés d'un point de retour protégé :

- **Général** : Gotchi Points (ajouts rapides ou montant exact, sur Paradise et My Lab), soins rapides, **Appeler / Faire partir la nounou**, **Réveiller / Endormir**, **Maintien en vie automatique** (auto-soin en direct en SRAM sans redémarrer la console), déclenchement d'évolution, niveau de planète, résurrection directe d'anciens Tamas, et **éditeur d'espèce, yeux et couleurs** avec aperçu 64 x 64 en direct.
- **Champs & Étoiles** : résidents des champs et étoiles souvenirs avec miniatures ROM, échange (Swap) avec un adulte du champ, déplacement entre champs.
- **Objets (Sac d'objets et Objets Labo ARC2)** : deux sous-onglets dédiés. Gérez votre sac avec les icônes ROM, ou parcourez les **Objets Labo ARC2** scannés automatiquement dans vos propres dumps locaux (My Lab et Paradise, aucun fichier tiers embarqué dans Capybara). Installez jusqu'à 40 objets distincts et utilisez l'**Atelier ARC2** pour personnaliser nom, prix et sprites depuis vos PNG ou exporter en `.bin`.
- **Missions & Livre** : les 22 missions en cartes illustrées (sprites ROM + barres de progression), plus le **Carnet Labo / Microscope (Lab Stickers)** pour débloquer les vignettes par personnage ou tout débloquer en un clic.
- **Horloge & Visites** : **Synchroniser l'heure avec le PC** en un clic (aussi disponible dans **Réglages**), décalage horaire et import/export de visiteurs `.ghost`.

<div align="center">
<img src="assets/screenshots/bonus-general.png" alt="Bonus et Jeu : soins, niveau et éditeur espèce/gènes" width="880">
</div>

<div align="center">
<img src="assets/screenshots/bonus-items.png" alt="Galerie d'objets et Atelier ARC2 personnalisé" width="880">
</div>

<div align="center">
<img src="assets/screenshots/bonus-missions.png" alt="Missions illustrées et Carnet Labo Stickers" width="880">
</div>

**Playdate & Breed locale et liaison série UART.** Dans **Bonus & Jeu > Playdate & Breed**, connectez en un clic votre console active à une autre sauvegarde Paradise locale (ou lancez un visiteur temporaire prêt à se connecter) via un câble virtuel en mémoire pour les rendez-vous, reproductions et cadeaux sans seconde fenêtre.

<div align="center">
<img src="assets/screenshots/bonus-link.png" alt="Liaison locale Playdate et Breed" width="880">
</div>

Le contrôleur UART1 à 460800 bauds et son pont hôte restent accessibles dans **Outils avancés > UART** (PTY virtuel sur macOS/Linux, ports COM appairés sur Windows et profils multi-machines).

**Captures, Écran seul et Vue navigateur.** Captures PNG 4x, enregistrement GIF (10 fps) et MP4 (30 fps avec le son émulé via FFmpeg), mode **Écran seul** (1x à 4x avec bouton de retour coque), et serveur web local pour jouer depuis un téléphone sur votre réseau.

### Où vont vos fichiers

| Système | Dossier |
|---|---|
| Windows | `%APPDATA%\Capybara\data` |
| macOS | `~/Library/Application Support/Capybara` |
| Linux | `~/.local/share/capybara` |

### État

| Domaine | État |
|---|---|
| Cœur ARMv7-M, Thumb-2 | Exécute le firmware d'usine plus vite que le temps réel |
| Écran, 128 x 128 et 160 x 128 RGB565 | Complet |
| Boutons, molette, veille profonde et réveil matériel | Complet |
| Horloge temps réel, calendrier, synchro PC | Complet |
| Sauvegardes persistantes, portraits et points de reprise | Complet |
| Son | Complet |
| Liaison série (`0x4000B000`) et Playdate/Breed locale | Complet (câble virtuel en mémoire + pont hôte PTY/COM à 460800 bauds) |
| Éditions Paradise | Toutes testées : Land, Water, Sky, Jade Forest, White Glacier, Orange Tropical, Neon Planets |
| My Lab | Testé : démarre et se joue dans sa coque illustrée, carte SD en lecture seule sur dossier local |

Si vous rencontrez un bug sur une édition, signalez-le dans les [issues GitHub](https://github.com/infinition/capybara/issues).

### Compiler

```sh
cargo build --release
```

Pour générer l'application macOS Apple Silicon :

```sh
sh scripts/package-macos.sh
```

### Soutenir

<a href="https://www.buymeacoffee.com/infinition"><img src="https://img.shields.io/badge/Buy%20me%20a%20coffee-infinition-yellow" alt="Buy me a coffee"></a>

### Mention légale

Capybara est un travail indépendant de rétro-ingénierie à des fins d'interopérabilité. Il n'est ni affilié, ni approuvé, ni lié à Bandai. Tamagotchi et Tamagotchi Paradise sont des marques déposées de Bandai. Aucun firmware, aucune ROM, aucune clé et aucun élément graphique ou sonore de la console n'est contenu dans ce dépôt ni dans les exécutables publiés.

Distribué sous licence GNU General Public License v3.0. Voir [LICENSE](LICENSE).

---

<a name="zhongwen"></a>

## 简体中文

Capybara 可在电脑上运行 Tamagotchi Paradise 真机原厂固件。它不是游戏重制版，而是用 Rust 从零实现的 ARMv7-M 内核，所有未公开文档的 SNC73410 外设均基于真机实测建模。

固件正常启动、孵蛋、走时（关窗后时钟继续推进）、休眠与唤醒，所有版本均已测试：**Land、Water、Sky、Jade Forest、White Glacier、Orange Tropical 与 Neon Planets**。

**My Lab** 固件同样支持，配备专属白蓝配色插画蛋壳外观（原生 160 x 128 横屏 LCD、三按键、无旋钮），可将电脑上的本地文件夹作为模拟 SD 卡使用。

<div align="center">
<img src="assets/screenshots/console.png" alt="Capybara 主页深色界面与插画外观" width="880">
</div>

### 准备与上手

Capybara 不附带任何固件、密钥或第三方图像音频素材，您需要提供从自己主机闪存芯片读出的 16 MB `.bin` 转储文件。导入加密转储后，程序会在约一分钟内自动找回 32 位设备密钥并启动。

1. 从 [Releases](https://github.com/infinition/capybara/releases) 下载对应平台版本或自行编译。
2. macOS 用户拖入“应用程序”后执行一次清除隔离属性：
   ```sh
   xattr -cr /Applications/Capybara.app
   ```
3. 导入您的 16 MB 固件转储并开始游玩。内置 **帮助** 标签页提供中文、英文与法文完整说明。

### 主要功能

- **悬浮游玩与固定图标右键菜单**：桌面无边框悬浮窗口，右键菜单顶部带有固定图标栏（主页、暂停/继续、缩放 `-`/`+`、仅画面、声音、置顶、最小化、关闭），无需滚屏即可直达常用操作。
- **我的存档与 30 天恢复点历史**：存档列表与 `.tamastate` 恢复点均显示角色缩略图、名称、等级与状态；保留 12 小时精细记录外加 30 天每日自动快照，内置日历按天筛选（前一天/后一天）与受保护筛选。
- **工坊与外观定制**：默认配备带动画按键与旋钮的插画外观（Paradise 插画由 `@katubug` 绘制，并配有 My Lab 专属插画外观），支持导入自定义 PNG 面板、下载精确尺寸 PNG 模板，以及调节 **面板不透明度** 与 **高光透明盖板** 反光效果；经典矢量外观依然保留。
- **扩展与玩法（Bonus & Play）**：所有修改前自动创建受保护恢复点。涵盖 Gotchi Points（含 My Lab）、一键照料、**呼叫/送走保姆**、**唤醒/哄睡**、**自动维持存活（后台实时照料不重启）**、触发进化、星球等级、物种/眼睛/配色实时编辑器、场地居民互换（Swap）与复活、道具背包与本地固件自动扫描的 **ARC2 实验室道具**（40 个独立槽位，内置 PNG 替换与名称/价格自定义工坊）、带 ROM 图标和进度条的 22 项任务、**实验室图鉴 / 显微镜贴纸（Lab Stickers）** 一键解锁、一键同步电脑时间，以及 `.ghost` 访客导入导出。
- **本地互动 / 繁殖（Playdate & Breed）与 UART 串口**：内置内存虚拟连线，一键连接另一个本地 Paradise 存档或临时就绪访客副本进行约会互动、繁殖与送礼；同时保留 460800 波特 UART1 主机桥接（macOS/Linux 虚拟 PTY、Windows 虚拟 COM 串口对）与多机模式。
- **截图录屏与局域网游玩**：支持 4 倍清晰 PNG 截图、GIF、带模拟游戏音频的 MP4 录制（需 FFmpeg），以及局域网浏览器遥控。

### 文件存放位置

| 系统 | 目录 |
|---|---|
| Windows | `%APPDATA%\Capybara\data` |
| macOS | `~/Library/Application Support/Capybara` |
| Linux | `~/.local/share/capybara` |

### 编译与法律声明

```sh
cargo build --release
```

Capybara 是出于互操作目的的独立逆向工程项目，与 Bandai 无关，亦未获其背书或授权。本仓库及发布包不包含任何主机固件、ROM、密钥或第三方音画素材。遵循 GNU General Public License v3.0 协议，详见 [LICENSE](LICENSE)。
