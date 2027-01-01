use egui::Color32;

use crate::emulator::Edition;

/// Couleur de coque, une par edition sortie.
///
/// Bandai a sorti six coques entre juillet 2025 et juillet 2026 : Pink Land,
/// Blue Water et Purple Sky pour la premiere vague, Jade Forest pour la
/// deuxieme, Orange Tropics et White Glacier pour la troisieme. La coque
/// ressemble a celle de la Tamagotchi Pix : sa moitie haute porte un motif de
/// coquille fendue et n'est pas de la meme couleur que le corps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellColor {
    PinkLand,
    BlueWater,
    PurpleSky,
    JadeForest,
    OrangeTropics,
    WhiteGlacier,
    Neon,
    Earth,
    MyLab,
}

/// Les couleurs d'une coque.
///
/// Sur la console, les boutons et la molette ne sont pas de la couleur du
/// corps : ils tranchent, en vert d'eau sur la rose, en violet sur la bleue.
/// C'est `accent` qui porte cette seconde couleur. `motif` est celle du decor
/// imprime autour de l'ecran, propre au theme de chaque edition.
pub struct Palette {
    pub corps: Color32,
    pub calotte: Color32,
    pub ombre: Color32,
    pub bouton: Color32,
    pub accent: Color32,
    pub motif: Color32,
}

impl ShellColor {
    pub fn palette(&self) -> (Color32, Color32, Color32) {
        let p = self.couleurs();
        (p.corps, p.ombre, p.bouton)
    }

    pub fn couleurs(&self) -> Palette {
        match self {
            ShellColor::Earth => Palette {
                corps: Color32::from_rgb(63, 180, 179),
                calotte: Color32::from_rgb(181, 244, 173),
                ombre: Color32::from_rgb(33, 97, 122),
                bouton: Color32::from_rgb(255, 201, 111),
                accent: Color32::from_rgb(249, 167, 107),
                motif: Color32::from_rgb(126, 214, 210),
            },
            ShellColor::Neon => Palette {
                corps: Color32::from_rgb(25, 37, 103),
                calotte: Color32::from_rgb(199, 229, 95),
                ombre: Color32::from_rgb(14, 20, 62),
                bouton: Color32::from_rgb(203, 232, 103),
                accent: Color32::from_rgb(197, 224, 106),
                motif: Color32::from_rgb(76, 92, 164),
            },
            ShellColor::PinkLand => Palette {
                corps: Color32::from_rgb(245, 153, 187),
                calotte: Color32::from_rgb(57, 205, 176),
                ombre: Color32::from_rgb(166, 76, 114),
                bouton: Color32::from_rgb(66, 209, 182),
                accent: Color32::from_rgb(68, 202, 181),
                motif: Color32::from_rgb(252, 198, 218),
            },
            ShellColor::BlueWater => Palette {
                corps: Color32::from_rgb(120, 195, 235),
                calotte: Color32::from_rgb(81, 138, 214),
                ombre: Color32::from_rgb(52, 102, 168),
                bouton: Color32::from_rgb(90, 146, 217),
                accent: Color32::from_rgb(91, 144, 215),
                motif: Color32::from_rgb(174, 222, 246),
            },
            ShellColor::PurpleSky => Palette {
                corps: Color32::from_rgb(174, 142, 226),
                calotte: Color32::from_rgb(246, 157, 203),
                ombre: Color32::from_rgb(108, 78, 162),
                bouton: Color32::from_rgb(248, 164, 207),
                accent: Color32::from_rgb(238, 160, 205),
                motif: Color32::from_rgb(218, 198, 246),
            },
            ShellColor::JadeForest => Palette {
                corps: Color32::from_rgb(119, 217, 205),
                calotte: Color32::from_rgb(251, 184, 210),
                ombre: Color32::from_rgb(56, 136, 128),
                bouton: Color32::from_rgb(253, 189, 214),
                accent: Color32::from_rgb(242, 184, 211),
                motif: Color32::from_rgb(184, 238, 232),
            },
            ShellColor::OrangeTropics => Palette {
                corps: Color32::from_rgb(247, 98, 151),
                calotte: Color32::from_rgb(250, 169, 64),
                ombre: Color32::from_rgb(166, 46, 94),
                bouton: Color32::from_rgb(252, 175, 73),
                accent: Color32::from_rgb(242, 171, 76),
                motif: Color32::from_rgb(254, 168, 196),
            },
            ShellColor::WhiteGlacier => Palette {
                corps: Color32::from_rgb(212, 207, 240),
                calotte: Color32::from_rgb(156, 158, 225),
                ombre: Color32::from_rgb(112, 110, 168),
                bouton: Color32::from_rgb(163, 165, 227),
                accent: Color32::from_rgb(160, 161, 224),
                motif: Color32::from_rgb(236, 234, 250),
            },
            ShellColor::MyLab => Palette {
                corps: Color32::from_rgb(242, 245, 249),
                calotte: Color32::from_rgb(82, 220, 230),
                ombre: Color32::from_rgb(124, 154, 174),
                bouton: Color32::from_rgb(82, 220, 230),
                accent: Color32::from_rgb(42, 178, 194),
                motif: Color32::from_rgb(154, 226, 244),
            },
        }
    }

    pub fn nom(&self) -> &'static str {
        match self {
            ShellColor::Earth => "Earth",
            ShellColor::Neon => "Neon Planets",
            ShellColor::PinkLand => "Pink Land",
            ShellColor::BlueWater => "Blue Water",
            ShellColor::PurpleSky => "Purple Sky",
            ShellColor::JadeForest => "Jade Forest",
            ShellColor::OrangeTropics => "Orange Tropics",
            ShellColor::WhiteGlacier => "White Glacier",
            ShellColor::MyLab => "My Lab",
        }
    }

    pub const TOUTES: [ShellColor; 9] = [
        ShellColor::PinkLand,
        ShellColor::BlueWater,
        ShellColor::PurpleSky,
        ShellColor::JadeForest,
        ShellColor::OrangeTropics,
        ShellColor::WhiteGlacier,
        ShellColor::Earth,
        ShellColor::Neon,
        ShellColor::MyLab,
    ];

    /// Coque d'origine d'une edition.
    ///
    pub fn pour_edition(edition: Edition) -> Self {
        match edition {
            Edition::Land => ShellColor::PinkLand,
            Edition::Water => ShellColor::BlueWater,
            Edition::Sky => ShellColor::PurpleSky,
            Edition::JadeForest => ShellColor::JadeForest,
            Edition::Earth => ShellColor::Earth,
            Edition::Neon => ShellColor::Neon,
            Edition::Tropics => ShellColor::OrangeTropics,
            Edition::Glacier => ShellColor::WhiteGlacier,
            Edition::Inconnue => ShellColor::BlueWater,
        }
    }
}

#[test]
fn palette_par_edition() {
    for (nom, couleur) in [
        ("Pink Land", ShellColor::PinkLand),
        ("Blue Water", ShellColor::BlueWater),
        ("Purple Sky", ShellColor::PurpleSky),
        ("JADE FOREST", ShellColor::JadeForest),
        ("Earth", ShellColor::Earth),
        ("Neon Planets", ShellColor::Neon),
        ("Tropical", ShellColor::OrangeTropics),
        ("Glacier", ShellColor::WhiteGlacier),
    ] {
        let edition = Edition::depuis_le_nom(std::path::Path::new(nom));
        assert_ne!(edition, Edition::Inconnue);
        assert_eq!(ShellColor::pour_edition(edition), couleur);
    }
}
