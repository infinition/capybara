use super::*;
use egui::{Color32, Pos2, Rect, TextureHandle};
use image::{Rgba, RgbaImage};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Nombre de frames pre-calculees pour la rotation fluide de la molette PNG.
const FRAMES_MOLETTE: usize = 12;

/// Coque illustree embarquee par defaut (aucun pixel de faceplate Bandai).
pub(crate) struct CoqueIntegree {
    pub id: &'static str,
    pub label: &'static str,
    pub my_lab: bool,
    pub bytes: &'static [u8],
}

pub(crate) const COQUES_INTEGREES: &[CoqueIntegree] = &[
    CoqueIntegree {
        id: "builtin:land",
        label: "Pink Land",
        my_lab: false,
        bytes: include_bytes!("../../assets/coques/land.png"),
    },
    CoqueIntegree {
        id: "builtin:water",
        label: "Blue Water",
        my_lab: false,
        bytes: include_bytes!("../../assets/coques/water.png"),
    },
    CoqueIntegree {
        id: "builtin:sky",
        label: "Purple Sky",
        my_lab: false,
        bytes: include_bytes!("../../assets/coques/sky.png"),
    },
    CoqueIntegree {
        id: "builtin:jade",
        label: "Jade Forest",
        my_lab: false,
        bytes: include_bytes!("../../assets/coques/jade.png"),
    },
    CoqueIntegree {
        id: "builtin:tropics",
        label: "Orange Tropics",
        my_lab: false,
        bytes: include_bytes!("../../assets/coques/tropics.png"),
    },
    CoqueIntegree {
        id: "builtin:glacier",
        label: "White Glacier",
        my_lab: false,
        bytes: include_bytes!("../../assets/coques/glacier.png"),
    },
    CoqueIntegree {
        id: "builtin:neon",
        label: "Neon Planets",
        my_lab: false,
        bytes: include_bytes!("../../assets/coques/neon.png"),
    },
    CoqueIntegree {
        id: "builtin:mylab",
        label: "My Lab",
        my_lab: true,
        bytes: include_bytes!("../../assets/coques/mylab.png"),
    },
];

pub(crate) fn coque_integree(id: &str) -> Option<&'static CoqueIntegree> {
    COQUES_INTEGREES.iter().find(|c| c.id == id)
}

pub(crate) fn id_pour_coque(coque: ShellColor, my_lab: bool) -> &'static str {
    if my_lab || coque == ShellColor::MyLab {
        return "builtin:mylab";
    }
    match coque {
        ShellColor::PinkLand => "builtin:land",
        ShellColor::BlueWater => "builtin:water",
        ShellColor::PurpleSky => "builtin:sky",
        ShellColor::JadeForest | ShellColor::Earth => "builtin:jade",
        ShellColor::OrangeTropics => "builtin:tropics",
        ShellColor::WhiteGlacier => "builtin:glacier",
        ShellColor::Neon => "builtin:neon",
        ShellColor::MyLab => "builtin:mylab",
    }
}

pub(crate) fn id_par_defaut(edition: crate::emulator::Edition, my_lab: bool) -> &'static str {
    if my_lab {
        return "builtin:mylab";
    }
    id_pour_coque(ShellColor::pour_edition(edition), false)
}

/// Calques extraits automatiquement d'une illustration PNG (gabarit Paradise
/// a 6 ou 7 ilots avec molette, ou gabarit My Lab sans molette).
#[derive(Clone)]
pub(crate) struct CoqueAnimee {
    /// Corps + calotte d'origine + joints bouches (et logements de boutons).
    pub corps: TextureHandle,
    /// Faceplate originale Capybara separee (Paradise), remplacable directement
    /// par un papier personnalise (`habits.papier`). Le rectangle normalise est
    /// strictement carre dans le canevas du PNG pour un alignement 1:1.
    pub faceplate: Option<(TextureHandle, Rect)>,
    /// Masque alpha carre (1:1 avec `faceplate.1`) qui decoupe proprement tout
    /// papier personnalise importe sur la forme exacte de l'ouverture.
    pub faceplate_masque: Option<Arc<RgbaImage>>,
    /// Gabarit PNG carre (1:1 avec `faceplate.1`) telechargeable pour creer une
    /// faceplate sur mesure dans Photoshop, GIMP ou Procreate.
    pub faceplate_gabarit: Option<Arc<RgbaImage>>,
    /// Rectangle normalise (0..1) de la dalle LCD dans le canevas du PNG.
    pub lcd_rect: Rect,
    /// Sprites des 3 boutons [A, B, C] et leurs rectangles normalises (0..1).
    pub boutons: [(TextureHandle, Rect); 3],
    /// Frames de la molette qui tourne et son rectangle normalise (`None` sur My Lab).
    pub molette: Option<(Vec<TextureHandle>, Rect)>,
    /// Couleur d'accent echantillonnee sur la calotte pour le titre.
    pub couleur_titre: Color32,
}

#[derive(Clone)]
pub(crate) struct Illustration {
    /// Apercu complet propre (sans faceplate Bandai), ou texture brute en repli.
    pub apercu: TextureHandle,
    /// Version decoupee et animee si le PNG suit le gabarit Paradise ou My Lab.
    pub animee: Option<CoqueAnimee>,
}

#[derive(Default)]
pub(super) struct Collection {
    pub images: Vec<PathBuf>,
    pub choix: Option<(String, Illustration)>,
    pub miniatures: std::collections::HashMap<String, TextureHandle>,
}

pub(super) fn dossier() -> PathBuf {
    crate::emulator::sauvegarde::dossier_donnees().join("coques")
}

fn decoder_rgba_lecteur<R: std::io::BufRead + std::io::Seek>(
    mut lecteur: image::ImageReader<R>,
    taille_max: u32,
) -> Option<RgbaImage> {
    let mut limites = image::Limits::default();
    limites.max_image_width = Some(4096);
    limites.max_image_height = Some(4096);
    limites.max_alloc = Some(96 * 1024 * 1024);
    lecteur.limits(limites);
    let im = lecteur.decode().ok()?;
    let im = if im.width().max(im.height()) > taille_max {
        im.thumbnail(taille_max, taille_max)
    } else {
        im
    };
    Some(im.to_rgba8())
}

fn charger_rgba(path: &Path, taille_max: u32) -> Option<RgbaImage> {
    let lecteur = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?;
    decoder_rgba_lecteur(lecteur, taille_max)
}

fn charger_rgba_memoire(bytes: &[u8], taille_max: u32) -> Option<RgbaImage> {
    let lecteur = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    decoder_rgba_lecteur(lecteur, taille_max)
}

fn vers_texture(ctx: &Context, nom: String, rgba: &RgbaImage) -> TextureHandle {
    let data = egui::ColorImage::from_rgba_unmultiplied(
        [rgba.width() as usize, rgba.height() as usize],
        rgba.as_raw(),
    );
    ctx.load_texture(nom, data, egui::TextureOptions::LINEAR)
}

pub(super) fn texture(ctx: &Context, path: &Path, taille: u32) -> Option<TextureHandle> {
    let rgba = charger_rgba(path, taille)?;
    Some(vers_texture(ctx, path.to_string_lossy().into_owned(), &rgba))
}

fn miniature_depuis_rgba(ctx: &Context, cle: &str, rgba: RgbaImage, taille: u32) -> TextureHandle {
    let propre = if let Some(d) = decouper_coque(&rgba) {
        let mut ap = d.apercu;
        if ap.width().max(ap.height()) > taille {
            ap = image::DynamicImage::ImageRgba8(ap)
                .thumbnail(taille, taille)
                .to_rgba8();
        }
        ap
    } else if rgba.width().max(rgba.height()) > taille {
        image::DynamicImage::ImageRgba8(rgba)
            .thumbnail(taille, taille)
            .to_rgba8()
    } else {
        rgba
    };
    vers_texture(ctx, format!("mini:{cle}"), &propre)
}

