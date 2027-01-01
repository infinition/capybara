//! La molette de la Paradise : le geste de la souris, puis l'encodeur.
//!
//! Deux pieces, sans rien d'egui ni de la machine, pour pouvoir les eprouver
//! seules.
//!
//! `Geste` decide ce que veut un appui de souris pose sur la molette dessinee :
//! un clic, un maintien ou une rotation, jamais un melange des trois. Rien
//! n'atteint la console tant que ce n'est pas decide : la broche d'appui
//! descendait autrefois des le premier instant, et chaque rotation commencait
//! donc par un clic que le jeu prenait pour une validation.
//!
//! `Encodeur` joue les crans sur les deux voies, en temps console. Le firmware
//! lit les deux broches a chaque milliseconde, dans son interruption de base de
//! temps, mais ne retient qu'un cran a la fois : releve sur le menu des langues
//! et sur le reglage de la date, un cran qui suit le precedent de 100 ms ou
//! moins se perd parfois, et a partir de 110 ms aucun ne se perd. Les crans
//! sont donc espaces de 120 ms, et il n'en reste jamais plus de deux en
//! attente : la molette s'arrete quand la main s'arrete, au lieu de derouler
//! pendant des secondes une file accumulee.

/// Cycles du coeur pour une milliseconde de temps console.
const MILLISECONDE: u64 = 96_000;

/// Sequence de Gray d'un cran dans le sens positif. Les deux voies sont
/// hautes au repos, ce qui est aussi la position de la detente.
const AVANT: [(bool, bool); 4] = [(false, true), (false, false), (true, false), (true, true)];

/// Crans en attente et cran en cours sur les deux voies de l'encodeur.
#[derive(Debug, Clone, Default)]
pub struct Encodeur {
    /// Crans restant a jouer, avec leur signe.
    en_attente: i32,
    /// Cran en cours : son sens et le cycle ou il a commence.
    en_cours: Option<(i32, u64)>,
    /// Debut du dernier cran joue, pour tenir l'espacement.
    dernier_debut: Option<u64>,
}

impl Encodeur {
    /// Duree de chacune des quatre phases d'un cran. Le firmware echantillonne
    /// a la milliseconde et voit deja des phases d'une demi-milliseconde :
    /// trois laissent une marge sans ralentir le geste.
    pub const PHASE: u64 = 3 * MILLISECONDE;
    /// Ecart entre le debut de deux crans. A 100 ms le firmware en laisse
    /// encore passer, a 110 ms il les voit tous : 120 ms gardent une marge.
    pub const ESPACEMENT: u64 = 120 * MILLISECONDE;
    /// Crans gardes en attente au plus. Au dela, le geste va plus vite que la
    /// console ne lit, et le surplus serait joue bien apres que la main s'est
    /// arretee.
    pub const ATTENTE_MAX: i32 = 2;

    /// Ajoute des crans. Changer de sens oublie ceux de l'autre sens qui
    /// attendaient encore : on veut repartir tout de suite, pas finir de
    /// rembobiner.
    pub fn tourner(&mut self, crans: i32) {
        if crans == 0 {
            return;
        }
        if self.en_attente != 0 && self.en_attente.signum() != crans.signum() {
            self.en_attente = 0;
        }
        self.en_attente = self
            .en_attente
            .saturating_add(crans)
            .clamp(-Self::ATTENTE_MAX, Self::ATTENTE_MAX);
    }

    /// Vrai tant qu'un cran est en cours ou en attente.
    pub fn actif(&self) -> bool {
        self.en_cours.is_some() || self.en_attente != 0
    }

    /// Crans en attente, avec leur signe.
    #[cfg(test)]
    pub fn en_attente(&self) -> i32 {
        self.en_attente
    }

    /// Oublie tout, voies au repos.
    pub fn vider(&mut self) {
        *self = Self::default();
    }

