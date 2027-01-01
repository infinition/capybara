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

fn decode_glyph_latin(code: u16) -> Option<char> {
    const TABLE: &str = " 0123456789+-ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz!\"#$%&'()*,./:;<=>?@[¥]^_`{|}~ÀÁÂÃÄÆÇÉÈÊËÎÏÓÒÔÕÖŒÙÚÛÜŸÍÌÑ¿¡°";
    if (305..305 + 127).contains(&code) {
        let idx = (code - 305) as usize;
        if let Some(ch) = TABLE.chars().nth(idx) {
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

/// Catalogue complet (personnages, portraits, objets) extrait a la volee du dump.
#[derive(Default)]
pub struct CatalogueRom {
    pub personnages: HashMap<u16, EntreePersonnage>,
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

    /// Compose un portrait 64x64 transparent du personnage (corps + yeux + bouche)
    /// directement depuis le pack de sprites du dump charge.
    pub fn portrait_personnage(&self, rom: &[u8], id: u16, pal_set: usize) -> Option<RgbaImage> {
        if self.est_mylab {
            return None;
        }
        let entree = self.personnages.get(&id)?;
        let groupe = entree.groupe_sprite?;
        let (_, _, root) = arc_parse(rom, ASSET_BASE_PARADISE)?;
        let spr_pack = rom.get(
            ASSET_BASE_PARADISE + root.get(1)?.offset
                ..ASSET_BASE_PARADISE + root.get(1)?.offset + root.get(1)?.ulen,
        )?;
        let ranges = pack_ranges(spr_pack)?;
        let (b0, b1) = *ranges.get(groupe)?;
        let (e0, e1) = *ranges.get(groupe + 1)?;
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
                    "  portraits_ok={ok_portraits}/{} sample={:?}",
                    ids.len(),
                    ids.iter().take(5).map(|&id| (id, cat.nom_personnage(id))).collect::<Vec<_>>()
                );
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
    }
}
