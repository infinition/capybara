//! Lecture a la volee des noms, portraits de personnages, catalogue d'objets et
//! fichiers ARC2 depuis le dump firmware charge par l'utilisateur.
//!
//! Aucune ressource graphique ou textuelle tierce n'est embarquee dans Capybara :
//! tout est lu directement dans le dump local en memoire.

use std::collections::HashMap;

use image::{Rgba, RgbaImage};

use super::Edition;

pub const ASSET_BASE_PARADISE: usize = 0x111000;
pub const ASSET_BASE_MYLAB: usize = 0x211000;
pub const ARC_MAGIC: u32 = 0x3243_5241; // "ARC2"

const F_TRANSP: u8 = 0x04;
const F_LZ4: u8 = 0x08;
const F_RLE_BYTE: u8 = 0x20;
const F_RLE_WORD: u8 = 0x40;
const F_XOR: u8 = 0x80;
const F_COMPRESSED: u8 = F_LZ4 | F_RLE_BYTE | F_RLE_WORD;
const LEGACY_LZ4_TAG: [u8; 8] = [0x80, 0x80, 0x80, 0x80, 0x50, 0x4C, 0x5A, 0x34];

const GROUP_PARTS: [(u8, u8, u16); 6] = [
    (64, 64, 20),
    (64, 32, 20),
    (64, 32, 18),
    (32, 32, 24),
    (32, 16, 14),
    (32, 16, 14),
];

fn u16_le(b: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(o..o + 2)?.try_into().ok()?))
}

fn u32_le(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
}

fn rgb565_to_rgb(v: u16) -> [u8; 3] {
    [
        (((v >> 11) & 31) as u32 * 255 / 31) as u8,
        (((v >> 5) & 63) as u32 * 255 / 63) as u8,
        ((v & 31) as u32 * 255 / 31) as u8,
    ]
}

#[derive(Debug, Clone, Copy)]
pub struct ArcEntry {
    pub flags: u32,
    pub offset: usize,
    pub clen: usize,
    pub ulen: usize,
}

pub fn arc_checksum(buf: &[u8], off: usize, length: usize) -> u32 {
    let end = (off + 16 + length).min(buf.len());
    let mut s: u32 = 0;
    for &b in &buf[off + 8..end] {
        s = s.wrapping_add(b as u32);
    }
    s
}

pub fn arc_parse(buf: &[u8], off: usize) -> Option<(u32, usize, Vec<ArcEntry>)> {
    if off + 16 > buf.len() || u32_le(buf, off)? != ARC_MAGIC {
        return None;
    }
    let chk = u32_le(buf, off + 4)?;
    let length = u32_le(buf, off + 8)? as usize;
    let n = u32_le(buf, off + 12)? as usize;
    if length > buf.len().saturating_sub(off + 16) || n > 4096 || n > length / 16 {
        return None;
    }
    let mut ents = Vec::with_capacity(n);
    for i in 0..n {
        let e = off + 16 + 16 * i;
        let entry = ArcEntry {
            flags: u32_le(buf, e)?,
            offset: u32_le(buf, e + 4)? as usize,
            clen: u32_le(buf, e + 8)? as usize,
            ulen: u32_le(buf, e + 12)? as usize,
        };
        if entry.offset < 16 + 16 * n
            || entry.offset + entry.clen.max(entry.ulen) > 16 + length
        {
            return None;
        }
        ents.push(entry);
    }
    Some((chk, length, ents))
}

fn pack_ranges(pack: &[u8]) -> Option<Vec<(usize, usize)>> {
    let first = u32_le(pack, 0)? as usize;
    if first == 0 || first % 4 != 0 || first > pack.len() {
        return None;
    }
    let n = first / 4;
    if n > 65536 {
        return None;
    }
    let mut out = Vec::with_capacity(n);
    let mut offset = first;
    for i in 0..n {
        let end = if i + 1 < n {
            u32_le(pack, 4 * (i + 1))? as usize
        } else {
            pack.len()
        };
        if end < offset || end > pack.len() {
            return None;
        }
        out.push((offset, end));
        offset = end;
    }
    Some(out)
}

#[derive(Debug, Clone, Copy)]
struct SpriteHeader {
    flags: u8,
    bpp: u8,
    num_sprites: u16,
    sw: u8,
    sh: u8,
    ox: i8,
    oy: i8,
    iw: u8,
    ih: u8,
    num_pal: u8,
    transp: u16,
    pal_offset: u16,
    pix_offset: u16,
}

fn sprite_header(e: &[u8]) -> Option<SpriteHeader> {
    if e.len() < 24 {
        return None;
    }
    Some(SpriteHeader {
        flags: e[4],
        bpp: e[5],
        num_sprites: u16_le(e, 6)?,
        sw: e[8],
        sh: e[9],
        ox: e[10] as i8,
        oy: e[11] as i8,
        iw: e[12],
        ih: e[13],
        num_pal: e[15],
        transp: u16_le(e, 16)?,
        pal_offset: u16_le(e, 18)?,
        pix_offset: u16_le(e, 20)?,
    })
}

fn rle_decode(d: &[u8], word: bool, max_len: usize) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(max_len.min(4096));
    let mut i = 0usize;
    if !word {
        while i < d.len() {
            let c = d[i];
            i += 1;
            if c == 0 {
                break;
            }
            let cnt = (c & 0x7F) as usize;
            if out.len() + cnt > max_len {
                return None;
            }
            if c & 0x80 != 0 {
                if i + cnt > d.len() {
                    return None;
                }
                out.extend_from_slice(&d[i..i + cnt]);
                i += cnt;
            } else {
                if i >= d.len() {
                    return None;
                }
                let v = d[i];
                i += 1;
                out.resize(out.len() + cnt, v);
            }
        }
    } else {
        while i + 4 <= d.len() {
            let c = u32_le(d, i)?;
            i += 4;
            if c == 0 {
                break;
            }
            let lit = c & 0x8000_0000 != 0;
            let count = (c & 0x0FFF_FFFF) as usize;
            let bytes = count.checked_mul(4)?;
            if out.len() + bytes > max_len {
                return None;
            }
            if lit {
                if i + bytes > d.len() {
                    return None;
                }
                out.extend_from_slice(&d[i..i + bytes]);
                i += bytes;
            } else {
                if i + 4 > d.len() {
                    return None;
                }
                let pat = &d[i..i + 4];
                i += 4;
                for _ in 0..count {
                    out.extend_from_slice(pat);
                }
            }
        }
    }
    Some(out)
}

fn lz4_decode_sprite(data: &[u8], size: usize) -> Option<Vec<u8>> {
    let mut out = vec![0u8; size];
    let mut ip = 0usize;
    let mut op = 0usize;
    let read = |ip: &mut usize| -> Option<u8> {
        let b = *data.get(*ip)?;
        *ip += 1;
        Some(b)
    };
    let read_len = |ip: &mut usize, mut n: usize| -> Option<usize> {
        if n == 15 {
            loop {
                let next = read(ip)? as usize;
                n += next;
                if next != 255 {
                    break;
                }
            }
        }
        Some(n)
    };
    while ip < data.len() {
        let token = read(&mut ip)?;
        let literals = read_len(&mut ip, (token >> 4) as usize)?;
        if literals > data.len() - ip || literals > size - op {
            return None;
        }
        out[op..op + literals].copy_from_slice(&data[ip..ip + literals]);
        ip += literals;
        op += literals;
        if ip == data.len() {
            break;
        }
        let lo = read(&mut ip)? as usize;
        let hi = read(&mut ip)? as usize;
        let offset = lo | (hi << 8);
        let mlen = read_len(&mut ip, (token & 15) as usize)? + 4;
        if offset == 0 || offset > op || mlen > size - op {
            return None;
        }
        for _ in 0..mlen {
            out[op] = out[op - offset];
            op += 1;
        }
    }
    (op == size).then_some(out)
}

