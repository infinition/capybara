/// Moteur cryptographique AES, base 0x40029000.
///
/// Le bootloader MyLab s'en sert pour dechiffrer le UserFW contenu dans son
/// paquet SN_FWIN avant de le copier en PRAM. La sequence relevee est un
/// AES-256-CTR en deux temps : le moteur calcule un bloc AES sur le compteur,
/// puis le firmware fait lui-meme le ou exclusif avec la charge utile.
///
/// ```text
///   ecrire la cle de 32 octets dans 0x1C..0x28, 0x40..0x44, 0x80..0x84
///   ecrire la source dans 0x10, la destination dans 0x14
///   ecrire la longueur moins un bloc dans 0x18
///   ecrire le controle avec le bit 0 dans 0x00
///   attendre que le bit 0 de 0x04 retombe
/// ```
///
/// Le statut se lit comme un drapeau d'occupation : il vaut un pendant le
/// calcul et zero une fois le resultat disponible. Le pilote boucle donc tant
/// que le bit reste a un, puis reprend.
///
/// La cle est deposee mot par mot en petit boutiste, puis consommee par le
/// moteur dans l'ordre inverse de ces octets. Le bloc source et le resultat
/// subissent le meme renversement. La longueur vaut la taille totale moins
/// 16 octets, ce qui donne zero pour un bloc de 16 octets.
///
/// Le moteur ne fait ici que du chiffrement. C'est le mode utilise au demarrage,
/// pour produire le flux de compteur d'un CTR. Les autres modes annonces par le
/// registre de controle ne sont pas decodes.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct CryptoController {
    pub ctrl: u32,
    /// Bit 0 a un pendant le calcul, a zero quand le resultat est disponible.
    pub status: u32,
    pub source: u32,
    pub destination: u32,
    pub longueur: u32,
    /// Huit mots de cle, dans l'ordre ou le firmware les depose.
    pub cle: [u32; 8],
    /// Nombre de blocs calcules, pour le diagnostic.
    pub blocs: u64,
}

pub const CTRL: u32 = 0x00;
pub const STATUS: u32 = 0x04;
pub const SOURCE: u32 = 0x10;
pub const DESTINATION: u32 = 0x14;
pub const LONGUEUR: u32 = 0x18;

/// Emplacements des huit mots de cle, groupes comme le fait le pilote.
const CLE: [u32; 8] = [0x1C, 0x20, 0x24, 0x28, 0x40, 0x44, 0x80, 0x84];
/// Registres de recopie lus par le pilote apres le chargement de la cle.
///
/// Il les relit et les redepose dans les registres de cle. Les rendre a
/// l'identique garde la cle intacte sans avoir a modeliser l'expansion.
const RECOPIE: [u32; 8] = [0x2C, 0x30, 0x34, 0x38, 0x88, 0x8C, 0x90, 0x94];

pub const CTRL_DEPART: u32 = 1;

impl Default for CryptoController {
    fn default() -> Self {
        Self {
            ctrl: 0,
            status: 0,
            source: 0,
            destination: 0,
            longueur: 0,
            cle: [0; 8],
            blocs: 0,
        }
    }
}

/// Calcul demande, a executer par le bus qui seul voit la memoire.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct OperationAes {
    pub source: u32,
    pub destination: u32,
    pub longueur: u32,
    pub cle: [u32; 8],
}

/// Applique un bloc AES dans l'ordre du materiel.
///
/// Le firmware depose et relit les blocs a l'envers, le moteur travaillant en
/// gros boutiste. Le renversement se fait donc a l'entree et a la sortie.
pub fn transformer_bloc(aes: &crate::emulator::aes::Aes, entree: [u8; 16]) -> [u8; 16] {
    let mut bloc = entree;
    bloc.reverse();
    let mut sortie = aes.encrypt_block(&bloc);
    sortie.reverse();
    sortie
}