    /// Niveaux des deux voies a l'instant `cycles`, haut valant `true`.
    ///
    /// A appeler aussi souvent que possible pendant la tranche d'emulation :
    /// les phases durent quelques millisecondes, une image en dure seize.
    pub fn niveaux(&mut self, cycles: u64) -> (bool, bool) {
        // Un reveil remet le compteur de cycles a zero : les reperes de
        // l'ancien compteur seraient sinon dans un futur lointain.
        if let Some((sens, debut)) = self.en_cours {
            if cycles < debut {
                self.en_cours = Some((sens, cycles));
                self.dernier_debut = Some(cycles);
            }
        }
        if self.dernier_debut.is_some_and(|d| cycles < d) {
            self.dernier_debut = None;
        }

        if self.en_cours.is_none() && self.en_attente != 0 {
            let libre = self
                .dernier_debut
                .is_none_or(|d| cycles >= d + Self::ESPACEMENT);
            if libre {
                let sens = self.en_attente.signum();
                self.en_attente -= sens;
                self.en_cours = Some((sens, cycles));
                self.dernier_debut = Some(cycles);
            }
        }

        if let Some((sens, debut)) = self.en_cours {
            let phase = ((cycles - debut) / Self::PHASE) as usize;
            if phase < AVANT.len() {
                let (a, b) = AVANT[phase];
                return if sens > 0 { (a, b) } else { (b, a) };
            }
            self.en_cours = None;
        }
        (true, true)
    }
}

/// Ce que le geste rend pour une image.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Sortie {
    /// Crans a jouer, avec leur signe : vers le bas est positif.
    pub crans: i32,
    /// La broche d'appui doit etre tenue pendant cette image.
    pub maintenu: bool,
    /// Un clic bref vient de se terminer.
    pub clique: bool,
    /// Deplacement de la roue dessinee, en fractions de cran, pour qu'elle
    /// suive le pointeur au lieu de sauter d'un cran a l'autre.
    pub glissement: f32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
enum Etat {
    /// Aucun appui en cours sur la molette.
    #[default]
    Repos,
    /// Appui pose, pas encore decide. Rien ne part vers la console.
    Indecis { y0: f32, t0: f64 },
    /// Rotation : jusqu'au relachement, aucun appui ne part.
    Tourne { ancre: f32, dernier_y: f32 },
    /// Maintien : la broche est tenue jusqu'au relachement, et bouger ne
    /// tourne plus rien.
    Tenu,
}

/// Ce que le pointeur fait de la molette pendant une image.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Entree {
    /// Le bouton principal est enfonce, et l'appui a commence sur la molette.
    pub appui: bool,
    /// Le bouton principal est releve. Un appui qui s'arrete sans qu'il le
    /// soit a ete perdu, par exemple quand la molette a cesse d'etre dessinee :
    /// ce n'est pas un clic.
    pub relache: bool,
    /// egui a vu un clic sur la molette. Un appui et son relachement peuvent
    /// tomber dans la meme image, ce que fait un tapotement de pave tactile :
    /// l'appui n'est alors jamais vu enfonce, seul ce clic en reste.
    pub clic: bool,
    /// Position verticale du pointeur, en points.
    pub y: Option<f32>,
    /// Temps de l'interface, en secondes.
    pub maintenant: f64,
    /// Numero de passe d'egui. Un trou dit que la molette n'a pas ete
    /// dessinee entre-temps, et que le geste en cours ne vaut plus rien.
    pub passe: u64,
}

/// Geste de la souris sur la molette dessinee.
#[derive(Debug, Clone, Default)]
pub struct Geste {
    etat: Etat,
    derniere_passe: Option<u64>,
}

impl Geste {
    /// Distance, en points, au dela de laquelle un appui devient une
    /// rotation. Assez pour qu'un clic un peu tremble reste un clic.
    pub const SEUIL_ROTATION: f32 = 4.0;
    /// Duree au bout de laquelle un appui immobile devient un maintien. Le
    /// laboratoire s'ouvre d'autant plus tard, mais une main qui saisit la
    /// roue avant de la tourner a le temps de bouger.
    pub const DELAI_MAINTIEN_S: f64 = 0.45;