/// Decode la premiere frame d'une entree sprite en image RGBA transparente.
pub fn decoder_sprite_frame0(e: &[u8], pal_set: usize) -> Option<(RgbaImage, i8, i8)> {
    let h = sprite_header(e)?;
    let w = h.sw as usize;
    let hh = h.sh as usize;
    let npx = w * hh;
    let iw = (h.iw as usize).max(1);
    let ih = (h.ih as usize).max(1);
    let cells_per_frame = iw * ih;
    if npx == 0 || (h.num_sprites as usize) < cells_per_frame || w > 256 || hh > 256 {
        return None;
    }
    let out_w = w * iw;
    let out_h = hh * ih;
    let mut img = RgbaImage::new(out_w as u32, out_h as u32);
    let transp = h.flags & F_TRANSP != 0;

    if h.bpp >= 0x10 {
        let base = h.pix_offset as usize;
        for gy in 0..ih {
            for gx in 0..iw {
                let s = gy * iw + gx;
                for k in 0..npx {
                    let v = u16_le(e, base + 2 * (s * npx + k))?;
                    let x = (gx * w + (k % w)) as u32;
                    let y = (gy * hh + (k / w)) as u32;
                    if transp && v == h.transp {
                        continue;
                    }
                    let rgb = rgb565_to_rgb(v);
                    img.put_pixel(x, y, Rgba([rgb[0], rgb[1], rgb[2], 255]));
                }
            }
        }
        return Some((img, h.ox, h.oy));
    }

    let bits = match h.bpp {
        0 => 1usize,
        1 => 2,
        2 => 4,
        3 => 8,
        _ => return None,
    };
    let ncol = 1usize << bits;
    let pal_count = (h.num_pal as usize).max(1);
    let p_idx = pal_set.min(pal_count - 1);
    let pal_base = h.pal_offset as usize + 2 * p_idx * ncol;
    let mut pal = Vec::with_capacity(ncol);
    for k in 0..ncol {
        pal.push(rgb565_to_rgb(u16_le(e, pal_base + 2 * k)?));
    }

    let comp = h.flags & F_COMPRESSED;
    let enc = h.flags & F_XOR != 0;
    let lz4 = h.flags & F_LZ4 != 0;
    let bp = h.pix_offset as usize;
    let padded_size = (npx * bits).div_ceil(32) * 4;
    let raw_size = (npx * bits).div_ceil(8);
    let mask = (ncol - 1) as u8;

    for gy in 0..ih {
        for gx in 0..iw {
            let s = gy * iw + gx;
            let decoded: Vec<u8> = if comp != 0 {
                let raw_off = u32_le(e, bp + 8 * s)?;
                let ln = u32_le(e, bp + 8 * s + 4)? as usize;
                let unc = raw_off & 0x8000_0000 != 0;
                let off = (raw_off & 0x7FFF_FFFF) as usize;
                let slice = e.get(bp + off..bp + off + ln)?;
                let mut buf = slice.to_vec();
                if enc {
                    for b in &mut buf {
                        *b ^= 0x53;
                    }
                }
                if unc {
                    buf
                } else if enc && comp == F_RLE_BYTE && buf.len() >= 11 && buf[..8] == LEGACY_LZ4_TAG
                {
                    lz4_decode_sprite(&buf[10..], padded_size)?
                } else if lz4 {
                    lz4_decode_sprite(&buf, padded_size)?
                } else {
                    rle_decode(&buf, h.flags & F_RLE_WORD != 0, padded_size.max(raw_size))?
                }
            } else {
                let slice = e.get(bp + s * raw_size..bp + (s + 1) * raw_size)?;
                let mut buf = slice.to_vec();
                if enc {
                    for b in &mut buf {
                        *b ^= 0x53;
                    }
                }
                buf
            };

            for k in 0..npx {
                let bit = k * bits;
                let byte = decoded.get(bit >> 3).copied().unwrap_or(0);
                let v = (byte >> (bit & 7)) & mask;
                if transp && (v as u16) == h.transp {
                    continue;
                }
                let rgb = pal[v as usize];
                let x = (gx * w + (k % w)) as u32;
                let y = (gy * hh + (k / w)) as u32;
                img.put_pixel(x, y, Rgba([rgb[0], rgb[1], rgb[2], 255]));
            }
        }
    }
    Some((img, h.ox, h.oy))
}

fn blitter(dst: &mut RgbaImage, src: &RgbaImage, ox: i32, oy: i32) {
    let dw = dst.width() as i32;
    let dh = dst.height() as i32;
    for y in 0..src.height() as i32 {
        let dy = oy + y;
        if dy < 0 || dy >= dh {
            continue;
        }
        for x in 0..src.width() as i32 {
            let dx = ox + x;
            if dx < 0 || dx >= dw {
                continue;
            }
            let p = *src.get_pixel(x as u32, y as u32);
            if p[3] > 0 {
                dst.put_pixel(dx as u32, dy as u32, p);
            }
        }
    }
}

const GLYPHS_LATIN: &str = " 0123456789+-ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz!\"#$%&'()*,./:;<=>?@[¥]^_`{|}~ÀÁÂÃÄÆÇÉÈÊËÎÏÓÒÔÕÖŒÙÚÛÜŸÍÌÑ¿¡°";

fn decode_glyph_latin(code: u16) -> Option<char> {
    if (305..305 + 127).contains(&code) {
        let idx = (code - 305) as usize;
        if let Some(ch) = GLYPHS_LATIN.chars().nth(idx) {
            return Some(ch);
        }
    }
    match code {
        2..=13 => "0123456789+-".chars().nth((code - 2) as usize),
        317 => Some(' '),
        375 => Some('&'),
        376 => Some('\''),
        381 => Some('.'),
        382 => Some('/'),
        _ => None,
    }
}

fn encode_glyph_latin(ch: char) -> Option<u16> {
    let norm = match ch {
        '’' | '‘' => '\'',
        '\u{2013}' | '\u{2014}' => '-',
        'à' => 'À',
        'â' => 'Â',
        'é' => 'É',
        'è' => 'È',
        'ê' => 'Ê',
        'ë' => 'Ë',
        'î' => 'Î',
        'ï' => 'Ï',
        'ô' => 'Ô',
        'ù' => 'Ù',
        'û' => 'Û',
        'ü' => 'Ü',
        'ç' => 'Ç',
        'œ' => 'Œ',
        'æ' => 'Æ',
        other => other,
    };
    GLYPHS_LATIN
        .chars()
        .position(|c| c == norm)
        .map(|i| 305 + i as u16)
}

fn rgb_to_rgb565(r: u8, g: u8, b: u8) -> u16 {
    (((r as u16 >> 3) & 31) << 11) | (((g as u16 >> 2) & 63) << 5) | ((b as u16 >> 3) & 31)
}

fn lire_chaine_table(tab: &[u8], idx: usize) -> Option<String> {
    let n = u16_le(tab, 0)? as usize;
    let native = u16_le(tab, 2)? as usize == n + 2
        && u16_le(tab, 2 * (n + 1))? as usize * 2 == tab.len();
    let max_idx = if native { n } else { n.saturating_sub(1) };
    if idx > max_idx {
        return None;
    }
    let start = u16_le(tab, 2 * idx)? as usize * 2;
    if start >= tab.len() {
        return None;
    }
    let mut s = String::new();
    let mut o = start;
    while o + 1 < tab.len() {
        let code = u16_le(tab, o)?;
        if code == 0 {
            break;
        }
        if let Some(ch) = decode_glyph_latin(code) {
            s.push(ch);
        }
        o += 2;
    }
    let trimmed = s.trim().to_string();
    (!trimmed.is_empty()).then_some(trimmed)
}

fn table_texte_langue<'a>(rom: &'a [u8], base: usize, fr: bool) -> Option<&'a [u8]> {
    let (_, _, root) = arc_parse(rom, base)?;
    let text_off = base + root.get(2)?.offset;
    let (_, _, tabs) = arc_parse(rom, text_off)?;
    // 0=JP, 1=EN, 2=FR, ...
    let prefer = if fr { 2 } else { 1 };
    let e = tabs.get(prefer).or_else(|| tabs.get(1))?;
    rom.get(text_off + e.offset..text_off + e.offset + e.ulen)
}

#[derive(Debug, Clone)]
pub struct EntreePersonnage {
    pub id: u16,
    pub nom: String,
    pub stage: u16,
    pub champ: u16,
    pub minutes_evolution: u16,
    pub groupe_sprite: Option<usize>,
    pub decalage_yeux: (i32, i32),
    pub decalage_bouche: (i32, i32),
}

#[derive(Debug, Clone)]
pub struct EntreeObjet {
    pub id: u16,
    pub nom: String,
    pub categorie: u8,
    pub prix: Option<u16>,
    pub sprite_idx: Option<usize>,
    pub decoration: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct EntreeCarnet {
    pub id: u16,
    pub champ: usize,
    pub bit: usize,
    pub viewed: usize,
}

/// Catalogue complet (personnages, portraits, objets, carnet labo) extrait a la volee du dump.
#[derive(Default)]
pub struct CatalogueRom {
    pub personnages: HashMap<u16, EntreePersonnage>,
    pub carnet: Vec<EntreeCarnet>,
    pub objets: Vec<EntreeObjet>,
    pub objets_par_id: HashMap<u16, usize>,
    pub noms_objets: HashMap<u16, String>,
    pub est_mylab: bool,
    pub edition: Edition,
}

impl CatalogueRom {
    pub fn charger(rom: &[u8], edition: Edition, est_mylab: bool, fr: bool) -> Self {
        let mut cat = Self {
            est_mylab,
            edition,
            ..Default::default()
        };
        if rom.len() < 0x300000 {
            return cat;
        }
        if est_mylab {
            cat.charger_mylab(rom, fr);
        } else {
            cat.charger_paradise(rom, edition, fr);
        }
        cat
    }