fn construire_illustration(ctx: &Context, cle: &str, rgba: RgbaImage) -> Illustration {
    let decoupe = decouper_coque(&rgba).or_else(|| decouper_coque_mylab(&rgba));
    if let Some(d) = decoupe {
        let apercu = vers_texture(ctx, format!("apercu:{cle}"), &d.apercu);
        let corps = vers_texture(ctx, format!("corps:{cle}"), &d.corps);
        let faceplate = d
            .faceplate
            .map(|(im, rect)| (vers_texture(ctx, format!("face:{cle}"), &im), rect));
        let boutons = std::array::from_fn(|i| {
            let (ref im, rect) = d.boutons[i];
            (vers_texture(ctx, format!("btn{i}:{cle}"), im), rect)
        });
        let molette = d.molette.map(|(frames, rect)| {
            let texs = frames
                .iter()
                .enumerate()
                .map(|(k, im)| vers_texture(ctx, format!("roue{k}:{cle}"), im))
                .collect();
            (texs, rect)
        });
        Illustration {
            apercu,
            animee: Some(CoqueAnimee {
                corps,
                faceplate,
                faceplate_masque: d.faceplate_masque.map(Arc::new),
                faceplate_gabarit: d.faceplate_gabarit.map(Arc::new),
                lcd_rect: d.lcd_rect,
                boutons,
                molette,
                couleur_titre: d.couleur_titre,
            }),
        }
    } else {
        let apercu = vers_texture(ctx, cle.to_string(), &rgba);
        Illustration {
            apercu,
            animee: None,
        }
    }
}

fn charger_illustration(ctx: &Context, path: &Path) -> Option<Illustration> {
    let rgba = charger_rgba(path, 1536)?;
    let cle = path.to_string_lossy();
    Some(construire_illustration(ctx, &cle, rgba))
}

impl Collection {
    pub fn relire(&mut self) {
        self.miniatures
            .retain(|k, _| k.starts_with("builtin:"));
        self.images = std::fs::read_dir(dossier())
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("png")))
            .collect();
        self.images.sort();
    }

    pub fn miniature_par_id(&mut self, ctx: &Context, id: &str, taille: u32) -> Option<TextureHandle> {
        if let Some(t) = self.miniatures.get(id) {
            return Some(t.clone());
        }
        let rgba = if let Some(b) = coque_integree(id) {
            charger_rgba_memoire(b.bytes, 1536)?
        } else {
            let p = dossier().join(id);
            charger_rgba(&p, 1536)?
        };
        let tex = miniature_depuis_rgba(ctx, id, rgba, taille);
        self.miniatures.insert(id.to_string(), tex.clone());
        Some(tex)
    }

    pub fn charger(&mut self, ctx: &Context, nom: &str) -> bool {
        if nom.is_empty() || nom == crate::gui::fond::ILLUSTRATION_CLASSIQUE {
            self.choix = None;
            return true;
        }
        if self.choix.as_ref().is_some_and(|(cur, _)| cur == nom) {
            return true;
        }
        if let Some(b) = coque_integree(nom) {
            let Some(rgba) = charger_rgba_memoire(b.bytes, 1536) else {
                return false;
            };
            let ill = construire_illustration(ctx, b.id, rgba);
            self.choix = Some((nom.into(), ill));
            return true;
        }
        let p = self
            .images
            .iter()
            .find(|p| p.file_name().and_then(|x| x.to_str()) == Some(nom))
            .cloned()
            .unwrap_or_else(|| dossier().join(nom));
        if !p.is_file() {
            return false;
        }
        let Some(ill) = charger_illustration(ctx, &p) else {
            return false;
        };
        self.choix = Some((nom.into(), ill));
        true
    }
    pub fn importer(&mut self, ctx: &Context, path: &Path) -> Option<String> {
        let ill = charger_illustration(ctx, path)?;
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
        self.choix = Some((nom.clone(), ill));
        Some(nom)
    }
}

// ---------------------------------------------------------------------------
// Segmentation automatique des illustrations PNG a 7 ilots et animation molette
// ---------------------------------------------------------------------------

struct Composante {
    id: u16,
    aire: usize,
    x0: u32,
    y0: u32,
    x1: u32,
    y1: u32,
}

impl Composante {
    fn cx(&self) -> f32 {
        (self.x0 + self.x1) as f32 * 0.5
    }
    fn cy(&self) -> f32 {
        (self.y0 + self.y1) as f32 * 0.5
    }
    fn largeur(&self) -> u32 {
        self.x1.saturating_sub(self.x0) + 1
    }
    fn hauteur(&self) -> u32 {
        self.y1.saturating_sub(self.y0) + 1
    }
}

struct DecoupeBrute {
    corps: RgbaImage,
    faceplate: Option<(RgbaImage, Rect)>,
    faceplate_masque: Option<RgbaImage>,
    faceplate_gabarit: Option<RgbaImage>,
    lcd_rect: Rect,
    apercu: RgbaImage,
    boutons: [(RgbaImage, Rect); 3],
    molette: Option<(Vec<RgbaImage>, Rect)>,
    couleur_titre: Color32,
}

fn melanger_sur(dst: &mut Rgba<u8>, src: Rgba<u8>) {
    let sa = src[3] as u32;
    if sa == 0 {
        return;
    }
    if sa == 255 || dst[3] == 0 {
        *dst = src;
        return;
    }
    let da = dst[3] as u32;
    let inv = 255 - sa;
    let out_a = sa + (da * inv + 127) / 255;
    if out_a == 0 {
        *dst = Rgba([0, 0, 0, 0]);
        return;
    }
    for c in 0..3 {
        let num = src[c] as u32 * sa * 255 + dst[c] as u32 * da * inv;
        dst[c] = (num / (out_a * 255)).min(255) as u8;
    }
    dst[3] = out_a.min(255) as u8;
}

fn echantillonner_composante(
    rgba: &RgbaImage,
    labels: &[u16],
    comp_id: u16,
) -> [u8; 3] {
    let mut r: u64 = 0;
    let mut g: u64 = 0;
    let mut b: u64 = 0;
    let mut n: u64 = 0;
    let w = rgba.width() as usize;
    let raw = rgba.as_raw();
    for (idx, &lab) in labels.iter().enumerate() {
        if lab == comp_id {
            let off = idx * 4;
            if raw[off + 3] > 220 {
                // Evite le contour tres sombre dans la moyenne de couleur.
                let pr = raw[off] as u64;
                let pg = raw[off + 1] as u64;
                let pb = raw[off + 2] as u64;
                if pr + pg + pb > 75 {
                    r += pr;
                    g += pg;
                    b += pb;
                    n += 1;
                }
            }
        }
    }
    let _ = w;
    if n == 0 {
        return [140, 150, 210];
    }
    [(r / n) as u8, (g / n) as u8, (b / n) as u8]
}

fn teinter(c: [u8; 3], facteur: f32) -> [u8; 3] {
    [
        (c[0] as f32 * facteur).clamp(0.0, 255.0) as u8,
        (c[1] as f32 * facteur).clamp(0.0, 255.0) as u8,
        (c[2] as f32 * facteur).clamp(0.0, 255.0) as u8,
    ]
}

fn mixer(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        (a[0] as f32 * (1.0 - t) + b[0] as f32 * t).clamp(0.0, 255.0) as u8,
        (a[1] as f32 * (1.0 - t) + b[1] as f32 * t).clamp(0.0, 255.0) as u8,
        (a[2] as f32 * (1.0 - t) + b[2] as f32 * t).clamp(0.0, 255.0) as u8,
    ]
}