    /// Avance le geste d'une image, `pas` etant la course d'un cran en points.
    pub fn avancer(&mut self, entree: Entree, pas: f32) -> Sortie {
        let Entree { appui, relache, clic, y, maintenant, passe } = entree;
        // Une molette qui n'a pas ete dessinee a l'image precedente a perdu
        // son geste : on repart du repos plutot que de le finir a contretemps.
        // Deux passes de la meme image se suivent, elles.
        if self.derniere_passe.is_some_and(|p| passe > p + 1) {
            self.etat = Etat::Repos;
        }
        self.derniere_passe = Some(passe);

        let pas = pas.max(1.0);
        let mut sortie = Sortie::default();
        self.etat = match (self.etat, appui, y) {
            (Etat::Repos, true, Some(y)) => Etat::Indecis { y0: y, t0: maintenant },
            (Etat::Repos, _, _) => {
                sortie.clique = clic;
                Etat::Repos
            }

            (Etat::Indecis { .. }, false, _) => {
                sortie.clique = relache;
                Etat::Repos
            }
            (Etat::Indecis { y0, .. }, true, Some(y)) if (y - y0).abs() > Self::SEUIL_ROTATION => {
                // La course du seuil compte : le premier cran tombe a la meme
                // distance du point de depart que les suivants entre eux.
                let mut etat = Etat::Tourne { ancre: y0, dernier_y: y0 };
                sortie = Self::rouler(&mut etat, y, pas);
                etat
            }
            (Etat::Indecis { t0, .. }, true, _) if maintenant - t0 >= Self::DELAI_MAINTIEN_S => {
                sortie.maintenu = true;
                Etat::Tenu
            }
            (indecis @ Etat::Indecis { .. }, true, _) => indecis,

            (Etat::Tourne { .. }, false, _) => Etat::Repos,
            (mut tourne @ Etat::Tourne { .. }, true, Some(y)) => {
                sortie = Self::rouler(&mut tourne, y, pas);
                tourne
            }
            (tourne @ Etat::Tourne { .. }, true, None) => tourne,

            (Etat::Tenu, false, _) => Etat::Repos,
            (Etat::Tenu, true, _) => {
                sortie.maintenu = true;
                Etat::Tenu
            }
        };
        sortie
    }

    /// Vrai pendant une rotation, pour garder la roue sous le pointeur.
    pub fn tourne(&self) -> bool {
        matches!(self.etat, Etat::Tourne { .. })
    }

    /// Distance signée depuis le dernier cran transmis au jeu.
    pub fn reste(&self, pas: f32) -> f32 {
        match self.etat {
            Etat::Tourne { ancre, dernier_y } => (dernier_y - ancre) / pas.max(1.),
            _ => 0.,
        }
    }