    fn charger_paradise(&mut self, rom: &[u8], edition: Edition, fr: bool) {
        let Some((_, _, root)) = arc_parse(rom, ASSET_BASE_PARADISE) else {
            return;
        };
        if root.len() < 3 {
            return;
        }
        let dp = &rom[ASSET_BASE_PARADISE + root[0].offset
            ..ASSET_BASE_PARADISE + root[0].offset + root[0].ulen];
        let spr_pack = &rom[ASSET_BASE_PARADISE + root[1].offset
            ..ASSET_BASE_PARADISE + root[1].offset + root[1].ulen];
        let tab_lang = table_texte_langue(rom, ASSET_BASE_PARADISE, fr);
        let tab_en = table_texte_langue(rom, ASSET_BASE_PARADISE, false);

        let lire_nom = |idx: usize| -> String {
            tab_lang
                .and_then(|t| lire_chaine_table(t, idx))
                .or_else(|| tab_en.and_then(|t| lire_chaine_table(t, idx)))
                .unwrap_or_default()
        };

        // 1. Repere les groupes de 6 sprites (body/eyes/mouth grand + petit).
        let mut groupes = Vec::new();
        let nspr = if let Some(ranges) = pack_ranges(spr_pack) {
            let mut i = 0;
            while i + 5 < ranges.len() {
                let mut ok = true;
                for (k, &(w, h, n)) in GROUP_PARTS.iter().enumerate() {
                    let (a, b) = ranges[i + k];
                    let Some(hdr) = sprite_header(&spr_pack[a..b]) else {
                        ok = false;
                        break;
                    };
                    if hdr.sw != w || hdr.sh != h || hdr.num_sprites != n || hdr.bpp > 3 {
                        ok = false;
                        break;
                    }
                }
                if ok {
                    groupes.push(i);
                }
                i += 1;
            }
            ranges.len()
        } else {
            0
        };

        let Some(ntab) = u32_le(dp, 0) else {
            return;
        };
        let ntab = (ntab as usize).min(40);

        // 2. Table des personnages (lignes de 30 octets : 0xFFFF puis 1000).
        let mut chars_bruts: Vec<(u16, u16, usize, u16, u16, u16)> = Vec::new();
        for t in 0..ntab {
            let (Some(a), Some(b)) = (u32_le(dp, 4 + 4 * t), u32_le(dp, 8 + 4 * t)) else {
                continue;
            };
            let a = a as usize * 2;
            let b = b as usize * 2;
            if b > a
                && b <= dp.len()
                && (b - a) % 30 == 0
                && b - a >= 60
                && u16_le(dp, a) == Some(0xFFFF)
                && u16_le(dp, a + 30) == Some(1000)
            {
                let mut o = a;
                while o + 30 <= b {
                    let id = u16_le(dp, o).unwrap_or(0);
                    let anim = u16_le(dp, o + 2).unwrap_or(0);
                    let name_idx = u16_le(dp, o + 4).unwrap_or(0) as usize + 1;
                    let stage = u16_le(dp, o + 6).unwrap_or(0);
                    let field = u16_le(dp, o + 14).unwrap_or(0);
                    let evo_min = u16_le(dp, o + 22).unwrap_or(0);
                    if id > 1000 && id < 9000 {
                        chars_bruts.push((id, anim, name_idx, stage, field, evo_min));
                    }
                    o += 30;
                }
                break;
            }
        }

        // 2b. Repere les coordonnees exactes (corps, yeux, bouche) dans la table d'animation (table 14).
        let mut ancrages: HashMap<usize, ((i32, i32), (i32, i32))> = HashMap::new();
        if ntab > 14 {
            if let (Some(a14), Some(b14)) = (u32_le(dp, 4 + 4 * 14), u32_le(dp, 8 + 4 * 14)) {
                let a14 = a14 as usize * 2;
                let b14 = b14 as usize * 2;
                if b14 > a14 && b14 <= dp.len() {
                    let t14 = &dp[a14..b14];
                    let mut p = 0usize;
                    while p + 28 <= t14.len() {
                        if t14[p] == 0x03
                            && t14[p + 1] == 0x04
                            && t14[p + 8] == 0x03
                            && t14[p + 9] == 0x06
                            && t14[p + 18] == 0x03
                            && t14[p + 19] == 0x06
                        {
                            let g = u16_le(t14, p + 6).unwrap_or(0) as usize;
                            let eg = u16_le(t14, p + 16).unwrap_or(0) as usize;
                            let mg = u16_le(t14, p + 26).unwrap_or(0) as usize;
                            if eg == g + 1 && mg == g + 2 && !ancrages.contains_key(&g) {
                                let bx = u16_le(t14, p + 2).unwrap_or(0) as i16 as i32;
                                let by = u16_le(t14, p + 4).unwrap_or(0) as i16 as i32;
                                let ex = u16_le(t14, p + 10).unwrap_or(0) as i16 as i32;
                                let ey = u16_le(t14, p + 12).unwrap_or(0) as i16 as i32;
                                let mx = u16_le(t14, p + 20).unwrap_or(0) as i16 as i32;
                                let my = u16_le(t14, p + 22).unwrap_or(0) as i16 as i32;
                                ancrages.insert(g, ((ex - bx, 16 + ey - by), (mx - bx, 16 + my - by)));
                                p += 28;
                                continue;
                            }
                        }
                        p += 2;
                    }
                }
            }
        }

        let est_neon = edition == Edition::Neon;
        for (idx, (id, anim, name_idx, stage, field, evo_min)) in chars_bruts.iter().enumerate() {
            let groupe = if est_neon {
                anim.checked_sub(26).and_then(|g| groupes.get(g as usize).copied())
            } else {
                groupes.get(idx + 1).copied()
            };
            let (decalage_yeux, decalage_bouche) = groupe
                .and_then(|g| ancrages.get(&g).copied())
                .unwrap_or(((0, 24), (0, 28)));
            let nom = lire_nom(*name_idx);
            self.personnages.insert(
                *id,
                EntreePersonnage {
                    id: *id,
                    nom,
                    stage: *stage,
                    champ: *field,
                    minutes_evolution: *evo_min,
                    groupe_sprite: groupe,
                    decalage_yeux,
                    decalage_bouche,
                },
            );
        }

        // 2c. Carnet Labo / Microscope (Lab Stickers : 66 entrees Gen1/Jade/Gen3, 64 sur Neon).
        if est_neon {
            for field in 0..3usize {
                let Some(ptr) = u32_le(rom, 0xB0A28 + 8 * field) else {
                    continue;
                };
                let Some(cnt) = u32_le(rom, 0xB0A2C + 8 * field).map(|v| v as usize) else {
                    continue;
                };
                let attendu = if field == 0 { 22 } else { 21 };
                if cnt != attendu {
                    continue;
                }
                let Some(off) = ptr.checked_sub(0x1000_0000).map(|d| d as usize + 0x11000) else {
                    continue;
                };
                if off + cnt * 2 > rom.len() {
                    continue;
                }
                let from = 0x94 + 4 * field;
                for index in 0..cnt {
                    if let Some(cid) = u16_le(rom, off + index * 2) {
                        let bit = from * 8 + index;
                        self.carnet.push(EntreeCarnet {
                            id: cid,
                            champ: field,
                            bit,
                            viewed: bit + 128,
                        });
                    }
                }
            }
        } else {
            let gen1 = matches!(
                edition,
                Edition::Land | Edition::Water | Edition::Sky | Edition::Earth
            );
            let gen3 = matches!(edition, Edition::Tropics | Edition::Glacier);
            // Dans la table ROM (offset +14), les champs sont indexes a partir de 1 :
            // 1=Land, 2=Water, 3=Sky, 4=Forest, 5=Tropical, 6=Glacier.
            let champs_rom: [u16; 3] = if gen1 {
                [1, 2, 3]
            } else if gen3 {
                [5, 6, 4]
            } else {
                [1, 2, 4]
            };
            for (field, &rom_fld) in champs_rom.iter().enumerate() {
                let groupe: Vec<u16> = chars_bruts
                    .iter()
                    .filter(|(_, _, _, st, fld, _)| *st >= 3 && *fld == rom_fld)
                    .map(|(id, _, _, _, _, _)| *id)
                    .collect();
                if groupe.len() != 22 {
                    continue;
                }
                let from = if gen1 {
                    0x88
                } else if gen3 {
                    0x94 + 4 * field
                } else {
                    0x88 + 4 * field
                };
                for (index, &cid) in groupe.iter().enumerate() {
                    let bit = if gen1 {
                        from * 8 + (cid as usize % 1000)
                    } else {
                        from * 8 + index
                    };
                    self.carnet.push(EntreeCarnet {
                        id: cid,
                        champ: field,
                        bit,
                        viewed: bit + 128,
                    });
                }
            }
        }

        // 3. Table des objets (table 9, lignes de 46 octets, id 5000..=8999).
        if ntab > 9 {
            if let (Some(a), Some(b)) = (u32_le(dp, 4 + 4 * 9), u32_le(dp, 8 + 4 * 9)) {
                let a = a as usize * 2;
                let b = b as usize * 2;
                if b > a && b <= dp.len() && (b - a) % 46 == 0 {
                    let mut o = a;
                    while o + 46 <= b {
                        let id = u16_le(dp, o).unwrap_or(0);
                        let name_idx = u16_le(dp, o + 2).unwrap_or(0) as usize + 1;
                        let spr_raw = u16_le(dp, o + 4).unwrap_or(0) as usize;
                        let categorie = u16_le(dp, o + 22).unwrap_or(0) as u8;
                        let prix = u16_le(dp, o + 24).filter(|&p| p > 0 && p < 65535);
                        if (5000..=8999).contains(&id) {
                            let nom = lire_nom(name_idx);
                            if !nom.is_empty() && !self.noms_objets.contains_key(&id) {
                                self.noms_objets.insert(id, nom.clone());
                                self.objets.push(EntreeObjet {
                                    id,
                                    nom,
                                    categorie,
                                    prix,
                                    sprite_idx: (spr_raw > 0 && spr_raw < nspr).then_some(spr_raw),
                                    decoration: false,
                                });
                            }
                        }
                        o += 46;
                    }
                    self.objets.sort_by_key(|x| x.id);
                    for (idx, obj) in self.objets.iter().enumerate() {
                        self.objets_par_id.insert(obj.id, idx);
                    }
                }
            }
        }
    }