fn extraire_sprite(
    rgba: &RgbaImage,
    labels: &[u16],
    comp: &Composante,
    marge: u32,
) -> (RgbaImage, Rect) {
    let w = rgba.width();
    let h = rgba.height();
    let x0 = comp.x0.saturating_sub(marge);
    let y0 = comp.y0.saturating_sub(marge);
    let x1 = (comp.x1 + marge).min(w - 1);
    let y1 = (comp.y1 + marge).min(h - 1);
    let sw = x1 - x0 + 1;
    let sh = y1 - y0 + 1;
    let mut out = RgbaImage::new(sw, sh);
    for y in y0..=y1 {
        for x in x0..=x1 {
            let idx = (y * w + x) as usize;
            let px = *rgba.get_pixel(x, y);
            if labels[idx] == comp.id {
                out.put_pixel(x - x0, y - y0, px);
            } else if px[3] > 0 && px[3] <= 20 {
                // Conserve la frange d'anti-aliasing directement adjacente a l'ilot.
                let mut voisin = false;
                for dy in -1i32..=1 {
                    for dx in -1i32..=1 {
                        let nx = x as i32 + dx;
                        let ny = y as i32 + dy;
                        if nx >= 0 && nx < w as i32 && ny >= 0 && ny < h as i32 {
                            if labels[(ny as u32 * w + nx as u32) as usize] == comp.id {
                                voisin = true;
                            }
                        }
                    }
                }
                if voisin {
                    out.put_pixel(x - x0, y - y0, px);
                }
            }
        }
    }
    let rect = Rect::from_min_max(
        Pos2::new(x0 as f32 / w as f32, y0 as f32 / h as f32),
        Pos2::new((x1 + 1) as f32 / w as f32, (y1 + 1) as f32 / h as f32),
    );
    (out, rect)
}

/// Mesure le pas vertical (en pixels) entre deux stries de la molette par
/// autocorrelation de la luminance centrale.
fn pas_stries_molette(sprite: &RgbaImage) -> f32 {
    let w = sprite.width() as usize;
    let h = sprite.height() as usize;
    let mut lum = vec![0.0f32; h];
    let mut valid = vec![false; h];
    for y in 0..h {
        let mut s = 0.0f32;
        let mut n = 0.0f32;
        for x in (w / 4)..(w * 3 / 4) {
            let p = sprite.get_pixel(x as u32, y as u32);
            if p[3] > 200 {
                s += 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32;
                n += 1.0;
            }
        }
        if n > 4.0 {
            lum[y] = s / n;
            valid[y] = true;
        }
    }
    let y_deb = h / 5;
    let y_fin = h * 4 / 5;
    let mut moy = 0.0f32;
    let mut cnt = 0.0f32;
    for y in y_deb..y_fin {
        if valid[y] {
            moy += lum[y];
            cnt += 1.0;
        }
    }
    if cnt < 20.0 {
        return (h as f32 * 0.17).clamp(12.0, 64.0);
    }
    moy /= cnt;
    let p_min = ((h as f32 * 0.12) as usize).max(8);
    let p_max = ((h as f32 * 0.24) as usize).min(h / 3).max(p_min + 1);
    let mut meilleur_pas = (h as f32 * 0.17).round() as usize;
    let mut meilleur_score = f32::NEG_INFINITY;
    for lag in p_min..=p_max {
        let mut num = 0.0f32;
        let mut c = 0.0f32;
        for y in y_deb..(y_fin.saturating_sub(lag)) {
            if valid[y] && valid[y + lag] {
                num += (lum[y] - moy) * (lum[y + lag] - moy);
                c += 1.0;
            }
        }
        if c > 10.0 {
            let score = num / c;
            if score > meilleur_score {
                meilleur_score = score;
                meilleur_pas = lag;
            }
        }
    }
    meilleur_pas as f32
}