    /// Crans franchis depuis l'ancre, le reste etant garde pour la suite.
    fn rouler(etat: &mut Etat, y: f32, pas: f32) -> Sortie {
        let Etat::Tourne { ancre, dernier_y } = etat else {
            return Sortie::default();
        };
        let crans = ((y - *ancre) / pas).trunc() as i32;
        *ancre += crans as f32 * pas;
        let glissement = (y - *dernier_y) / pas;
        *dernier_y = y;
        Sortie { crans, glissement, ..Sortie::default() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAS: f32 = 16.0;

    /// Une image ordinaire : le bouton releve quand il n'appuie pas.
    fn image(appui: bool, y: f32, maintenant: f64, passe: u64) -> Entree {
        Entree { appui, relache: !appui, clic: false, y: Some(y), maintenant, passe }
    }

    /// Rejoue une suite d'images `(appui, y, temps)` et cumule les sorties.
    fn jouer(images: &[(bool, f32, f64)]) -> (i32, usize, usize) {
        let mut g = Geste::default();
        let (mut crans, mut tenues, mut clics) = (0, 0, 0);
        for (n, &(appui, y, t)) in images.iter().enumerate() {
            let s = g.avancer(image(appui, y, t, n as u64), PAS);
            crans += s.crans;
            tenues += s.maintenu as usize;
            clics += s.clique as usize;
        }
        (crans, tenues, clics)
    }

    #[test]
    fn un_clic_bref_donne_un_seul_appui_et_ne_tourne_pas() {
        let (crans, tenues, clics) =
            jouer(&[(true, 100.0, 0.0), (true, 101.5, 0.05), (true, 101.0, 0.1), (false, 101.0, 0.15)]);
        assert_eq!((crans, tenues, clics), (0, 0, 1));
    }

    #[test]
    fn un_appui_immobile_devient_un_maintien_jusqu_au_relachement() {
        let mut images = vec![(true, 100.0, 0.0)];
        for i in 1..=20 {
            images.push((true, 100.5, i as f64 * 0.05));
        }
        images.push((false, 100.5, 1.1));
        let (crans, tenues, clics) = jouer(&images);
        assert_eq!(crans, 0);
        assert_eq!(clics, 0, "un maintien relache n'est pas un clic de plus");
        // De 0,45 s a 1,0 s inclus.
        assert_eq!(tenues, 12);
    }

    #[test]
    fn une_rotation_ne_presse_jamais_meme_avec_des_pauses() {
        let mut images = vec![(true, 100.0, 0.0)];
        let mut y = 100.0;
        let mut t = 0.0;
        for _ in 0..3 {
            for _ in 0..5 {
                y += 6.0;
                t += 0.016;
                images.push((true, y, t));
            }
            // La main s'arrete une seconde entiere, sans lacher.
            for _ in 0..60 {
                t += 0.016;
                images.push((true, y, t));
            }
        }
        images.push((false, y, t + 0.016));
        let (crans, tenues, clics) = jouer(&images);
        assert_eq!((tenues, clics), (0, 0));
        // 90 points de course, 16 par cran.
        assert_eq!(crans, 5);
    }

    #[test]
    fn une_rotation_lente_tourne_quand_meme() {
        // Un demi-point par image : l'ancien code n'y voyait jamais rien.
        let mut images = vec![(true, 100.0, 0.0)];
        for i in 1..=200 {
            images.push((true, 100.0 - i as f32 * 0.5, i as f64 * 0.016));
        }
        let (crans, tenues, clics) = jouer(&images);
        assert_eq!((crans, tenues, clics), (-6, 0, 0));
    }

    #[test]
    fn le_nombre_de_crans_suit_la_distance_et_pas_la_cadence() {
        for images_par_cran in [1usize, 4, 16] {
            let mut images = vec![(true, 0.0, 0.0)];
            let n = 8 * images_par_cran;
            for i in 1..=n {
                images.push((true, i as f32 * 64.0 / n as f32, i as f64 * 0.004));
            }
            assert_eq!(jouer(&images).0, 4, "{images_par_cran} images par cran");
        }
    }

    #[test]
    fn un_geste_commence_lentement_n_appuie_pas_avant_d_etre_decide() {
        let mut g = Geste::default();
        let s = g.avancer(image(true, 50.0, 0.0, 0), PAS);
        assert!(!s.maintenu && !s.clique && s.crans == 0);
        let s = g.avancer(image(true, 52.0, 0.2, 1), PAS);
        assert!(!s.maintenu, "rien ne part pendant l'indecision");
        let s = g.avancer(image(true, 60.0, 0.3, 2), PAS);
        assert!(!s.maintenu && g.tourne());
    }

    #[test]
    fn un_tapotement_dans_une_seule_image_est_un_clic() {
        // Appui et relachement dans la meme image : l'appui n'est jamais vu.
        let mut g = Geste::default();
        let tape = Entree { clic: true, ..image(false, 50.0, 0.0, 0) };
        assert!(g.avancer(tape, PAS).clique);
        // Le clic qu'egui signale au relachement d'un appui vu n'en fait pas
        // un second.
        let mut g = Geste::default();
        assert!(!g.avancer(image(true, 50.0, 0.0, 0), PAS).clique);
        let relache = Entree { clic: true, ..image(false, 50.0, 0.1, 1) };
        assert!(g.avancer(relache, PAS).clique);
        assert!(!g.avancer(image(false, 50.0, 0.12, 2), PAS).clique);
    }

    #[test]
    fn un_appui_perdu_sans_relachement_n_est_pas_un_clic() {
        let mut g = Geste::default();
        g.avancer(image(true, 50.0, 0.0, 0), PAS);
        // Le bouton est toujours enfonce, mais l'appui n'est plus sur la
        // molette : le geste s'arrete sans rien envoyer.
        let perdu = Entree { relache: false, ..image(false, 50.0, 0.1, 1) };
        assert_eq!(g.avancer(perdu, PAS), Sortie::default());
    }

    #[test]
    fn une_molette_qui_n_a_pas_ete_dessinee_oublie_son_geste() {
        let mut g = Geste::default();
        g.avancer(image(true, 50.0, 0.0, 0), PAS);
        // Revenue dix passes plus tard, bouton releve : pas de clic tardif.
        assert_eq!(g.avancer(image(false, 50.0, 2.0, 10), PAS), Sortie::default());
        // Un maintien interrompu ne reprend pas tout seul.
        let mut g = Geste::default();
        for n in 0..20 {
            g.avancer(image(true, 50.0, n as f64 * 0.05, n), PAS);
        }
        let s = g.avancer(image(true, 50.0, 3.0, 40), PAS);
        assert!(!s.maintenu, "le maintien repart de l'indecision");
    }

    #[test]
    fn l_encodeur_joue_un_cran_en_quatre_phases_puis_revient_au_repos() {
        let mut e = Encodeur::default();
        assert_eq!(e.niveaux(0), (true, true));
        e.tourner(1);
        let p = Encodeur::PHASE;
        let vus: Vec<_> = (0..5).map(|i| e.niveaux(1000 + i * p)).collect();
        assert_eq!(vus, vec![(false, true), (false, false), (true, false), (true, true), (true, true)]);
        assert!(!e.actif());

        e.tourner(-1);
        let depart = 1000 + Encodeur::ESPACEMENT;
        let vus: Vec<_> = (0..4).map(|i| e.niveaux(depart + i * p)).collect();
        assert_eq!(vus, vec![(true, false), (false, false), (false, true), (true, true)]);
    }

    #[test]
    fn l_encodeur_espace_les_crans_et_borne_l_attente() {
        let mut e = Encodeur::default();
        e.tourner(10);
        assert_eq!(e.en_attente(), Encodeur::ATTENTE_MAX);
        let mut debuts = Vec::new();
        let mut avant = (true, true);
        let mut c = 0;
        while c < 2 * Encodeur::ESPACEMENT * 4 {
            let n = e.niveaux(c);
            if avant == (true, true) && n != (true, true) {
                debuts.push(c);
            }
            avant = n;
            c += MILLISECONDE / 5;
        }
        assert_eq!(debuts.len(), 2, "pas plus de crans que l'attente n'en garde");
        assert!(debuts[1] - debuts[0] >= Encodeur::ESPACEMENT);
    }

    #[test]
    fn changer_de_sens_oublie_les_crans_de_l_autre_sens() {
        let mut e = Encodeur::default();
        e.tourner(2);
        e.tourner(-1);
        assert_eq!(e.en_attente(), -1);
    }

    #[test]
    fn un_compteur_remis_a_zero_ne_bloque_pas_l_encodeur() {
        let mut e = Encodeur::default();
        e.tourner(1);
        e.niveaux(50_000_000);
        e.tourner(1);
        // Le reveil a remis les cycles a zero.
        let mut c = 0;
        let mut vu = false;
        while c < 2 * Encodeur::ESPACEMENT {
            if e.niveaux(c) != (true, true) {
                vu = true;
            }
            c += MILLISECONDE;
        }
        assert!(vu);
        assert!(!e.actif());
    }
}