    fn charger_mylab(&mut self, rom: &[u8], fr: bool) {
        let Some((_, _, root)) = arc_parse(rom, ASSET_BASE_MYLAB) else {
            return;
        };
        if root.len() < 2 {
            return;
        }
        let cfg = &rom[ASSET_BASE_MYLAB + root[0].offset
            ..ASSET_BASE_MYLAB + root[0].offset + root[0].ulen];
        let spr_pack = &rom[ASSET_BASE_MYLAB + root[1].offset
            ..ASSET_BASE_MYLAB + root[1].offset + root[1].ulen];
        let nspr = pack_ranges(spr_pack).map(|r| r.len()).unwrap_or(0);
        let tab_lang = table_texte_langue(rom, ASSET_BASE_MYLAB, fr);
        let tab_en = table_texte_langue(rom, ASSET_BASE_MYLAB, false);
        let lire_nom = |idx: usize| -> String {
            tab_lang
                .and_then(|t| lire_chaine_table(t, idx))
                .or_else(|| tab_en.and_then(|t| lire_chaine_table(t, idx)))
                .unwrap_or_default()
        };
        if let (Some(s), Some(e)) = (u32_le(cfg, 0x28), u32_le(cfg, 0x2C)) {
            let start = s as usize * 2;
            let end = e as usize * 2;
            if start >= 0x34 && end > start && end <= cfg.len() && (end - start) % 46 == 0 {
                let mut at = start;
                while at + 46 <= end {
                    let id = u16_le(cfg, at).unwrap_or(0);
                    let txt = u16_le(cfg, at + 2).unwrap_or(0) as usize;
                    let spr_raw = u16_le(cfg, at + 4).unwrap_or(0) as usize;
                    let kind = u16_le(cfg, at + 0x16).unwrap_or(0);
                    let prix = u16_le(cfg, at + 0x18).filter(|&p| p > 0 && p < 65535);
                    if id > 0
                        && (kind == 13
                            || ([1, 9, 10, 11, 12, 14].contains(&kind)
                                && u16_le(cfg, at + 0x18).unwrap_or(0xFFFF) != 0xFFFF))
                    {
                        let nom = lire_nom(txt);
                        if !nom.is_empty() && !self.noms_objets.contains_key(&id) {
                            self.noms_objets.insert(id, nom.clone());
                            self.objets.push(EntreeObjet {
                                id,
                                nom,
                                categorie: kind as u8,
                                prix,
                                sprite_idx: (spr_raw > 0 && spr_raw < nspr).then_some(spr_raw),
                                decoration: kind == 13,
                            });
                        }
                    }
                    at += 46;
                }
                self.objets.sort_by_key(|x| x.id);
                for (idx, obj) in self.objets.iter().enumerate() {
                    self.objets_par_id.insert(obj.id, idx);
                }
            }
        }
    }

    pub fn nom_personnage(&self, id: u16) -> String {
        self.personnages
            .get(&id)
            .filter(|e| !e.nom.is_empty())
            .map(|e| e.nom.clone())
            .unwrap_or_else(|| format!("#{id}"))
    }

    pub fn nom_objet(&self, id: u16) -> String {
        self.noms_objets
            .get(&id)
            .cloned()
            .unwrap_or_else(|| format!("#{id}"))
    }

    pub fn minutes_evolution(&self, id: u16) -> Option<u16> {
        self.personnages
            .get(&id)
            .map(|e| e.minutes_evolution)
            .filter(|&m| m > 0)
    }

    /// Decode et cadre la miniature pixel-art d'un objet (56x56 RGBA transparent)
    /// directement depuis le pack de sprites du dump charge.
    pub fn icone_objet(&self, rom: &[u8], id: u16) -> Option<RgbaImage> {
        let idx = *self.objets_par_id.get(&id)?;
        let spr_idx = self.objets.get(idx)?.sprite_idx?;
        let base = if self.est_mylab {
            ASSET_BASE_MYLAB
        } else {
            ASSET_BASE_PARADISE
        };
        let (_, _, root) = arc_parse(rom, base)?;
        let spr_pack = rom.get(
            base + root.get(1)?.offset..base + root.get(1)?.offset + root.get(1)?.ulen,
        )?;
        let ranges = pack_ranges(spr_pack)?;
        let (a, b) = *ranges.get(spr_idx)?;
        let (img, _, _) = decoder_sprite_frame0(&spr_pack[a..b], 0)?;
        normaliser_miniature(&img, 56)
    }

    /// Extrait les blocs sprites bruts (yeux grands 64x32 + yeux petits 32x16)
    /// d'un personnage directement depuis le pack de sprites du dump charge.
    pub fn sprites_yeux_bruts(&self, rom: &[u8], id: u16) -> Option<(Vec<u8>, Vec<u8>)> {
        if self.est_mylab {
            return None;
        }
        let groupe = self.personnages.get(&id)?.groupe_sprite?;
        let (_, _, root) = arc_parse(rom, ASSET_BASE_PARADISE)?;
        let spr_pack = rom.get(
            ASSET_BASE_PARADISE + root.get(1)?.offset
                ..ASSET_BASE_PARADISE + root.get(1)?.offset + root.get(1)?.ulen,
        )?;
        let ranges = pack_ranges(spr_pack)?;
        let (e0, e1) = *ranges.get(groupe + 1)?;
        let (s0, s1) = *ranges.get(groupe + 4)?;
        Some((spr_pack[e0..e1].to_vec(), spr_pack[s0..s1].to_vec()))
    }

    /// Extrait une couleur dominante representative pour chacune des palettes corps
    /// (jusqu'a 16 nuances) d'un personnage depuis son sprite corps.
    pub fn couleurs_corps_personnage(&self, rom: &[u8], id: u16) -> Vec<[u8; 3]> {
        let mut out = Vec::new();
        if self.est_mylab {
            return out;
        }
        let Some(groupe) = self.personnages.get(&id).and_then(|e| e.groupe_sprite) else {
            return out;
        };
        let Some((_, _, root)) = arc_parse(rom, ASSET_BASE_PARADISE) else {
            return out;
        };
        let Some(spr_pack) = rom.get(
            ASSET_BASE_PARADISE + root.get(1).map(|e| e.offset).unwrap_or(0)
                ..ASSET_BASE_PARADISE
                    + root.get(1).map(|e| e.offset + e.ulen).unwrap_or(0),
        ) else {
            return out;
        };
        let Some(ranges) = pack_ranges(spr_pack) else {
            return out;
        };
        let Some(&(b0, b1)) = ranges.get(groupe) else {
            return out;
        };
        let e = &spr_pack[b0..b1];
        let Some(h) = sprite_header(e) else {
            return out;
        };
        let pal_count = (h.num_pal as usize).clamp(1, 16);
        // Decode frame 0 une fois avec la palette 0 pour reperer la couleur dominante hors contour sombre.
        for p in 0..pal_count {
            let Some((img, _, _)) = decoder_sprite_frame0(e, p) else {
                continue;
            };
            let mut counts: HashMap<[u8; 3], usize> = HashMap::new();
            for px in img.pixels() {
                if px[3] == 0 {
                    continue;
                }
                let rgb = [px[0], px[1], px[2]];
                let lum = rgb[0] as u32 + rgb[1] as u32 + rgb[2] as u32;
                if lum < 90 {
                    continue;
                }
                *counts.entry(rgb).or_insert(0) += 1;
            }
            let best = counts
                .into_iter()
                .max_by_key(|&(_, c)| c)
                .map(|(rgb, _)| rgb)
                .unwrap_or([200, 190, 220]);
            out.push(best);
        }
        out
    }