fn smoothstep(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Genere `FRAMES_MOLETTE` images fluides de la molette en faisant defiler
/// uniquement les stries interieures dans la silhouette et le contour d'origine,
/// avec fondu progressif et adoucissement en haut et en bas pour eviter tout
/// artefact sur les bords courbes.
fn animer_molette(sprite: &RgbaImage) -> Vec<RgbaImage> {
    let w = sprite.width() as usize;
    let h = sprite.height() as usize;
    let pas = pas_stries_molette(sprite);

    let mut x_gauche = vec![w; h];
    let mut x_droite = vec![0usize; h];
    let mut y_haut = h;
    let mut y_bas = 0usize;
    for y in 0..h {
        for x in 0..w {
            if sprite.get_pixel(x as u32, y as u32)[3] > 20 {
                if x < x_gauche[y] {
                    x_gauche[y] = x;
                }
                if x > x_droite[y] {
                    x_droite[y] = x;
                }
                if y < y_haut {
                    y_haut = y;
                }
                if y > y_bas {
                    y_bas = y;
                }
            }
        }
    }
    if y_bas <= y_haut + 24 {
        return vec![sprite.clone(); FRAMES_MOLETTE];
    }

    let hauteur_utile = (y_bas - y_haut) as f32;
    let y_milieu = (y_haut + y_bas) as f32 * 0.5;
    // On echantillonne une strie centrale propre avec fondu croise aux bords
    // de periode pour une boucle rigoureusement sans couture.
    let bande_haut = (y_milieu - pas * 0.5).clamp(y_haut as f32 + 12.0, y_bas as f32 - pas - 12.0);
    let marge_x = ((w as f32 * 0.085).round() as usize).clamp(5, 12);
    let fondu_x = 7.0f32;
    let marge_y = ((hauteur_utile * 0.075).round() as usize).clamp(10, 20);
    let fondu_y = (hauteur_utile * 0.17).max(16.0);

    let mut frames = Vec::with_capacity(FRAMES_MOLETTE);

    let echantillon = |fx: f32, fy: f32| -> [f32; 4] {
        let x0 = (fx.floor() as isize).clamp(0, w as isize - 1) as u32;
        let x1 = (x0 + 1).min(w as u32 - 1);
        let y0 = (fy.floor() as isize).clamp(0, h as isize - 1) as u32;
        let y1 = (y0 + 1).min(h as u32 - 1);
        let tx = (fx - fx.floor()).clamp(0.0, 1.0);
        let ty = (fy - fy.floor()).clamp(0.0, 1.0);
        let p00 = sprite.get_pixel(x0, y0).0;
        let p10 = sprite.get_pixel(x1, y0).0;
        let p01 = sprite.get_pixel(x0, y1).0;
        let p11 = sprite.get_pixel(x1, y1).0;
        let mut out = [0.0f32; 4];
        for c in 0..4 {
            let top = p00[c] as f32 * (1.0 - tx) + p10[c] as f32 * tx;
            let bot = p01[c] as f32 * (1.0 - tx) + p11[c] as f32 * tx;
            out[c] = top * (1.0 - ty) + bot * ty;
        }
        out
    };

    // Echantillon periodique sans couture : fond progressivement le haut et le bas
    // de la periode avec la strie voisine.
    let echantillon_periodique = |u: f32, phase_y: f32| -> [f32; 4] {
        let r = phase_y.rem_euclid(pas);
        let sy_a = bande_haut + r;
        let sy_a_idx = (sy_a.round() as usize).clamp(y_haut + 1, y_bas.saturating_sub(1));
        let sx_a = x_gauche[sy_a_idx] as f32
            + u * (x_droite[sy_a_idx].saturating_sub(x_gauche[sy_a_idx])) as f32;
        let a = echantillon(sx_a, sy_a);

        // Si une seconde periode existe au-dessus/en-dessous, fondu croise doux
        // sur les 22 % proches de la jonction de boucle.
        let marge_boucle = pas * 0.22;
        if r < marge_boucle && bande_haut + r + pas < y_bas as f32 - 10.0 {
            let sy_b = bande_haut + r + pas;
            let sy_b_idx = (sy_b.round() as usize).clamp(y_haut + 1, y_bas.saturating_sub(1));
            let sx_b = x_gauche[sy_b_idx] as f32
                + u * (x_droite[sy_b_idx].saturating_sub(x_gauche[sy_b_idx])) as f32;
            let b = echantillon(sx_b, sy_b);
            let k = smoothstep(r / marge_boucle);
            let mut out = [0.0f32; 4];
            for c in 0..4 {
                out[c] = b[c] * (1.0 - k) + a[c] * k;
            }
            out
        } else {
            a
        }
    };

    for f in 0..FRAMES_MOLETTE {
        let decalage = (f as f32 / FRAMES_MOLETTE as f32) * pas;
        let mut img = sprite.clone();
        for y in (y_haut + marge_y)..=(y_bas.saturating_sub(marge_y)) {
            if x_droite[y] <= x_gauche[y] + marge_x * 2 + 2 {
                continue;
            }
            let larg_y = (x_droite[y] - x_gauche[y]) as f32;
            let dy_bord = (y - (y_haut + marge_y)).min(y_bas.saturating_sub(marge_y) - y) as f32;
            let wy = smoothstep(dy_bord / fondu_y);

            // Ombrage cylindrique et adoucissement doux vers les extremites haut/bas.
            let t_cyl = (y - y_haut) as f32 / hauteur_utile;
            let sin_cyl = (t_cyl * std::f32::consts::PI).sin();
            let cyl = 0.80 + 0.20 * sin_cyl.powf(0.65);
            // Petit flou vertical progressif pres des bords haut/bas de la roue.
            let flou_r = (1.0 - wy) * 3.0;

            let phase_y = y as f32 - bande_haut - decalage;

            for x in (x_gauche[y] + marge_x)..=(x_droite[y].saturating_sub(marge_x)) {
                let orig = sprite.get_pixel(x as u32, y as u32).0;
                if orig[3] < 200 {
                    continue;
                }
                let dx_bord = (x - (x_gauche[y] + marge_x))
                    .min(x_droite[y].saturating_sub(marge_x) - x) as f32;
                let wx = smoothstep(dx_bord / fondu_x);
                let poids = wx * wy;
                if poids <= 0.005 {
                    continue;
                }
                let u = (x - x_gauche[y]) as f32 / larg_y;
                let src = if flou_r > 0.35 {
                    let s0 = echantillon_periodique(u, phase_y - flou_r);
                    let s1 = echantillon_periodique(u, phase_y);
                    let s2 = echantillon_periodique(u, phase_y + flou_r);
                    [
                        0.25 * s0[0] + 0.50 * s1[0] + 0.25 * s2[0],
                        0.25 * s0[1] + 0.50 * s1[1] + 0.25 * s2[1],
                        0.25 * s0[2] + 0.50 * s1[2] + 0.25 * s2[2],
                        0.25 * s0[3] + 0.50 * s1[3] + 0.25 * s2[3],
                    ]
                } else {
                    echantillon_periodique(u, phase_y)
                };
                if src[3] < 200.0 {
                    continue;
                }
                let mut res = [0u8; 4];
                for c in 0..3 {
                    let v_src = (src[c] * cyl).clamp(0.0, 255.0);
                    res[c] = (orig[c] as f32 * (1.0 - poids) + v_src * poids).clamp(0.0, 255.0)
                        as u8;
                }
                res[3] = orig[3];
                img.put_pixel(x as u32, y as u32, Rgba(res));
            }
        }
        frames.push(img);
    }
    frames
}

/// Peint un motif original Capybara harmonise avec la palette de la coque dans
/// le masque exact de l'ouverture faceplate (sans aucun element Bandai).
fn peindre_faceplate_originale(
    out: &mut RgbaImage,
    face_mask: &[bool],
    face_bounds: (u32, u32, u32, u32),
    cap_col: [u8; 3],
    body_col: [u8; 3],
    lcd_box: (u32, u32, u32, u32),
) {
    let w = out.width();
    let (lx0, ly0, lx1, ly1) = lcd_box;
    // Recouvre de 4 px sous le bord du LCD pour eliminer tout jour de 1 px a droite/bas.
    let skip_x0 = lx0 + 4;
    let skip_y0 = ly0 + 4;
    let skip_x1 = lx1.saturating_sub(4);
    let skip_y1 = ly1.saturating_sub(4);
    let (fx0, fy0, fx1, fy1) = face_bounds;
    let fw = (fx1.saturating_sub(fx0) + 1).max(1) as f32;
    let fh = (fy1.saturating_sub(fy0) + 1).max(1) as f32;

    // Palette harmonisee : degrade lumineux tire de la coque + accents de la calotte.
    let haut = mixer(body_col, [255, 255, 255], 0.30);
    let bas = mixer(body_col, cap_col, 0.35);
    let halo = mixer(cap_col, [255, 255, 255], 0.45);
    let etoile_col = mixer(cap_col, [255, 252, 232], 0.55);
    let anneau_col = mixer(cap_col, [255, 255, 255], 0.38);

    // Petites etoiles et bulles geometriques originales placees autour de l'ecran.
    let decors: [(f32, f32, f32, bool); 12] = [
        (0.14, 0.22, 0.032, true),
        (0.86, 0.20, 0.028, true),
        (0.09, 0.50, 0.022, false),
        (0.91, 0.48, 0.026, false),
        (0.13, 0.76, 0.030, true),
        (0.87, 0.75, 0.030, true),
        (0.24, 0.89, 0.018, false),
        (0.76, 0.89, 0.020, false),
        (0.20, 0.35, 0.015, false),
        (0.81, 0.34, 0.016, false),
        (0.18, 0.63, 0.016, false),
        (0.82, 0.62, 0.018, false),
    ];

    let lcx = (lx0 + lx1) as f32 * 0.5;
    let lcy = (ly0 + ly1) as f32 * 0.5;
    let rayon_halo = (fw.max(fh) * 0.55).max(1.0);
    let bord_lcd = ((w as f32) * 0.004).round() as u32;

    for y in fy0..=fy1 {
        for x in fx0..=fx1 {
            if x >= skip_x0 && x <= skip_x1 && y >= skip_y0 && y <= skip_y1 {
                continue;
            }
            let idx = (y * w + x) as usize;
            if !face_mask[idx] {
                continue;
            }
            let u = (x - fx0) as f32 / fw;
            let v = (y - fy0) as f32 / fh;
            let mut col = mixer(haut, bas, (v * 0.75 + u * 0.25).clamp(0.0, 1.0));

            // Doux halo radial derriere la dalle.
            let d = ((x as f32 - lcx).hypot(y as f32 - lcy) / rayon_halo).clamp(0.0, 1.0);
            let glow = (1.0 - d).powf(2.0) * 0.32;
            col = mixer(col, halo, glow);

            // Bandes diagonales tres subtiles pour donner de la profondeur.
            let onde = (((u * 6.0 + v * 4.0) * std::f32::consts::TAU).sin() * 0.5 + 0.5) * 0.06;
            col = mixer(col, [255, 255, 255], onde);

            // Motifs geometriques (etoiles a 4 branches et petits cercles doux).
            for &(du, dv, dr, est_etoile) in &decors {
                let dx = (u - du) / dr;
                let dy = (v - dv) / dr;
                if dx.abs() > 1.2 || dy.abs() > 1.2 {
                    continue;
                }
                if est_etoile {
                    // Etoile a 4 pointes adoucie : |x|^0.65 + |y|^0.65 < 1.
                    let dist = dx.abs().powf(0.65) + dy.abs().powf(0.65);
                    if dist < 1.0 {
                        let force = (1.0 - dist).clamp(0.0, 1.0);
                        col = mixer(col, etoile_col, force * 0.85);
                    }
                } else {
                    let dist = dx.hypot(dy);
                    if dist < 1.0 {
                        let force = (1.0 - dist).powf(0.7);
                        col = mixer(col, anneau_col, force * 0.65);
                    }
                }
            }

            // Fin lisere fonce autour de la decoupe LCD.
            let pres_lcd = x + bord_lcd >= lx0
                && x <= lx1 + bord_lcd
                && y + bord_lcd >= ly0
                && y <= ly1 + bord_lcd;
            if pres_lcd {
                col = teinter(col, 0.58);
            }

            out.put_pixel(x, y, Rgba([col[0], col[1], col[2], 255]));
        }
    }
}

/// Construit le masque alpha carre (pour decouper les faceplates importees) et
/// le gabarit PNG telechargeable (pour creer une faceplate sur mesure dans
/// Photoshop, GIMP ou Procreate avec un alignement exact 1:1).
fn construire_masque_et_gabarit(
    w: u32,
    h: u32,
    face_mask: &[bool],
    face_mask_dil: &[bool],
    box_carree: (u32, u32, u32),
    lcd_box: (u32, u32, u32, u32),
) -> (RgbaImage, RgbaImage) {
    let (bx0, by0, side) = box_carree;
    let (lx0, ly0, lx1, ly1) = lcd_box;
    let mut masque = RgbaImage::new(side, side);
    let mut gabarit = RgbaImage::new(side, side);

    let dans_mask = |gx: i32, gy: i32| -> bool {
        if gx < 0 || gy < 0 || gx >= w as i32 || gy >= h as i32 {
            return false;
        }
        face_mask[(gy as u32 * w + gx as u32) as usize]
    };

    // Zone guide discrete au-dessus du LCD pour situer l'emplacement du titre.
    let titre_h = ((lx1.saturating_sub(lx0)) as f32 * 0.13).round() as u32;
    let titre_y1 = ly0.saturating_sub(6);
    let titre_y0 = titre_y1.saturating_sub(titre_h);
    let titre_x0 = lx0 + (lx1.saturating_sub(lx0)) / 6;
    let titre_x1 = lx1.saturating_sub((lx1.saturating_sub(lx0)) / 6);

    for py in 0..side {
        let gy = by0 + py;
        if gy >= h {
            continue;
        }
        for px in 0..side {
            let gx = bx0 + px;
            if gx >= w {
                continue;
            }
            let idx = (gy * w + gx) as usize;
            if face_mask_dil[idx] {
                masque.put_pixel(px, py, Rgba([255, 255, 255, 255]));
            }
            let dans_lcd = gx >= lx0 && gx <= lx1 && gy >= ly0 && gy <= ly1;
            if dans_lcd {
                // Interieur de l'ecran laisse transparent avec un cadre guide net de 2 px.
                let bord_lcd = gx < lx0 + 2 || gx + 2 > lx1 || gy < ly0 + 2 || gy + 2 > ly1;
                if bord_lcd {
                    gabarit.put_pixel(px, py, Rgba([235, 72, 118, 235]));
                }
                continue;
            }
            if face_mask[idx] {
                // Verifie si on est sur le bord interieur de la coque (rayon 2 px).
                let mut sur_bord = false;
                for dy in -2i32..=2 {
                    for dx in -2i32..=2 {
                        if !dans_mask(gx as i32 + dx, gy as i32 + dy) {
                            sur_bord = true;
                            break;
                        }
                    }
                    if sur_bord {
                        break;
                    }
                }
                if sur_bord {
                    gabarit.put_pixel(px, py, Rgba([58, 92, 168, 240]));
                } else {
                    // Fond guide doux translucide + repere pointille pour le titre.
                    let sur_titre = (gx == titre_x0 || gx == titre_x1)
                        && gy >= titre_y0
                        && gy <= titre_y1
                        && ((gy / 4) % 2 == 0)
                        || (gy == titre_y0 || gy == titre_y1)
                            && gx >= titre_x0
                            && gx <= titre_x1
                            && ((gx / 4) % 2 == 0);
                    if sur_titre {
                        gabarit.put_pixel(px, py, Rgba([94, 126, 198, 200]));
                    } else {
                        gabarit.put_pixel(px, py, Rgba([220, 234, 255, 115]));
                    }
                }
            }
        }
    }
    (masque, gabarit)
}

/// Detecte et decoupe une illustration PNG Paradise a 6 composantes connexes
/// (coques integrees propres sans faceplate Bandai) ou 7 composantes connexes
/// (gabarit externe avec faceplate Bandai, automatiquement ecartee).
fn decouper_coque(rgba: &RgbaImage) -> Option<DecoupeBrute> {
    let w = rgba.width();
    let h = rgba.height();
    if w < 128 || h < 128 {
        return None;
    }
    let total = (w * h) as usize;
    let raw = rgba.as_raw();
    let mut labels = vec![0u16; total];
    let mut comps: Vec<Composante> = Vec::new();
    let mut file = VecDeque::new();
    let mut next_id: u16 = 1;

    for y in 0..h {
        for x in 0..w {
            let idx = (y * w + x) as usize;
            if labels[idx] == 0 && raw[idx * 4 + 3] > 20 {
                let id = next_id;
                next_id = next_id.saturating_add(1);
                labels[idx] = id;
                file.clear();
                file.push_back((x, y));
                let mut aire = 0usize;
                let (mut x0, mut x1, mut y0, mut y1) = (x, x, y, y);
                while let Some((cx, cy)) = file.pop_front() {
                    aire += 1;
                    x0 = x0.min(cx);
                    x1 = x1.max(cx);
                    y0 = y0.min(cy);
                    y1 = y1.max(cy);
                    if cx + 1 < w {
                        let ni = (cy * w + cx + 1) as usize;
                        if labels[ni] == 0 && raw[ni * 4 + 3] > 20 {
                            labels[ni] = id;
                            file.push_back((cx + 1, cy));
                        }
                    }
                    if cx > 0 {
                        let ni = (cy * w + cx - 1) as usize;
                        if labels[ni] == 0 && raw[ni * 4 + 3] > 20 {
                            labels[ni] = id;
                            file.push_back((cx - 1, cy));
                        }
                    }
                    if cy + 1 < h {
                        let ni = ((cy + 1) * w + cx) as usize;
                        if labels[ni] == 0 && raw[ni * 4 + 3] > 20 {
                            labels[ni] = id;
                            file.push_back((cx, cy + 1));
                        }
                    }
                    if cy > 0 {
                        let ni = ((cy - 1) * w + cx) as usize;
                        if labels[ni] == 0 && raw[ni * 4 + 3] > 20 {
                            labels[ni] = id;
                            file.push_back((cx, cy - 1));
                        }
                    }
                }
                if aire >= (total / 1000).max(20) {
                    comps.push(Composante {
                        id,
                        aire,
                        x0,
                        y0,
                        x1,
                        y1,
                    });
                }
            }
        }
    }

    // Il faut au moins les 6 pieces structurelles (corps, calotte, molette, 3 boutons),
    // avec ou sans une 7e composante centrale (faceplate externe).
    if comps.len() < 6 {
        return None;
    }
    comps.sort_by(|a, b| b.aire.cmp(&a.aire));
    let majeures = &comps[..comps.len().min(7)];

    let wf = w as f32;
    let hf = h as f32;
    let corps_c = &majeures[0];
    let face_id_opt = majeures[1..]
        .iter()
        .find(|c| {
            c.cx() > wf * 0.25
                && c.cx() < wf * 0.65
                && c.cy() > hf * 0.30
                && c.cy() < hf * 0.70
                && c.largeur() as f32 > wf * 0.40
        })
        .map(|c| c.id);
    let calotte_c = majeures[1..].iter().find(|c| {
        Some(c.id) != face_id_opt && c.cy() < hf * 0.25 && c.largeur() as f32 > wf * 0.35
    })?;
    let molette_c = majeures[1..].iter().find(|c| {
        Some(c.id) != face_id_opt
            && c.id != calotte_c.id
            && c.cx() > wf * 0.78
            && c.hauteur() > c.largeur()
    })?;
    let mut boutons_c: Vec<&Composante> = majeures[1..]
        .iter()
        .filter(|c| {
            Some(c.id) != face_id_opt
                && c.id != calotte_c.id
                && c.id != molette_c.id
                && c.cy() > hf * 0.72
        })
        .collect();
    if boutons_c.len() != 3 {
        return None;
    }
    boutons_c.sort_by(|a, b| a.cx().total_cmp(&b.cx()));

    let cap_col = echantillonner_composante(rgba, &labels, calotte_c.id);
    let body_col = echantillonner_composante(rgba, &labels, corps_c.id);
    let joint_col = teinter(body_col, 0.34);
    let joint_rgba = Rgba([joint_col[0], joint_col[1], joint_col[2], 255]);

    // Decoupe LCD dans le repere 1122x1072, ramenee aux dimensions courantes.
    let lx0 = ((279.0 / 1122.0) * wf).round() as u32;
    let ly0 = ((326.0 / 1072.0) * hf).round() as u32;
    let lx1 = ((694.0 / 1122.0) * wf).round() as u32;
    let ly1 = ((756.0 / 1072.0) * hf).round() as u32;

    let mut corps_img = RgbaImage::new(w, h);
    let mut paroi = vec![false; total];
    for (idx, &lab) in labels.iter().enumerate() {
        if lab == corps_c.id || lab == calotte_c.id {
            paroi[idx] = true;
        }
    }

    // 1. Bouche l'interstice entre la calotte et le corps (strictement entre les deux).
    let max_ecart = ((hf * 0.045).round() as u32).max(8);
    for x in calotte_c.x0..=calotte_c.x1 {
        let mut y_cap_bas = None;
        for y in calotte_c.y0..=calotte_c.y1 {
            if labels[(y * w + x) as usize] == calotte_c.id {
                y_cap_bas = Some(y);
            }
        }
        let Some(yc) = y_cap_bas else { continue };
        let mut y_corps_haut = None;
        let lim = (yc + max_ecart).min(h - 1);
        for y in (yc + 1)..=lim {
            if labels[(y * w + x) as usize] == corps_c.id {
                y_corps_haut = Some(y);
                break;
            }
        }
        if let Some(yb) = y_corps_haut {
            for y in yc..=yb {
                corps_img.put_pixel(x, y, joint_rgba);
                paroi[(y * w + x) as usize] = true;
            }
        }
    }

    // 2. Determine l'ouverture exacte de la faceplate par remplissage depuis le
    //    centre du LCD a l'interieur de `corps + calotte + joint`.
    let sx = ((lx0 + lx1) / 2).min(w - 1);
    let sy = ((ly0 + ly1) / 2).min(h - 1);
    if paroi[(sy * w + sx) as usize] {
        return None;
    }
    let mut face_mask = vec![false; total];
    file.clear();
    face_mask[(sy * w + sx) as usize] = true;
    file.push_back((sx, sy));
    let (mut fx0, mut fx1, mut fy0, mut fy1) = (sx, sx, sy, sy);
    while let Some((cx, cy)) = file.pop_front() {
        if cx == 0 || cy == 0 || cx + 1 >= w || cy + 1 >= h {
            return None;
        }
        fx0 = fx0.min(cx);
        fx1 = fx1.max(cx);
        fy0 = fy0.min(cy);
        fy1 = fy1.max(cy);
        for (nx, ny) in [(cx + 1, cy), (cx - 1, cy), (cx, cy + 1), (cx, cy - 1)] {
            let ni = (ny * w + nx) as usize;
            if !face_mask[ni] && !paroi[ni] {
                face_mask[ni] = true;
                file.push_back((nx, ny));
            }
        }
    }

    // Dilate legerement (5 px) sous le bord du corps pour supprimer tout liseré
    // transparent d'anti-aliasing entre la faceplate et le corps.
    let dil = ((wf * 0.005).round() as i32).clamp(3, 8);
    let mut face_mask_dil = vec![false; total];
    for y in fy0..=fy1 {
        for x in fx0..=fx1 {
            if face_mask[(y * w + x) as usize] {
                let y_min = (y as i32 - dil).max(0) as u32;
                let y_max = (y as i32 + dil).min(h as i32 - 1) as u32;
                let x_min = (x as i32 - dil).max(0) as u32;
                let x_max = (x as i32 + dil).min(w as i32 - 1) as u32;
                for yy in y_min..=y_max {
                    let row = (yy * w) as usize;
                    for xx in x_min..=x_max {
                        face_mask_dil[row + xx as usize] = true;
                    }
                }
            }
        }
    }

    let mut faceplate_img = RgbaImage::new(w, h);
    peindre_faceplate_originale(
        &mut faceplate_img,
        &face_mask_dil,
        (
            fx0.saturating_sub(dil as u32),
            fy0.saturating_sub(dil as u32),
            (fx1 + dil as u32).min(w - 1),
            (fy1 + dil as u32).min(h - 1),
        ),
        cap_col,
        body_col,
        (lx0, ly0, lx1, ly1),
    );

    // Cadre carre centre sur l'ouverture faceplate (alignement 1:1 avec `fond::composer`
    // et avec le gabarit PNG telechargeable).
    let fw_px = fx1.saturating_sub(fx0) + 1;
    let fh_px = fy1.saturating_sub(fy0) + 1;
    let side = (fw_px.max(fh_px) + (dil as u32) * 2 + 8).min(w.min(h));
    let fcx = (fx0 + fx1) / 2;
    let fcy = (fy0 + fy1) / 2;
    let bx0 = fcx.saturating_sub(side / 2).min(w.saturating_sub(side));
    let by0 = fcy.saturating_sub(side / 2).min(h.saturating_sub(side));
    let (faceplate_masque, faceplate_gabarit) = construire_masque_et_gabarit(
        w,
        h,
        &face_mask,
        &face_mask_dil,
        (bx0, by0, side),
        (lx0, ly0, lx1, ly1),
    );

    // 3. Logements sombres sous les 3 boutons : rayon suffisant (0.74x) pour
    //    recouvrir entierement le trou dans le corps et supprimer tout jour.
    for bc in &boutons_c {
        let cx = bc.cx();
        let cy = bc.cy();
        let r = bc.largeur().max(bc.hauteur()) as f32 * 0.74;
        let x0 = ((cx - r - 2.0).max(0.0)) as u32;
        let x1 = ((cx + r + 2.0).min(wf - 1.0)) as u32;
        let y0 = ((cy - r - 2.0).max(0.0)) as u32;
        let y1 = ((cy + r + 2.0).min(hf - 1.0)) as u32;
        for y in y0..=y1 {
            for x in x0..=x1 {
                let d = (x as f32 - cx).hypot(y as f32 - cy);
                if d <= r {
                    let a = ((r - d).clamp(0.0, 1.5) / 1.5 * 255.0) as u8;
                    let mut p = *corps_img.get_pixel(x, y);
                    melanger_sur(&mut p, Rgba([joint_col[0], joint_col[1], joint_col[2], a]));
                    corps_img.put_pixel(x, y, p);
                }
            }
        }
    }

    // 4. Pose 100 % des pixels d'origine du corps et de la calotte par dessus.
    for y in 0..h {
        for x in 0..w {
            let idx = (y * w + x) as usize;
            let lab = labels[idx];
            if lab == corps_c.id || lab == calotte_c.id {
                let src = *rgba.get_pixel(x, y);
                let mut dst = *corps_img.get_pixel(x, y);
                melanger_sur(&mut dst, src);
                corps_img.put_pixel(x, y, dst);
            } else {
                // Conserve aussi l'anti-aliasing d'origine autour du corps/calotte.
                let src = *rgba.get_pixel(x, y);
                if src[3] > 0 && src[3] <= 20 && lab == 0 {
                    let mut proche_corps = false;
                    for dy in -1i32..=1 {
                        for dx in -1i32..=1 {
                            let nx = x as i32 + dx;
                            let ny = y as i32 + dy;
                            if nx >= 0 && nx < w as i32 && ny >= 0 && ny < h as i32 {
                                let nl = labels[(ny as u32 * w + nx as u32) as usize];
                                if nl == corps_c.id || nl == calotte_c.id {
                                    proche_corps = true;
                                }
                            }
                        }
                    }
                    if proche_corps {
                        let mut dst = *corps_img.get_pixel(x, y);
                        melanger_sur(&mut dst, src);
                        corps_img.put_pixel(x, y, dst);
                    }
                }
            }
        }
    }

    // 6. Extrait les 3 boutons et anime la molette.
    let boutons: [(RgbaImage, Rect); 3] = [
        extraire_sprite(rgba, &labels, boutons_c[0], 2),
        extraire_sprite(rgba, &labels, boutons_c[1], 2),
        extraire_sprite(rgba, &labels, boutons_c[2], 2),
    ];
    let (molette_base, molette_rect) = extraire_sprite(rgba, &labels, molette_c, 2);
    let molette_frames = animer_molette(&molette_base);

    // 7. Compose un apercu statique propre (sans faceplate Bandai) pour les vignettes.
    let mut apercu = faceplate_img.clone();
    for y in 0..h {
        for x in 0..w {
            let mut dst = *apercu.get_pixel(x, y);
            melanger_sur(&mut dst, *corps_img.get_pixel(x, y));
            apercu.put_pixel(x, y, dst);
        }
    }
    for (sprite, rect) in boutons
        .iter()
        .map(|(im, r)| (im, *r))
        .chain(std::iter::once((&molette_base, molette_rect)))
    {
        let ox = (rect.min.x * wf).round() as u32;
        let oy = (rect.min.y * hf).round() as u32;
        for sy in 0..sprite.height() {
            for sx in 0..sprite.width() {
                let dx = ox + sx;
                let dy = oy + sy;
                if dx < w && dy < h {
                    let mut dst = *apercu.get_pixel(dx, dy);
                    melanger_sur(&mut dst, *sprite.get_pixel(sx, sy));
                    apercu.put_pixel(dx, dy, dst);
                }
            }
        }
    }

    let faceplate_rect = Rect::from_min_max(
        Pos2::new(bx0 as f32 / wf, by0 as f32 / hf),
        Pos2::new((bx0 + side) as f32 / wf, (by0 + side) as f32 / hf),
    );

    let lcd_rect = Rect::from_min_max(
        Pos2::new(279.0 / 1122.0, 326.0 / 1072.0),
        Pos2::new(694.0 / 1122.0, 756.0 / 1072.0),
    );

    let titre_rgb = mixer(cap_col, [255, 250, 210], 0.35);
    Some(DecoupeBrute {
        corps: corps_img,
        faceplate: Some((faceplate_img, faceplate_rect)),
        faceplate_masque: Some(faceplate_masque),
        faceplate_gabarit: Some(faceplate_gabarit),
        lcd_rect,
        apercu,
        boutons,
        molette: Some((molette_frames, molette_rect)),
        couleur_titre: Color32::from_rgb(titre_rgb[0], titre_rgb[1], titre_rgb[2]),
    })
}

/// Detecte et prepare une illustration My Lab (format portrait sans molette,
/// decoupe LCD centrale transparente et 3 boutons ronds en arc en bas).
fn decouper_coque_mylab(rgba: &RgbaImage) -> Option<DecoupeBrute> {
    let w = rgba.width();
    let h = rgba.height();
    if w < 128 || h <= w {
        return None;
    }
    // Verifie la presence d'une decoupe LCD transparente au centre de l'oeuf.
    let cx = w / 2;
    let cy = h / 2;
    if rgba.get_pixel(cx, cy)[3] >= 20 {
        return None;
    }
    let mut lx0 = cx;
    let mut lx1 = cx;
    let mut ly0 = cy;
    let mut ly1 = cy;
    while lx0 > 0 && rgba.get_pixel(lx0 - 1, cy)[3] < 20 {
        lx0 -= 1;
    }
    while lx1 + 1 < w && rgba.get_pixel(lx1 + 1, cy)[3] < 20 {
        lx1 += 1;
    }
    while ly0 > 0 && rgba.get_pixel(cx, ly0 - 1)[3] < 20 {
        ly0 -= 1;
    }
    while ly1 + 1 < h && rgba.get_pixel(cx, ly1 + 1)[3] < 20 {
        ly1 += 1;
    }
    let lw = lx1.saturating_sub(lx0) + 1;
    let lh = ly1.saturating_sub(ly0) + 1;
    if lw < w / 4 || lh < h / 5 || lw <= lh {
        return None;
    }

    let wf = w as f32;
    let hf = h as f32;
    let lcd_rect = Rect::from_min_max(
        Pos2::new(lx0 as f32 / wf, ly0 as f32 / hf),
        Pos2::new((lx1 + 1) as f32 / wf, (ly1 + 1) as f32 / hf),
    );

    // Extrait la faceplate en etoile de My Lab par remplissage depuis le centre
    // du LCD jusqu'au contour sombre de l'etoile (luma < 178 hors cadre LCD).
    let total = (w * h) as usize;
    let raw = rgba.as_raw();
    let bezel_x0 = lx0.saturating_sub(10);
    let bezel_y0 = ly0.saturating_sub(10);
    let bezel_x1 = (lx1 + 10).min(w - 1);
    let bezel_y1 = (ly1 + 10).min(h - 1);
    let mut dark = vec![false; total];
    for y in 0..h {
        for x in 0..w {
            if x >= bezel_x0 && x <= bezel_x1 && y >= bezel_y0 && y <= bezel_y1 {
                continue;
            }
            let idx = (y * w + x) as usize;
            let off = idx * 4;
            if raw[off + 3] < 20 {
                dark[idx] = true;
                continue;
            }
            let luma = (raw[off] as u32 * 299
                + raw[off + 1] as u32 * 587
                + raw[off + 2] as u32 * 114)
                / 1000;
            if luma < 178 {
                dark[idx] = true;
            }
        }
    }
    let mut paroi = dark.clone();
    for y in 1..(h - 1) {
        for x in 1..(w - 1) {
            if dark[(y * w + x) as usize] {
                paroi[(y * w + x + 1) as usize] = true;
                paroi[(y * w + x - 1) as usize] = true;
                paroi[((y + 1) * w + x) as usize] = true;
                paroi[((y - 1) * w + x) as usize] = true;
            }
        }
    }
    let mut face_mask = vec![false; total];
    let mut file = VecDeque::new();
    face_mask[(cy * w + cx) as usize] = true;
    file.push_back((cx, cy));
    let (mut fx0, mut fx1, mut fy0, mut fy1) = (cx, cx, cy, cy);
    let mut fuite = false;
    while let Some((px, py)) = file.pop_front() {
        if px == 0 || py == 0 || px + 1 >= w || py + 1 >= h {
            fuite = true;
            break;
        }
        fx0 = fx0.min(px);
        fx1 = fx1.max(px);
        fy0 = fy0.min(py);
        fy1 = fy1.max(py);
        for (nx, ny) in [(px + 1, py), (px - 1, py), (px, py + 1), (px, py - 1)] {
            let ni = (ny * w + nx) as usize;
            if !face_mask[ni] && !paroi[ni] {
                face_mask[ni] = true;
                file.push_back((nx, ny));
            }
        }
    }

    // Extrait les 3 boutons ronds turquoise en arc (A, B, C) et peint un
    // logement sombre dessous pour qu'ils s'enfoncent proprement a l'appui.
    let mut corps_img = rgba.clone();
    let (faceplate, faceplate_masque, faceplate_gabarit) = if !fuite && fx1 > fx0 + lw {
        let dil: i32 = 3;
        let mut face_mask_dil = vec![false; total];
        for y in fy0..=fy1 {
            for x in fx0..=fx1 {
                if face_mask[(y * w + x) as usize] {
                    let y_min = (y as i32 - dil).max(0) as u32;
                    let y_max = (y as i32 + dil).min(h as i32 - 1) as u32;
                    let x_min = (x as i32 - dil).max(0) as u32;
                    let x_max = (x as i32 + dil).min(w as i32 - 1) as u32;
                    for yy in y_min..=y_max {
                        let row = (yy * w) as usize;
                        for xx in x_min..=x_max {
                            face_mask_dil[row + xx as usize] = true;
                        }
                    }
                }
            }
        }
        // Decoupe l'interieur de l'etoile dans `corps_img` (en gardant le contour
        // sombre de l'etoile sur le corps) et deplace le decor d'origine dans
        // le calque `faceplate_img` derriere le corps.
        let mut faceplate_img = RgbaImage::new(w, h);
        for y in fy0.saturating_sub(dil as u32)..=(fy1 + dil as u32).min(h - 1) {
            for x in fx0.saturating_sub(dil as u32)..=(fx1 + dil as u32).min(w - 1) {
                let idx = (y * w + x) as usize;
                if face_mask_dil[idx] {
                    faceplate_img.put_pixel(x, y, *rgba.get_pixel(x, y));
                }
                if face_mask[idx] {
                    corps_img.put_pixel(x, y, Rgba([0, 0, 0, 0]));
                }
            }
        }
        let fw_px = fx1.saturating_sub(fx0) + 1;
        let fh_px = fy1.saturating_sub(fy0) + 1;
        let side = (fw_px.max(fh_px) + (dil as u32) * 2 + 8).min(w.min(h));
        let fcx = (fx0 + fx1) / 2;
        let fcy = (fy0 + fy1) / 2;
        let bx0 = fcx.saturating_sub(side / 2).min(w.saturating_sub(side));
        let by0 = fcy.saturating_sub(side / 2).min(h.saturating_sub(side));
        let (masque, gabarit) = construire_masque_et_gabarit(
            w,
            h,
            &face_mask,
            &face_mask_dil,
            (bx0, by0, side),
            (lx0, ly0, lx1, ly1),
        );
        let face_rect = Rect::from_min_max(
            Pos2::new(bx0 as f32 / wf, by0 as f32 / hf),
            Pos2::new((bx0 + side) as f32 / wf, (by0 + side) as f32 / hf),
        );
        (
            Some((faceplate_img, face_rect)),
            Some(masque),
            Some(gabarit),
        )
    } else {
        (None, None, None)
    };

    let centres_norm = [(0.3113_f32, 0.8247_f32), (0.4990, 0.8720), (0.6880, 0.8260)];
    let rayon = wf * 0.044;
    let boutons: [(RgbaImage, Rect); 3] = std::array::from_fn(|idx| {
        let (nx, ny) = centres_norm[idx];
        let bcx = nx * wf;
        let bcy = ny * hf;
        let x0 = ((bcx - rayon - 2.0).max(0.0)) as u32;
        let y0 = ((bcy - rayon - 2.0).max(0.0)) as u32;
        let x1 = ((bcx + rayon + 2.0).min(wf - 1.0)) as u32;
        let y1 = ((bcy + rayon + 2.0).min(hf - 1.0)) as u32;
        let mut sprite = RgbaImage::new(x1 - x0 + 1, y1 - y0 + 1);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let d = (x as f32 - bcx).hypot(y as f32 - bcy);
                if d <= rayon + 1.0 {
                    let a = ((rayon + 1.0 - d).clamp(0.0, 1.5) / 1.5 * 255.0) as u8;
                    let mut px = *rgba.get_pixel(x, y);
                    px[3] = ((px[3] as u32 * a as u32) / 255) as u8;
                    sprite.put_pixel(x - x0, y - y0, px);
                    if d <= rayon * 0.92 {
                        corps_img.put_pixel(x, y, Rgba([42, 128, 146, 255]));
                    }
                }
            }
        }
        let rect = Rect::from_min_max(
            Pos2::new(x0 as f32 / wf, y0 as f32 / hf),
            Pos2::new((x1 + 1) as f32 / wf, (y1 + 1) as f32 / hf),
        );
        (sprite, rect)
    });

    Some(DecoupeBrute {
        corps: corps_img,
        faceplate,
        faceplate_masque,
        faceplate_gabarit,
        lcd_rect,
        apercu: rgba.clone(),
        boutons,
        molette: None,
        couleur_titre: Color32::from_rgb(252, 222, 92),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toutes_les_coques_integrees_se_decoupent_proprement() {
        for coque in COQUES_INTEGREES {
            let rgba = charger_rgba_memoire(coque.bytes, 1536)
                .unwrap_or_else(|| panic!("echec decodage {}", coque.id));
            let d = decouper_coque(&rgba)
                .or_else(|| decouper_coque_mylab(&rgba))
                .unwrap_or_else(|| panic!("echec decoupe {}", coque.id));
            if coque.my_lab {
                assert!(d.molette.is_none(), "My Lab ne doit pas avoir de molette");
            } else {
                let (ref frames, _) = d.molette.expect("Paradise doit avoir une molette");
                assert_eq!(frames.len(), FRAMES_MOLETTE);
            }
            assert!(d.faceplate.is_some(), "{} doit avoir une faceplate separee", coque.id);
            let masque = d.faceplate_masque.expect("masque faceplate manquant");
            let gabarit = d.faceplate_gabarit.expect("gabarit faceplate manquant");
            assert_eq!(masque.width(), masque.height());
            assert_eq!(gabarit.width(), gabarit.height());
            assert_eq!(masque.dimensions(), gabarit.dimensions());
        }
    }

    #[test]
    fn decoupe_un_gabarit_synthetique_a_7_ilots() {
        let mut img = RgbaImage::new(224, 214);
        let fill = |im: &mut RgbaImage, x0: u32, y0: u32, x1: u32, y1: u32, c: Rgba<u8>| {
            for y in y0..=y1 {
                for x in x0..=x1 {
                    im.put_pixel(x, y, c);
                }
            }
        };
        // Corps (grand anneau creux)
        fill(&mut img, 6, 30, 188, 208, Rgba([40, 50, 120, 255]));
        fill(&mut img, 26, 40, 168, 170, Rgba([0, 0, 0, 0]));
        // Trous pour 3 boutons
        for (bx, by) in [(60u32, 176u32), (96, 186), (132, 176)] {
            fill(&mut img, bx - 10, by - 10, bx + 10, by + 10, Rgba([0, 0, 0, 0]));
            fill(&mut img, bx - 7, by - 7, bx + 7, by + 7, Rgba([180, 230, 90, 255]));
        }
        // Faceplate centrale detachee
        fill(&mut img, 30, 44, 164, 166, Rgba([240, 100, 180, 255]));
        fill(&mut img, 56, 65, 138, 150, Rgba([0, 0, 0, 0]));
        // Calotte en haut
        fill(&mut img, 36, 4, 158, 26, Rgba([190, 230, 95, 255]));
        // Molette a droite avec stries
        for y in 80..=128 {
            let v = if y % 8 < 4 { 210 } else { 150 };
            fill(&mut img, 192, y, 212, y, Rgba([v, 220, 95, 255]));
        }
        let d = decouper_coque(&img).expect("les 7 composantes doivent etre reconnues");
        assert_eq!(d.molette.as_ref().unwrap().0.len(), FRAMES_MOLETTE);
        // La couleur rose Bandai de la faceplate a ete remplacee sur le calque faceplate.
        let face = &d.faceplate.as_ref().unwrap().0;
        let p = face.get_pixel(36, 52);
        assert_eq!(p[3], 255);
        assert_ne!(p.0, [240, 100, 180, 255]);
    }
}
