use super::*;
use std::path::{Path, PathBuf};

#[derive(Default)]
pub(super) struct Collection {
    pub images: Vec<PathBuf>,
    pub choix: Option<(String, egui::TextureHandle)>,
    pub miniatures: std::collections::HashMap<PathBuf, egui::TextureHandle>,
}
pub(super) fn dossier() -> PathBuf {
    crate::emulator::sauvegarde::dossier_donnees().join("coques")
}

pub(super) fn texture(ctx: &Context, path: &Path, taille: u32) -> Option<egui::TextureHandle> {
    let mut lecteur = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?;
    let mut limites = image::Limits::default();
    limites.max_image_width = Some(4096);
    limites.max_image_height = Some(4096);
    limites.max_alloc = Some(96 * 1024 * 1024);
    lecteur.limits(limites);
    let im = lecteur.decode().ok()?;
    let im = if im.width().max(im.height()) > taille {
        im.thumbnail(taille, taille)
    } else {
        im
    };
    let rgba = im.to_rgba8();
    let data = egui::ColorImage::from_rgba_unmultiplied(
        [rgba.width() as usize, rgba.height() as usize],
        rgba.as_raw(),
    );
    Some(ctx.load_texture(path.to_string_lossy(), data, egui::TextureOptions::LINEAR))
}
impl Collection {
    pub fn relire(&mut self) {
        self.miniatures.clear();
        self.images = std::fs::read_dir(dossier())
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("png")))
            .collect();
        self.images.sort();
    }
    pub fn charger(&mut self, ctx: &Context, nom: &str) -> bool {
        if nom.is_empty() {
            self.choix = None;
            return true;
        }
        let Some(p) = self
            .images
            .iter()
            .find(|p| p.file_name().and_then(|x| x.to_str()) == Some(nom))
        else {
            return false;
        };
        let Some(t) = texture(ctx, p, 1536) else {
            return false;
        };
        self.choix = Some((nom.into(), t));
        true
    }
    pub fn importer(&mut self, ctx: &Context, path: &Path) -> Option<String> {
        let im = texture(ctx, path, 1536)?;
        let nom = path.file_name()?.to_str()?;
        std::fs::create_dir_all(dossier()).ok()?;
        let mut cible = dossier().join(nom);
        if path != cible {
            let base = path.file_stem()?.to_str()?;
            let mut n = 1;
            while cible.try_exists().ok()? {
                n += 1;
                cible = dossier().join(format!("{base}-{n}.png"));
            }
            std::fs::copy(path, &cible).ok()?;
        }
        let nom = cible.file_name()?.to_str()?.to_owned();
        self.relire();
        self.choix = Some((nom.clone(), im));
        Some(nom)
    }
}