    /// Compose un portrait 64x64 transparent en combinant le corps de `body_id`,
    /// les yeux de `eyes_id` (ou ceux de `body_id` si None) et la palette `pal_set`.
    pub fn portrait_personnage_custom(
        &self,
        rom: &[u8],
        body_id: u16,
        eyes_id: Option<u16>,
        pal_set: usize,
    ) -> Option<RgbaImage> {
        if self.est_mylab {
            return None;
        }
        let entree = self.personnages.get(&body_id)?;
        let groupe = entree.groupe_sprite?;
        let eyes_groupe = eyes_id
            .and_then(|eid| self.personnages.get(&eid)?.groupe_sprite)
            .unwrap_or(groupe);
        let (_, _, root) = arc_parse(rom, ASSET_BASE_PARADISE)?;
        let spr_pack = rom.get(
            ASSET_BASE_PARADISE + root.get(1)?.offset
                ..ASSET_BASE_PARADISE + root.get(1)?.offset + root.get(1)?.ulen,
        )?;
        let ranges = pack_ranges(spr_pack)?;
        let (b0, b1) = *ranges.get(groupe)?;
        let (e0, e1) = *ranges.get(eyes_groupe + 1)?;
        let (m0, m1) = *ranges.get(groupe + 2)?;

        let (body, _, _) = decoder_sprite_frame0(&spr_pack[b0..b1], pal_set)?;
        let mut out = RgbaImage::new(64, 64);
        blitter(&mut out, &body, 0, 0);
        if let Some((eyes, ox, oy)) = decoder_sprite_frame0(&spr_pack[e0..e1], 0) {
            blitter(
                &mut out,
                &eyes,
                entree.decalage_yeux.0 + ox as i32,
                entree.decalage_yeux.1 + oy as i32,
            );
        }
        if let Some((mouth, ox, oy)) = decoder_sprite_frame0(&spr_pack[m0..m1], 0) {
            blitter(
                &mut out,
                &mouth,
                entree.decalage_bouche.0 + ox as i32,
                entree.decalage_bouche.1 + oy as i32,
            );
        }
        Some(out)
    }

