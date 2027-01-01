#![allow(dead_code)]

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Language {
    #[default]
    Fr,
    En,
    Zh,
}

impl Language {
    pub fn code(&self) -> &'static str {
        match self {
            Language::Fr => "fr",
            Language::En => "en",
            Language::Zh => "zh",
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            Language::Fr => "Français",
            Language::En => "English",
            Language::Zh => "简体中文",
        }
    }

    /// Libelle court du selecteur de langue.
    pub fn sigle(&self) -> &'static str {
        match self {
            Language::Fr => "FR",
            Language::En => "EN",
            Language::Zh => "中文",
        }
    }

    /// Relit le code enregistre dans les preferences. Un code inconnu
    /// retombe sur le francais, comme avant l'arrivee du chinois.
    pub fn depuis_code(code: &str) -> Self {
        match code {
            "en" => Language::En,
            "zh" => Language::Zh,
            _ => Language::Fr,
        }
    }
}

pub struct I18n {
    current_lang: Language,
    fr_dict: HashMap<String, String>,
    en_dict: HashMap<String, String>,
    zh_dict: HashMap<String, String>,
}

impl Default for I18n {
    fn default() -> Self {
        Self::new(Language::Fr)
    }
}

impl I18n {
    pub fn new(lang: Language) -> Self {
        let fr_raw = include_str!("../i18n/fr.json");
        let en_raw = include_str!("../i18n/en.json");
        let zh_raw = include_str!("../i18n/zh.json");

        let fr_dict: HashMap<String, String> =
            serde_json::from_str(fr_raw).unwrap_or_default();
        let en_dict: HashMap<String, String> =
            serde_json::from_str(en_raw).unwrap_or_default();
        let zh_dict: HashMap<String, String> =
            serde_json::from_str(zh_raw).unwrap_or_default();

        Self {
            current_lang: lang,
            fr_dict,
            en_dict,
            zh_dict,
        }
    }

    pub fn set_language(&mut self, lang: Language) {
        self.current_lang = lang;
    }

    pub fn language(&self) -> Language {
        self.current_lang
    }

    /// Choisit un libelle court sans obliger chaque panneau a creer une cle
    /// JSON pour ses termes techniques.
    pub fn choisir<'a>(&self, francais: &'a str, anglais: &'a str) -> &'a str {
        match self.current_lang {
            Language::Fr => francais,
            Language::En => anglais,
            // Le chinois est range par texte anglais : les appels existants
            // n'ont pas a changer, et un libelle absent reste en anglais.
            Language::Zh => match libelles_zh().get(anglais) {
                Some(zh) => *zh,
                None => anglais,
            },
        }
    }

    pub fn t(&self, key: &str) -> String {
        let dict = match self.current_lang {
            Language::Fr => &self.fr_dict,
            Language::En => &self.en_dict,
            Language::Zh => &self.zh_dict,
        };

        if let Some(val) = dict.get(key) {
            return val.clone();
        }

        // Fallback to English if not found
        if let Some(val) = self.en_dict.get(key) {
            return val.clone();
        }

        key.to_string()
    }

    pub fn t_args(&self, key: &str, args: &[(&str, &str)]) -> String {
        let mut template = self.t(key);
        for (k, v) in args {
            let placeholder = format!("{{{}}}", k);
            template = template.replace(&placeholder, v);
        }
        template
    }
}

/// Traductions chinoises des libelles passes a `choisir`, indexees par le
/// texte anglais. Lues une seule fois puis gardees pour toute la vie du
/// programme, ce qui permet de rendre des `&'static str`.
fn libelles_zh() -> &'static HashMap<&'static str, &'static str> {
    static TABLE: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let brut: HashMap<String, String> =
            serde_json::from_str(include_str!("../i18n/zh_libelles.json")).unwrap_or_default();
        brut.into_iter()
            .map(|(anglais, chinois)| {
                let anglais: &'static str = Box::leak(anglais.into_boxed_str());
                let chinois: &'static str = Box::leak(chinois.into_boxed_str());
                (anglais, chinois)
            })
            .collect()
    })
}