impl OperationAes {
    /// Cle AES de 32 octets, dans l'ordre ou le moteur la consomme.
    pub fn cle_octets(&self) -> [u8; 32] {
        let mut octets = [0u8; 32];
        for (i, mot) in self.cle.iter().enumerate() {
            octets[i * 4..i * 4 + 4].copy_from_slice(&mot.to_le_bytes());
        }
        octets.reverse();
        octets
    }

    /// Le registre de longueur vaut la taille totale moins un bloc.
    pub fn taille(&self) -> usize {
        self.longueur.saturating_add(16) as usize & !15
    }
}

impl CryptoController {
    pub fn read_reg(&self, offset: u32) -> u32 {
        match offset {
            // Le bit de depart retombe des la fin du calcul, qui est instantane.
            CTRL => self.ctrl & !CTRL_DEPART,
            STATUS => self.status,
            SOURCE => self.source,
            DESTINATION => self.destination,
            LONGUEUR => self.longueur,
            _ => {
                if let Some(i) = CLE.iter().position(|&o| o == offset) {
                    self.cle[i]
                } else if let Some(i) = RECOPIE.iter().position(|&o| o == offset) {
                    self.cle[i]
                } else {
                    0
                }
            }
        }
    }

    #[must_use]
    pub fn write_reg(&mut self, offset: u32, val: u32) -> Option<OperationAes> {
        match offset {
            CTRL => {
                self.ctrl = val;
                if val & CTRL_DEPART != 0 {
                    self.status = CTRL_DEPART;
                    return Some(OperationAes {
                        source: self.source,
                        destination: self.destination,
                        longueur: self.longueur,
                        cle: self.cle,
                    });
                }
            }
            SOURCE => self.source = val,
            DESTINATION => self.destination = val,
            LONGUEUR => self.longueur = val,
            _ => {
                if let Some(i) = CLE.iter().position(|&o| o == offset) {
                    self.cle[i] = val;
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_cle_est_consommee_dans_l_ordre_inverse() {
        let mut c = CryptoController::default();
        let mots = [
            0x11223344u32,
            0x55667788,
            0x99aabbcc,
            0xddeeff00,
            0x01234567,
            0x89abcdef,
            0xfedcba98,
            0x76543210,
        ];
        for (i, &mot) in mots.iter().enumerate() {
            let _ = c.write_reg(CLE[i], mot);
        }
        let op = c
            .write_reg(CTRL, CTRL_DEPART)
            .expect("le depart doit produire un calcul");
        let octets = op.cle_octets();
        assert_eq!(&octets[..4], &[0x76, 0x54, 0x32, 0x10]);
        assert_eq!(&octets[28..], &[0x11, 0x22, 0x33, 0x44]);
    }

    #[test]
    fn le_bloc_suit_le_vecteur_aes256_du_fips197() {
        let cle: [u8; 32] = std::array::from_fn(|i| i as u8);
        let aes = crate::emulator::aes::Aes::new(&cle);

        let mut entree = [
            0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd,
            0xee, 0xff,
        ];
        entree.reverse();

        let mut attendu = [
            0x8e, 0xa2, 0xb7, 0xca, 0x51, 0x67, 0x45, 0xbf, 0xea, 0xfc, 0x49, 0x90, 0x4b, 0x49,
            0x60, 0x89,
        ];
        attendu.reverse();

        assert_eq!(transformer_bloc(&aes, entree), attendu);
    }

    #[test]
    fn le_statut_signale_l_occupation() {
        let mut c = CryptoController::default();
        assert_eq!(c.read_reg(STATUS), 0);
        let _ = c.write_reg(CTRL, CTRL_DEPART);
        assert_eq!(c.read_reg(STATUS), 1);
    }

    #[test]
    fn la_longueur_ajoute_le_bloc_initial() {
        let mut c = CryptoController::default();
        let _ = c.write_reg(LONGUEUR, 0);
        let op = c.write_reg(CTRL, CTRL_DEPART).unwrap();
        assert_eq!(op.taille(), 16);
        let _ = c.write_reg(LONGUEUR, 16);
        let op = c.write_reg(CTRL, CTRL_DEPART).unwrap();
        assert_eq!(op.taille(), 32);
    }
}