    /// Compose un portrait 64x64 transparent du personnage (corps + yeux + bouche)
    /// directement depuis le pack de sprites du dump charge.
    pub fn portrait_personnage(&self, rom: &[u8], id: u16, pal_set: usize) -> Option<RgbaImage> {
        self.portrait_personnage_custom(rom, id, None, pal_set)
    }
}

/// Metadonnees extraites d'un fichier autonome Lab Item (ARC2, 16 Ko).
#[derive(Debug, Clone)]
pub struct ObjetArc2 {
    pub id: u16,
    pub nom: String,
    pub prix_achat: u16,
    pub prix_vente: u16,
    pub octets: Vec<u8>,
}

/// Recadre les marges transparentes d'un sprite et le centre dans un carre `cote x cote`
/// en preservant son ratio et la nettete pixel-art.
fn normaliser_miniature(src: &RgbaImage, cote: u32) -> Option<RgbaImage> {
    let (w, h) = src.dimensions();
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (w, h, 0u32, 0u32);
    for y in 0..h {
        for x in 0..w {
            if src.get_pixel(x, y)[3] > 0 {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }
    if min_x > max_x || min_y > max_y {
        return None;
    }
    let cw = max_x - min_x + 1;
    let ch = max_y - min_y + 1;
    let mut crop = RgbaImage::new(cw, ch);
    for y in 0..ch {
        for x in 0..cw {
            crop.put_pixel(x, y, *src.get_pixel(min_x + x, min_y + y));
        }
    }
    let max_dim = cote.saturating_sub(4).max(1);
    let (nw, nh) = if cw >= ch {
        let nw = max_dim;
        let nh = ((ch as f32 * max_dim as f32 / cw as f32).round() as u32).clamp(1, max_dim);
        (nw, nh)
    } else {
        let nh = max_dim;
        let nw = ((cw as f32 * max_dim as f32 / ch as f32).round() as u32).clamp(1, max_dim);
        (nw, nh)
    };
    let resized = image::imageops::resize(&crop, nw, nh, image::imageops::FilterType::Nearest);
    let mut out = RgbaImage::new(cote, cote);
    let ox = ((cote - nw) / 2) as i32;
    let oy = ((cote - nh) / 2) as i32;
    blitter(&mut out, &resized, ox, oy);
    Some(out)
}

/// Extrait la miniature pixel-art d'un fichier Lab Item autonome (ARC2, 16 Ko).
pub fn icone_objet_arc2(bytes: &[u8]) -> Option<RgbaImage> {
    if bytes.len() != 0x4000 {
        return None;
    }
    let (_, _, ents) = arc_parse(bytes, 0)?;
    let spr_ent = ents.get(1)?;
    let spr_pack = bytes.get(spr_ent.offset..spr_ent.offset + spr_ent.ulen)?;
    let ranges = pack_ranges(spr_pack)?;
    for &(a, b) in &ranges {
        if let Some((img, _, _)) = decoder_sprite_frame0(&spr_pack[a..b], 0) {
            if let Some(mini) = normaliser_miniature(&img, 56) {
                return Some(mini);
            }
        }
    }
    None
}

/// Normalise un bloc ARC2 Lab Item (compact depuis My Lab ou deja 16 Ko) au format
/// exact de 16 Ko (0x4000 octets) attendu par les emplacements Flash de Paradise.
pub fn normaliser_arc2_16ko(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.len() < 0xE0 || bytes.len() > 0x4000 {
        return None;
    }
    let (chk, length, ents) = arc_parse(bytes, 0)?;
    if length + 16 > bytes.len() || ents.len() != 3 || arc_checksum(bytes, 0, length) != chk {
        return None;
    }
    let data = ents[0];
    if data.offset != 64 || data.offset + data.ulen < 0xD6 || u32_le(bytes, data.offset)? != 46 {
        return None;
    }
    if bytes.len() == 0x4000 && length == 0x3FF0 {
        return Some(bytes.to_vec());
    }
    let mut out = vec![0u8; 0x4000];
    out[..bytes.len()].copy_from_slice(bytes);
    out[8..12].copy_from_slice(&(0x3FF0u32).to_le_bytes());
    let new_chk = arc_checksum(&out, 0, 0x3FF0);
    out[4..8].copy_from_slice(&new_chk.to_le_bytes());
    Some(out)
}

/// Valide et lit un fichier Lab Item autonome (format ARC2 de 16 Ko ou compact)
/// avec decodage du nom dans la langue demandee (repli EN).
pub fn analyser_objet_arc2_lang(bytes: &[u8], fr: bool) -> Option<ObjetArc2> {
    let octets = normaliser_arc2_16ko(bytes)?;
    let (_, _, ents) = arc_parse(&octets, 0)?;
    let data = ents[0];
    let words = u32_le(&octets, 64 + 0x4C)? as usize;
    if words * 2 < 0x54 || words * 2 + 2 > data.ulen {
        return None;
    }
    let id = u16_le(&octets, 64 + words * 2)?;
    let prix_achat = u16_le(&octets, 0xD2)?;
    let prix_vente = u16_le(&octets, 0xD4)?;
    let nom = table_texte_langue(&octets, 0, fr)
        .and_then(|t| lire_chaine_table(t, 1))
        .or_else(|| table_texte_langue(&octets, 0, false).and_then(|t| lire_chaine_table(t, 1)))
        .unwrap_or_else(|| format!("ARC2 #{id}"));
    Some(ObjetArc2 {
        id,
        nom,
        prix_achat,
        prix_vente,
        octets,
    })
}

/// Valide et lit un fichier Lab Item autonome (format ARC2 de 16 Ko ou compact).
pub fn analyser_objet_arc2(bytes: &[u8]) -> Option<ObjetArc2> {
    analyser_objet_arc2_lang(bytes, false)
}

/// Information sur un sprite individuel a l'interieur d'un objet Lab Item ARC2.
#[derive(Debug, Clone)]
pub struct SpriteArc2Info {
    pub index: usize,
    pub sw: u8,
    pub sh: u8,
    pub frames: u16,
    pub apercu: RgbaImage,
}

/// Extrait tous les sprites (dimensions + apercu frame 0) contenus dans un objet ARC2.
pub fn sprites_objet_arc2(bytes: &[u8]) -> Vec<SpriteArc2Info> {
    let mut out = Vec::new();
    let Some((_, _, ents)) = arc_parse(bytes, 0) else {
        return out;
    };
    let Some(spr_ent) = ents.get(1) else {
        return out;
    };
    let Some(spr_pack) = bytes.get(spr_ent.offset..spr_ent.offset + spr_ent.ulen) else {
        return out;
    };
    let Some(ranges) = pack_ranges(spr_pack) else {
        return out;
    };
    for (idx, &(a, b)) in ranges.iter().enumerate() {
        let slice = &spr_pack[a..b];
        let Some(h) = sprite_header(slice) else {
            continue;
        };
        if let Some((img, _, _)) = decoder_sprite_frame0(slice, 0) {
            let apercu = normaliser_miniature(&img, 56).unwrap_or(img);
            out.push(SpriteArc2Info {
                index: idx,
                sw: h.sw,
                sh: h.sh,
                frames: h.num_sprites,
                apercu,
            });
        }
    }
    out
}

fn rle_encode_byte(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut i = 0usize;
    while i < data.len() {
        let mut run = 1usize;
        while i + run < data.len() && run < 127 && data[i + run] == data[i] {
            run += 1;
        }
        if run >= 3 {
            out.push(run as u8);
            out.push(data[i]);
            i += run;
        } else {
            let start = i;
            let mut lit = 0usize;
            while i + lit < data.len() && lit < 127 {
                if i + lit + 2 < data.len()
                    && data[i + lit] == data[i + lit + 1]
                    && data[i + lit] == data[i + lit + 2]
                {
                    break;
                }
                lit += 1;
            }
            out.push(0x80 | (lit as u8));
            out.extend_from_slice(&data[start..start + lit]);
            i += lit;
        }
    }
    out.push(0);
    out
}

fn dist_rgb2(a: [u8; 3], b: [u8; 3]) -> i32 {
    let dr = a[0] as i32 - b[0] as i32;
    let dg = a[1] as i32 - b[1] as i32;
    let db = a[2] as i32 - b[2] as i32;
    dr * dr * 2 + dg * dg * 4 + db * db * 3
}

/// Quantifie une image RGBA libre vers un bloc sprite 4bpp RLE+XOR compatible Paradise
/// (exactement `sw x sh`, index 0 transparent, 15 couleurs RGB565 optimales).
fn quantifier_png_vers_sprite_arc2(orig_entry: &[u8], img: &RgbaImage) -> Option<Vec<u8>> {
    let h = sprite_header(orig_entry)?;
    let w = (h.sw as u32).max(1);
    let hh = (h.sh as u32).max(1);
    let iw = (h.iw as u32).max(1);
    let ih = (h.ih as u32).max(1);
    let out_w = w * iw;
    let out_h = hh * ih;
    let ns = (h.num_sprites as usize).max((iw * ih) as usize);
    let npal = (h.num_pal as usize).max(1);

    // Recadre puis ajuste l'image importee dans out_w x out_h en preservant le ratio.
    let (src_w, src_h) = img.dimensions();
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (src_w, src_h, 0u32, 0u32);
    for y in 0..src_h {
        for x in 0..src_w {
            if img.get_pixel(x, y)[3] >= 96 {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }
    let mut canvas = RgbaImage::new(out_w, out_h);
    if min_x <= max_x && min_y <= max_y {
        let cw = max_x - min_x + 1;
        let ch = max_y - min_y + 1;
        let mut crop = RgbaImage::new(cw, ch);
        for y in 0..ch {
            for x in 0..cw {
                crop.put_pixel(x, y, *img.get_pixel(min_x + x, min_y + y));
            }
        }
        let scale = (out_w as f32 / cw as f32).min(out_h as f32 / ch as f32);
        let nw = ((cw as f32 * scale).round() as u32).clamp(1, out_w);
        let nh = ((ch as f32 * scale).round() as u32).clamp(1, out_h);
        let filter = if cw <= out_w * 2 && ch <= out_h * 2 {
            image::imageops::FilterType::Nearest
        } else {
            image::imageops::FilterType::Triangle
        };
        let resized = image::imageops::resize(&crop, nw, nh, filter);
        blitter(
            &mut canvas,
            &resized,
            ((out_w - nw) / 2) as i32,
            ((out_h - nh) / 2) as i32,
        );
    }

    // Selectionne jusqu'a 15 couleurs RGB565 representatives (popularite + eloignement minimal).
    let mut hist: HashMap<u16, usize> = HashMap::new();
    for px in canvas.pixels() {
        if px[3] >= 128 {
            let c565 = rgb_to_rgb565(px[0], px[1], px[2]);
            *hist.entry(c565).or_insert(0) += 1;
        }
    }
    let mut tris: Vec<(u16, usize)> = hist.into_iter().collect();
    tris.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));

    let mut pal565: Vec<u16> = vec![0xF81F]; // index 0 = transparent (magenta cle)
    let mut pal_rgb: Vec<[u8; 3]> = vec![[255, 0, 255]];
    for seuil in [900i32, 250, 0] {
        for &(c565, _) in &tris {
            if pal565.len() >= 16 {
                break;
            }
            if pal565[1..].contains(&c565) {
                continue;
            }
            let rgb = rgb565_to_rgb(c565);
            if seuil > 0
                && pal_rgb[1..]
                    .iter()
                    .any(|&ex| dist_rgb2(ex, rgb) < seuil)
            {
                continue;
            }
            pal565.push(c565);
            pal_rgb.push(rgb);
        }
    }
    while pal565.len() < 16 {
        pal565.push(0);
        pal_rgb.push([0, 0, 0]);
    }

    // Encode les tuiles (iw * ih) en 4bpp, puis repete sur les frames de l'animation.
    let npx = (w * hh) as usize;
    let raw_size = (npx * 4).div_ceil(8);
    let cells_per_frame = (iw * ih) as usize;
    let mut cell_blobs: Vec<Vec<u8>> = Vec::with_capacity(cells_per_frame);
    for gy in 0..ih {
        for gx in 0..iw {
            let mut raw = vec![0u8; raw_size];
            for k in 0..npx {
                let px = canvas.get_pixel(gx * w + (k as u32 % w), gy * hh + (k as u32 / w));
                let idx: u8 = if px[3] < 128 {
                    0
                } else {
                    let rgb = [px[0], px[1], px[2]];
                    (1..16)
                        .min_by_key(|&c| dist_rgb2(pal_rgb[c], rgb))
                        .unwrap_or(1) as u8
                };
                let byte_i = k >> 1;
                if k & 1 == 0 {
                    raw[byte_i] |= idx & 0x0F;
                } else {
                    raw[byte_i] |= (idx & 0x0F) << 4;
                }
            }
            let mut rle = rle_encode_byte(&raw);
            for b in &mut rle {
                *b ^= 0x53;
            }
            cell_blobs.push(rle);
        }
    }

    let pal_offset: u16 = 24;
    let pix_offset: u16 = pal_offset + (npal * 32) as u16;
    let mut out = vec![0u8; pix_offset as usize];
    // Conserve les 4 premiers octets de l'en-tete d'origine puis ecrit le descripteur 4bpp RLE+XOR.
    out[0..4].copy_from_slice(&orig_entry[0..4]);
    out[4] = F_XOR | F_RLE_BYTE | F_TRANSP | 0x03;
    out[5] = 2; // 4bpp
    out[6..8].copy_from_slice(&(ns as u16).to_le_bytes());
    out[8] = h.sw;
    out[9] = h.sh;
    out[10] = h.ox as u8;
    out[11] = h.oy as u8;
    out[12] = h.iw;
    out[13] = h.ih;
    out[14] = orig_entry[14];
    out[15] = npal as u8;
    out[16..18].copy_from_slice(&0u16.to_le_bytes()); // transp = index 0
    out[18..20].copy_from_slice(&pal_offset.to_le_bytes());
    out[20..22].copy_from_slice(&pix_offset.to_le_bytes());
    out[22..24].copy_from_slice(&orig_entry[22..24]);

    for p in 0..npal {
        let base = pal_offset as usize + p * 32;
        for (k, &c565) in pal565.iter().enumerate() {
            out[base + 2 * k..base + 2 * k + 2].copy_from_slice(&c565.to_le_bytes());
        }
    }

    // Table des frames (ns * 8 octets), pointant vers les blobs dedupliques.
    let mut data_off = ns * 8;
    let mut cell_offs = Vec::with_capacity(cells_per_frame);
    for blob in &cell_blobs {
        cell_offs.push((data_off as u32, blob.len() as u32));
        data_off += blob.len();
    }
    for s in 0..ns {
        let (off, ln) = cell_offs[s % cells_per_frame];
        out.extend_from_slice(&off.to_le_bytes());
        out.extend_from_slice(&ln.to_le_bytes());
    }
    for blob in &cell_blobs {
        out.extend_from_slice(blob);
    }
    while out.len() % 4 != 0 {
        out.push(0);
    }
    Some(out)
}

fn construire_table_texte_item(nom: &str) -> Vec<u8> {
    let mut codes: Vec<u16> = nom
        .trim()
        .chars()
        .filter_map(encode_glyph_latin)
        .take(36)
        .collect();
    if codes.is_empty() {
        codes.extend("ITEM".chars().filter_map(encode_glyph_latin));
    }
    codes.push(0);
    // Format natif a 2 chaines (idx 1 = nom, idx 2 = copie/description courte).
    let n = 2u16;
    let s1 = n + 2; // 4 mots = 8 octets
    let s2 = s1 + codes.len() as u16;
    let end = s2 + codes.len() as u16;
    let mut out = Vec::with_capacity(end as usize * 2);
    for w in [n, s1, s2, end] {
        out.extend_from_slice(&w.to_le_bytes());
    }
    for &c in &codes {
        out.extend_from_slice(&c.to_le_bytes());
    }
    for &c in &codes {
        out.extend_from_slice(&c.to_le_bytes());
    }
    while out.len() % 4 != 0 {
        out.push(0);
    }
    out
}

fn empaqueter_arc2(entrees: &[Vec<u8>], pad_16ko: bool) -> Result<Vec<u8>, String> {
    let n = entrees.len();
    let header_len = 16 + 16 * n;
    let mut off = header_len;
    let mut corps = Vec::new();
    let mut meta = Vec::with_capacity(n);
    for e in entrees {
        meta.push((off as u32, e.len() as u32));
        corps.extend_from_slice(e);
        off += e.len();
        while off % 4 != 0 {
            corps.push(0);
            off += 1;
        }
    }
    if pad_16ko && off > 0x4000 {
        return Err(format!(
            "l'objet ARC2 depasse 16 Ko ({off} octets, max 16384)"
        ));
    }
    let total = if pad_16ko { 0x4000 } else { off };
    let mut out = vec![0u8; total];
    out[0..4].copy_from_slice(b"ARC2");
    let length = (total - 16) as u32;
    out[8..12].copy_from_slice(&length.to_le_bytes());
    out[12..16].copy_from_slice(&(n as u32).to_le_bytes());
    for (i, &(eoff, elen)) in meta.iter().enumerate() {
        let base = 16 + 16 * i;
        out[base..base + 4].copy_from_slice(&0u32.to_le_bytes());
        out[base + 4..base + 8].copy_from_slice(&eoff.to_le_bytes());
        out[base + 8..base + 12].copy_from_slice(&elen.to_le_bytes());
        out[base + 12..base + 16].copy_from_slice(&elen.to_le_bytes());
    }
    out[header_len..header_len + corps.len()].copy_from_slice(&corps);
    let chk = arc_checksum(&out, 0, length as usize);
    out[4..8].copy_from_slice(&chk.to_le_bytes());
    Ok(out)
}

/// Personnalise un Lab Item ARC2 existant (nom, prix d'achat, prix de vente et
/// remplacement d'un ou plusieurs sprites par des images PNG/RGBA) et produit un
/// fichier ARC2 valide de 16 Ko pret a etre installe en Flash ou exporte en `.bin`.
pub fn personnaliser_objet_arc2(
    base_bytes: &[u8],
    nouveau_nom: &str,
    prix_achat: u16,
    prix_vente: u16,
    sprites_remplaces: &[(usize, RgbaImage)],
    fr: bool,
) -> Result<ObjetArc2, String> {
    let base = normaliser_arc2_16ko(base_bytes)
        .ok_or_else(|| "objet ARC2 de base invalide".to_string())?;
    let (_, _, ents) = arc_parse(&base, 0).ok_or_else(|| "entete ARC2 illisible".to_string())?;
    if ents.len() != 3 {
        return Err("archive ARC2 incomplete".into());
    }

    // 1. ent[0] : met a jour les prix d'achat (0xD2 -> 0xD2-64 = 0x92 dans ent[0]) et de vente (0x94).
    let mut data_ent = base[ents[0].offset..ents[0].offset + ents[0].ulen].to_vec();
    if data_ent.len() < 0x96 {
        return Err("bloc de donnees ARC2 trop court".into());
    }
    data_ent[0x92..0x94].copy_from_slice(&prix_achat.to_le_bytes());
    data_ent[0x94..0x96].copy_from_slice(&prix_vente.to_le_bytes());

    // 2. ent[1] : reconstruit le SpritePack en remplacant les sprites modifies.
    let orig_sp = &base[ents[1].offset..ents[1].offset + ents[1].ulen];
    let spr_ent = if sprites_remplaces.is_empty() {
        orig_sp.to_vec()
    } else {
        let ranges = pack_ranges(orig_sp).ok_or_else(|| "SpritePack ARC2 illisible".to_string())?;
        let mut blobs: Vec<Vec<u8>> = Vec::with_capacity(ranges.len());
        for (idx, &(a, b)) in ranges.iter().enumerate() {
            if let Some((_, img)) = sprites_remplaces.iter().find(|(i, _)| *i == idx) {
                let mut enc = quantifier_png_vers_sprite_arc2(&orig_sp[a..b], img)
                    .ok_or_else(|| format!("echec d'encodage du sprite #{idx}"))?;
                while enc.len() % 4 != 0 {
                    enc.push(0);
                }
                blobs.push(enc);
            } else {
                let mut orig = orig_sp[a..b].to_vec();
                while orig.len() % 4 != 0 {
                    orig.push(0);
                }
                blobs.push(orig);
            }
        }
        let header_size = blobs.len() * 4;
        let mut sp = Vec::new();
        let mut cur = header_size;
        for b in &blobs {
            sp.extend_from_slice(&(cur as u32).to_le_bytes());
            cur += b.len();
        }
        for b in &blobs {
            sp.extend_from_slice(b);
        }
        sp
    };

    // 3. ent[2] : met a jour le nom dans toutes les langues du TextARC.
    let orig_text_off = ents[2].offset;
    let (_, _, lang_ents) =
        arc_parse(&base, orig_text_off).ok_or_else(|| "TextARC illisible".to_string())?;
    let nom_propre = nouveau_nom.trim();
    let text_ent = if nom_propre.is_empty() {
        base[orig_text_off..orig_text_off + ents[2].ulen].to_vec()
    } else {
        let table_latine = construire_table_texte_item(nom_propre);
        let mut langs: Vec<Vec<u8>> = Vec::with_capacity(lang_ents.len());
        for (li, le) in lang_ents.iter().enumerate() {
            if (1..=6).contains(&li) {
                langs.push(table_latine.clone());
            } else {
                langs.push(
                    base[orig_text_off + le.offset..orig_text_off + le.offset + le.ulen].to_vec(),
                );
            }
        }
        empaqueter_arc2(&langs, false)?
    };

    let packed = empaqueter_arc2(&[data_ent, spr_ent, text_ent], true)?;
    analyser_objet_arc2_lang(&packed, fr)
        .ok_or_else(|| "objet ARC2 reconstruit invalide".to_string())
}

/// Objet Labo ARC2 extrait a la volee d'un dump local de l'utilisateur
/// (My Lab ou autre console Paradise ayant deja recu des objets Labo).
#[derive(Debug, Clone)]
pub struct ObjetArc2Local {
    pub objet: ObjetArc2,
    pub source: String,
    pub empreinte: u32,
}

fn nom_source_dump(chemin: &std::path::Path, est_mylab: bool) -> String {
    if est_mylab {
        return "My Lab".to_string();
    }
    let brut = chemin
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Paradise");
    let bas = brut.to_lowercase();
    for (mot, lib) in [
        ("neon", "Neon Planets"),
        ("glacier", "Glacier"),
        ("tropic", "Tropical"),
        ("jade", "Jade Forest"),
        ("water", "Water"),
        ("sky", "Sky"),
        ("earth", "Land"),
        ("land", "Land"),
    ] {
        if bas.contains(mot) {
            return lib.to_string();
        }
    }
    brut.chars().take(18).collect()
}

/// Scanne les dumps locaux de l'utilisateur (dossier firmwares) pour en extraire
/// tous les Lab Items ARC2 disponibles (aucune ressource tierce embarquee).
pub fn scanner_arc2_locaux(firmwares: &[std::path::PathBuf], fr: bool) -> Vec<ObjetArc2Local> {
    use std::collections::HashSet;
    const BASES_SLOTS_PARADISE: [usize; 3] = [0xD4A000, 0xD3A000, 0xDBA000];
    let mut vus: HashSet<(u16, u32)> = HashSet::new();
    let mut out: Vec<ObjetArc2Local> = Vec::new();

    for chemin in firmwares {
        let Ok(rom) = std::fs::read(chemin) else {
            continue;
        };
        if rom.len() < 0x300000 {
            continue;
        }
        // 1. Dump My Lab : packs ARC2 imbriques a partir de root[3].
        if let Some((_, _, root)) = arc_parse(&rom, ASSET_BASE_MYLAB) {
            if root.len() > 3 {
                let source = nom_source_dump(chemin, true);
                for ent in &root[3..] {
                    let abs_sub = ASSET_BASE_MYLAB + ent.offset;
                    let Some((_, _, sub_ents)) = arc_parse(&rom, abs_sub) else {
                        continue;
                    };
                    for sub in sub_ents {
                        let start = abs_sub + sub.offset;
                        let end = start + sub.ulen;
                        let Some(slice) = rom.get(start..end) else {
                            continue;
                        };
                        if let Some(obj) = analyser_objet_arc2_lang(slice, fr) {
                            let chk = u32_le(&obj.octets, 4).unwrap_or(0);
                            if vus.insert((obj.id, chk)) {
                                out.push(ObjetArc2Local {
                                    objet: obj,
                                    source: source.clone(),
                                    empreinte: chk,
                                });
                            }
                        }
                    }
                }
                continue;
            }
        }
        // 2. Dump Paradise : 40 emplacements ARC2 de 16 Ko en Flash.
        let source = nom_source_dump(chemin, false);
        for &base in &BASES_SLOTS_PARADISE {
            for slot in 0..40 {
                let addr = base + slot * 0x4000;
                if rom.get(addr..addr + 4) != Some(b"ARC2") {
                    continue;
                }
                let Some(slice) = rom.get(addr..addr + 0x4000) else {
                    continue;
                };
                if let Some(obj) = analyser_objet_arc2_lang(slice, fr) {
                    let chk = u32_le(&obj.octets, 4).unwrap_or(0);
                    if vus.insert((obj.id, chk)) {
                        out.push(ObjetArc2Local {
                            objet: obj,
                            source: source.clone(),
                            empreinte: chk,
                        });
                    }
                }
            }
        }
    }

    // Numerote proprement les variantes qui partagent exactement le meme nom et ID.
    let mut comptes: HashMap<(u16, String), usize> = HashMap::new();
    for item in &out {
        *comptes
            .entry((item.objet.id, item.objet.nom.clone()))
            .or_insert(0) += 1;
    }
    let mut curseurs: HashMap<(u16, String), usize> = HashMap::new();
    for item in &mut out {
        let cle = (item.objet.id, item.objet.nom.clone());
        if comptes.get(&cle).copied().unwrap_or(0) > 1 {
            let n = curseurs.entry(cle).or_insert(0);
            *n += 1;
            item.objet.nom = format!("{} (#{n})", item.objet.nom);
        }
    }
    out.sort_by(|a, b| a.objet.id.cmp(&b.objet.id).then(a.objet.nom.cmp(&b.objet.nom)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_glyph_latin_couvre_majuscules_chiffres_et_accents() {
        assert_eq!(decode_glyph_latin(305), Some(' '));
        assert_eq!(decode_glyph_latin(306), Some('0'));
        assert_eq!(decode_glyph_latin(318), Some('A'));
        assert_eq!(decode_glyph_latin(375), Some('&'));
        assert_eq!(decode_glyph_latin(376), Some('\''));
    }

    #[test]
    #[ignore]
    fn fumee_catalogue_sur_firmwares_locaux() {
        let dir = std::env::var("CAPYBARA_TEST_FIRMWARE_DIR").expect("CAPYBARA_TEST_FIRMWARE_DIR");
        let out_dir = std::env::var("CAPYBARA_TEST_OUT_DIR").ok();
        let cas = [
            ("Tamagotchi_Paradise_Earth_MX25L12835F.bin", Edition::Land, false),
            ("Tamagotchi_Paradise_Jade_Forest.BIN", Edition::JadeForest, false),
            ("Tamagotchi_Paradise_Tropical.bin", Edition::Tropics, false),
            ("Tamagotchi_Paradise_Neon_Planets_moonlightbambiii.bin", Edition::Neon, false),
            ("Tamagotchi_MyLab_Firmware.bin", Edition::Land, true),
        ];
        for (fichier, ed, mylab) in cas {
            let p = std::path::Path::new(&dir).join(fichier);
            if !p.exists() {
                continue;
            }
            let rom = std::fs::read(&p).unwrap();
            let cat = CatalogueRom::charger(&rom, ed, mylab, true);
            println!(
                "{fichier}: persos={} objets={} ex_obj={:?}",
                cat.personnages.len(),
                cat.objets.len(),
                cat.objets.iter().take(4).map(|o| (o.id, &o.nom)).collect::<Vec<_>>()
            );
            assert!(!cat.objets.is_empty(), "{fichier} objets vide");
            let mut ok_icones = 0usize;
            for o in &cat.objets {
                if let Some(ico) = cat.icone_objet(&rom, o.id) {
                    if ico.pixels().any(|px| px[3] > 0) {
                        ok_icones += 1;
                    }
                    if let Some(ref od) = out_dir {
                        if (fichier.contains("Neon") && matches!(o.id, 5001 | 6002 | 7002 | 8001))
                            || (mylab && matches!(o.id, 5006 | 20001))
                        {
                            let _ = ico.save(format!("{od}/item_{}_{}.png", if mylab { "ml" } else { "neon" }, o.id));
                        }
                    }
                }
            }
            println!("  item_icones_ok={ok_icones}/{}", cat.objets.len());
            assert!(ok_icones > cat.objets.len() * 8 / 10, "{fichier}: trop peu d'icones objets ({ok_icones}/{})", cat.objets.len());
            if !mylab {
                assert!(!cat.personnages.is_empty(), "{fichier} persos vide");
                let mut ids: Vec<u16> = cat.personnages.keys().copied().collect();
                ids.sort();
                let mut ok_portraits = 0usize;
                for &id in &ids {
                    if let Some(img) = cat.portrait_personnage(&rom, id, 0) {
                        let non_empty = img.pixels().any(|px| px[3] > 0);
                        if non_empty {
                            ok_portraits += 1;
                        }
                        if let Some(ref od) = out_dir {
                            if fichier.contains("Neon") && matches!(id, 1001 | 2001 | 3139 | 4001 | 4002 | 4100) {
                                let _ = img.save(format!("{od}/neon_{id}.png"));
                            }
                        }
                    }
                }
                println!(
                    "  portraits_ok={ok_portraits}/{} carnet={} sample={:?}",
                    ids.len(),
                    cat.carnet.len(),
                    ids.iter().take(5).map(|&id| (id, cat.nom_personnage(id))).collect::<Vec<_>>()
                );
                let attendu_carnet = if ed == Edition::Neon { 64 } else { 66 };
                assert_eq!(cat.carnet.len(), attendu_carnet, "{fichier}: taille carnet labo inattendue");
                assert!(ok_portraits > ids.len() / 2, "{fichier}: trop peu de portraits decodes ({ok_portraits}/{})", ids.len());
            }
        }
        let chemins: Vec<std::path::PathBuf> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| {
                p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("bin"))
            })
            .collect();
        let locaux = scanner_arc2_locaux(&chemins, true);
        let ok_minis = locaux
            .iter()
            .filter(|x| icone_objet_arc2(&x.objet.octets).is_some())
            .count();
        println!(
            "ARC2 locaux: total={} minis_ok={ok_minis} sample={:?}",
            locaux.len(),
            locaux
                .iter()
                .take(8)
                .map(|x| (x.objet.id, &x.objet.nom, &x.source))
                .collect::<Vec<_>>()
        );
        assert!(locaux.len() >= 5, "devrait detecter les ARC2 locaux");
        assert_eq!(ok_minis, locaux.len(), "toutes les miniatures ARC2 doivent se decoder");

        // Verifie aussi le customizer ARC2 (nom, prix, remplacement sprite PNG) sur un vrai objet local.
        let base = &locaux[0].objet;
        let mut fake_png = RgbaImage::new(32, 32);
        for y in 4..28 {
            for x in 4..28 {
                fake_png.put_pixel(x, y, Rgba([240, 80, 120, 255]));
            }
        }
        let custom = personnaliser_objet_arc2(
            &base.octets,
            "CAPY TEST",
            777,
            333,
            &[(0, fake_png)],
            true,
        )
        .expect("personnalisation ARC2 doit reussir");
        assert_eq!(custom.nom, "CAPY TEST");
        assert_eq!(custom.prix_achat, 777);
        assert_eq!(custom.prix_vente, 333);
        assert_eq!(custom.octets.len(), 0x4000);
        assert!(icone_objet_arc2(&custom.octets).is_some());
    }
}