/// Ajoute une police systeme capable d'afficher le chinois. Les polices
/// livrees avec egui n'ont aucun caractere CJK : sans elle, le chinois
/// s'afficherait en carres. Elle passe en dernier recours, le latin garde
/// donc la police d'origine. Rend faux si aucune police n'a ete trouvee.
pub fn installer_police_cjk(ctx: &egui::Context) -> bool {
    let mut candidats: Vec<std::path::PathBuf> = Vec::new();
    if cfg!(target_os = "windows") {
        let windows = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".to_owned());
        for nom in ["msyh.ttc", "msyh.ttf", "simhei.ttf", "simsun.ttc", "Deng.ttf"] {
            candidats.push(std::path::Path::new(&windows).join("Fonts").join(nom));
        }
    } else if cfg!(target_os = "macos") {
        for chemin in [
            "/System/Library/Fonts/PingFang.ttc",
            "/System/Library/Fonts/Hiragino Sans GB.ttc",
            "/System/Library/Fonts/STHeiti Medium.ttc",
            "/System/Library/Fonts/STHeiti Light.ttc",
            "/Library/Fonts/Arial Unicode.ttf",
        ] {
            candidats.push(chemin.into());
        }
    } else {
        for chemin in [
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
            "/usr/share/fonts/wenquanyi/wqy-microhei/wqy-microhei.ttc",
            "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc",
            "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf",
        ] {
            candidats.push(chemin.into());
        }
    }

    let mut polices = egui::FontDefinitions::default();
    polices.font_data.insert("nunito".into(),egui::FontData::from_static(include_bytes!("../assets/fonts/Nunito-550.ttf")).into());
    polices.font_data.insert("nunito-bold".into(),egui::FontData::from_static(include_bytes!("../assets/fonts/Nunito-800.ttf")).into());
    polices.families.entry(egui::FontFamily::Proportional).or_default().insert(0,"nunito".into());
    let mut titres=polices.families[&egui::FontFamily::Proportional].clone();
    titres.insert(0,"nunito-bold".into());
    polices.families.insert(egui::FontFamily::Name("titre".into()),titres);
    for chemin in candidats {
        let Ok(octets) = std::fs::read(&chemin) else { continue };
        if !ressemble_a_une_police(&octets) {
            continue;
        }

        polices
            .font_data
            .insert("cjk".to_owned(), egui::FontData::from_owned(octets).into());
        for famille in [egui::FontFamily::Proportional, egui::FontFamily::Monospace,egui::FontFamily::Name("titre".into())] {
            polices.families.entry(famille).or_default().push("cjk".to_owned());
        }
        ctx.set_fonts(polices);
        log::info!("police CJK : {}", chemin.display());
        return true;
    }
    ctx.set_fonts(polices);
    log::warn!("aucune police CJK trouvee, le chinois s'affichera mal");
    false
}

/// egui panique sur une police illisible : on ne lui passe qu'un fichier qui
/// commence comme une TrueType, une OpenType ou une collection.
fn ressemble_a_une_police(octets: &[u8]) -> bool {
    matches!(
        octets.get(..4),
        Some([0, 1, 0, 0]) | Some([b'O', b'T', b'T', b'O']) | Some([b't', b'r', b'u', b'e']) | Some([b't', b't', b'c', b'f'])
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_i18n_translation() {
        assert_eq!(I18n::default().language(), Language::Fr);
        let i18n = I18n::new(Language::Fr);
        assert_eq!(i18n.t("stage_baby"), "Bébé");
        assert_eq!(
            i18n.t_args("dialog_feed_success", &[("name", "Mametchi")]),
            "Mametchi a bien mangé."
        );
    }

    #[test]
    fn test_i18n_chinois() {
        let i18n = I18n::new(Language::Zh);
        assert_eq!(i18n.t("stage_baby"), "婴儿期");
        assert_eq!(
            i18n.t_args("dialog_feed_success", &[("name", "Mametchi")]),
            "Mametchi 吃得很开心。"
        );
        assert_eq!(i18n.choisir("Annuler", "Cancel"), "取消");
        // Un libelle sans traduction reste en anglais.
        assert_eq!(i18n.choisir("Inconnu", "Unknown label"), "Unknown label");
        assert_eq!(Language::depuis_code("zh"), Language::Zh);
        assert_eq!(Language::depuis_code("??"), Language::Fr);
    }

    #[test]
    fn test_libelles_zh_complets() {
        let brut: HashMap<String, String> =
            serde_json::from_str(include_str!("../i18n/zh_libelles.json")).expect("zh_libelles.json");
        assert!(brut.len() > 300);
        assert!(brut.values().all(|v| !v.trim().is_empty()));
        let en: HashMap<String, String> =
            serde_json::from_str(include_str!("../i18n/en.json")).unwrap();
        let zh: HashMap<String, String> =
            serde_json::from_str(include_str!("../i18n/zh.json")).expect("zh.json");
        for cle in en.keys() {
            assert!(zh.contains_key(cle), "cle manquante dans zh.json : {cle}");
        }
    }

    #[test]
    fn memes_cles_dans_les_trois_langues() {
        let i = I18n::new(Language::Fr);
        assert!(!i.fr_dict.is_empty());
        for autre in [&i.en_dict, &i.zh_dict] {
            assert_eq!(i.fr_dict.len(), autre.len());
            for cle in i.fr_dict.keys() {
                assert!(autre.contains_key(cle), "{cle}");
            }
        }
    }
}
