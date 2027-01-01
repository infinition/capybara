//! Points de reprise horodates : revenir a une heure anterieure.
//!
//! L'anneau d'instantanes de `etat.rs` est un filet de mise au point : il garde
//! les dernieres secondes et meurt avec la session. Ce journal la est fait pour
//! le joueur. Il prend un point par minute, l'ecrit sur le disque a cote des
//! sauvegardes, et l'elague avec l'age : toutes les minutes sur le dernier quart
//! d'heure, toutes les cinq minutes sur l'heure, toutes les demi heures sur
//! douze heures, puis un point par jour sur trente jours.
//! Les points protégés restent hors de la rotation des sauvegardes.
//!
//! Le dossier est celui de l'emplacement de sauvegarde : les points suivent la
//! partie et non la console. Deux parties menees sur le meme dump ont chacune
//! leur passe, et revenir en arriere sur l'une ne propose jamais les points de
//! l'autre.

use std::path::{Path, PathBuf};

use chrono::{Datelike, DateTime, Duration, Local};

use crate::emulator::etat::Instantane;
use crate::emulator::Machine;

/// Un point de reprise, tel qu'il est retenu dans l'index.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct PointDeReprise {
    /// Heure de l'ordinateur au moment de la prise.
    pub quand: DateTime<Local>,
    /// Pas executes par la console, pour se reperer dans l'emulation.
    pub cycles: u64,
    /// Nom du fichier dans le dossier du journal.
    pub fichier: String,
    #[serde(default)]
    pub scene: Option<u16>,
    #[serde(default)]
    pub precedente: Option<u16>,
    #[serde(default)]
    pub protege: bool,
}

impl PointDeReprise {
    /// Age du point, tel qu'on l'annonce dans la liste.
    pub fn age(&self) -> Duration {
        Local::now().signed_duration_since(self.quand)
    }

    /// Age en toutes lettres, court : « il y a 5 min », « il y a 2 h 10 ».
    pub fn age_lisible(&self) -> String {
        let age = self.age();
        let minutes = age.num_minutes().max(0);
        if minutes < 1 {
            return "a l'instant".to_string();
        }
        if minutes < 60 {
            return format!("il y a {} min", minutes);
        }
        let heures = minutes / 60;
        let reste = minutes % 60;
        if reste == 0 {
            format!("il y a {} h", heures)
        } else {
            format!("il y a {} h {:02}", heures, reste)
        }
    }

    pub fn age_lisible_en(&self) -> String {
        let minutes = self.age().num_minutes().max(0);
        if minutes < 1 {
            return "just now".to_string();
        }
        if minutes < 60 {
            return format!("{} min ago", minutes);
        }
        let heures = minutes / 60;
        let reste = minutes % 60;
        if reste == 0 {
            format!("{} h ago", heures)
        } else {
            format!("{} h {:02} ago", heures, reste)
        }
    }

    pub fn age_lisible_zh(&self) -> String {
        let minutes = self.age().num_minutes().max(0);
        if minutes < 1 {
            return "刚刚".to_string();
        }
        if minutes < 60 {
            return format!("{} 分钟前", minutes);
        }
        let heures = minutes / 60;
        let reste = minutes % 60;
        if reste == 0 {
            format!("{} 小时前", heures)
        } else {
            format!("{} 小时 {:02} 分钟前", heures, reste)
        }
    }
}

/// Journal des points de reprise d'une console.
pub struct Journal {
    /// Dossier du journal. Sans lui rien n'est ecrit : c'est le cas tant
    /// qu'aucun dump n'est charge.
    dossier: Option<PathBuf>,
    points: Vec<PointDeReprise>,
    derniere_prise: Option<std::time::Instant>,
    deces: bool,
    erreur_ecriture: bool,
}

/// Ecart entre deux prises.
const CADENCE: std::time::Duration = std::time::Duration::from_secs(60);

/// Au dela de cet age, un point automatique est efface.
fn age_maximal() -> Duration {
    Duration::days(30)
}

/// Case d'un point, selon son age : de deux points de la meme case, seul le
/// plus ancien reste.
///
/// Le passe proche vaut d'etre fin, le passe lointain non : rien n'est
/// regroupe sur le dernier quart d'heure, puis les points tombent dans des
/// cases de cinq minutes jusqu'a l'heure, de trente minutes jusqu'a douze
/// heures, et d'une journee calendaire locale au dela jusqu'a trente jours.
fn case(quand: DateTime<Local>, age: Duration) -> Option<(i64, i64)> {
    if age < Duration::minutes(15) {
        return None;
    }
    if age < Duration::hours(1) {
        let largeur = 5 * 60;
        return Some((largeur, quand.timestamp().div_euclid(largeur)));
    }
    if age < Duration::hours(12) {
        let largeur = 30 * 60;
        return Some((largeur, quand.timestamp().div_euclid(largeur)));
    }
    let jour = quand.date_naive().num_days_from_ce() as i64;
    Some((24 * 3600, jour))
}

/// Ecart minimal entre deux points gardes du dernier quart d'heure. Une prise
/// faite a la main juste apres une prise reguliere la remplace.
fn pas_minimal() -> Duration {
    Duration::seconds(55)
}

impl Default for Journal {
    fn default() -> Self {
        Self {
            deces: false,
            erreur_ecriture: false,
            dossier: None,
            points: Vec::new(),
            derniere_prise: None,
        }
    }
}

impl Journal {
    /// Ouvre le journal d'une console et relit son index.
    ///
    /// Un point dont le fichier a disparu est oublie : le dossier peut avoir
    /// ete nettoye a la main entre deux lancements.
    pub fn ouvrir(&mut self, dossier: PathBuf) {
        self.fermer();
        let index = dossier.join("index.json");
        let points: Vec<PointDeReprise> = match std::fs::create_dir_all(&dossier)
            .and_then(|_| std::fs::read(&index))
        {
            Ok(data) => match serde_json::from_slice(&data) {
                Ok(points) => points,
                Err(_) => {
                    self.erreur_ecriture = true;
                    return;
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && dossier.is_dir() => Vec::new(),
            Err(_) => {
                self.erreur_ecriture = true;
                return;
            }
        };
        self.deces = dossier.join("deces").is_file();
        self.points = points
            .into_iter()
            .filter(|p| {
                Path::new(&p.fichier).file_name().and_then(|n| n.to_str()) == Some(&p.fichier)
                    && dossier.join(&p.fichier).is_file()
            })
            .collect();
        self.points.sort_by_key(|p| p.quand);
        self.dossier = Some(dossier);
        // Le compteur repart : on ne veut pas d'une prise immediate au
        // chargement, la console vient a peine de reprendre.
        self.derniere_prise = Some(std::time::Instant::now());
    }

    pub fn deces(&self) -> bool {
        self.deces
    }

    pub fn reprendre(&mut self) {
        if let Some(dir) = &self.dossier {
            let _ = std::fs::remove_file(dir.join("deces"));
        }
        self.deces = false;
        self.derniere_prise = Some(std::time::Instant::now());
    }

    /// Les événements sont résolus par nom, les indices changent selon l'édition.
    pub fn surveiller(&mut self, scene: &str, table: &super::scenes::TableScenes) {
        if self.deces {
            if matches!(
                scene,
                "EVENT_BIRTH" | "EVENT_RESCUE" | "EVENT_EVOLUTION" | "EVENT_TO_WAKE"
            ) {
                self.reprendre();
            }
            return;
        }
        if !matches!(scene, "EVENT_DYING" | "EVENT_DEAD") {
            return;
        }
        let Some(dir) = &self.dossier else {
            return;
        };
        let avant = self.points.clone();
        let mut modifie = false;
        for p in self.points.iter_mut().rev() {
            if p.fichier.starts_with("importe-") {
                continue;
            }
            let chemin = dir.join(&p.fichier);
            if p.precedente.is_none() {
                let Ok(ancien) = Instantane::lire(&chemin) else {
                    continue;
                };
                (p.scene, p.precedente) = apercu(&ancien, &chemin).unzip();
                modifie = true;
            }
            if matches!(
                p.scene.and_then(|id| table.observation(id, p.precedente)),
                None | Some("EVENT_DYING" | "EVENT_DEAD" | "VIEWER_GHOST")
            ) {
                continue;
            }
            if p.protege {
                break;
            }
            if std::fs::read_to_string(chemin.with_extension("note.json"))
                .ok()
                .as_deref()
                == Some("\"save.dead\"")
            {
                continue;
            }
            p.protege = true;
            modifie = true;
            break;
        }
        if modifie && self.ecrire_index(dir).is_err() {
            self.points = avant;
            self.erreur_ecriture = true;
            return;
        }
        if scene == "EVENT_DEAD" {
            self.deces = true;
            self.erreur_ecriture |= std::fs::write(dir.join("deces"), []).is_err();
        }
    }

    pub fn proteger(&mut self, indice: usize) {
        if let (Some(dir), Some(p)) = (&self.dossier, self.points.get_mut(indice)) {
            let avant = p.protege;
            p.protege = true;
            if self.ecrire_index(dir).is_err() {
                self.points[indice].protege = avant;
                self.erreur_ecriture = true;
            }
        }
    }

    pub fn prendre_erreur(&mut self) -> bool {
        std::mem::take(&mut self.erreur_ecriture)
    }

    /// Ferme le journal, sans rien effacer sur le disque.
    pub fn fermer(&mut self) {
        self.deces = false;
        self.erreur_ecriture = false;
        self.dossier = None;
        self.points.clear();
        self.derniere_prise = None;
    }

    pub fn points(&self) -> &[PointDeReprise] {
        &self.points
    }

    pub fn actif(&self) -> bool {
        self.dossier.is_some()
    }

    /// Prend un point si la cadence est atteinte. A appeler a chaque image.
    ///
    /// La prise recopie la memoire vive et l'ecrit en JSON, ce qui prend
    /// quelques dizaines de millisecondes. Une fois par minute, c'est
    /// imperceptible ; plus souvent, cela se verrait.
    pub fn suivre(&mut self, machine: &Machine) {
        let Some(dossier) = self.dossier.clone() else {
            return;
        };
        if self.deces || !machine.is_running {
            return;
        }
        let maintenant = std::time::Instant::now();
        if let Some(derniere) = self.derniere_prise {
            if maintenant.duration_since(derniere) < CADENCE {
                return;
            }
        }
        self.derniere_prise = Some(maintenant);

        if !self.prendre_maintenant(machine) {
            self.erreur_ecriture = true;
            return;
        }
        self.elaguer(&dossier);
    }

    /// Prend un point tout de suite, sans attendre la cadence.
    ///
    /// C'est le geste qu'on fait avant une betise : juste avant de tenter
    /// quelque chose, on pose un repere.
    pub fn prendre_maintenant(&mut self, machine: &Machine) -> bool {
        self.prendre_avec_protection(machine, false)
    }

    /// Prend un point manuel immediatement protege afin qu'il apparaisse en tete
    /// de liste et ne soit pas efface par la rotation automatique.
    pub fn prendre_manuel(&mut self, machine: &Machine) -> bool {
        self.prendre_avec_protection(machine, true)
    }

    fn prendre_avec_protection(&mut self, machine: &Machine, protege: bool) -> bool {
        let Some(dossier) = self.dossier.clone() else {
            return false;
        };
        let quand = Local::now();
        let fichier = format!("{}.tamastate", quand.format("%Y%m%d-%H%M%S-%9f"));
        let etat = machine.instantane();
        if ecrire_nouveau(&etat, &dossier.join(&fichier)).is_err() {
            return false;
        }
        let (scene, precedente) = apercu(&etat, &dossier.join(&fichier)).unzip();
        self.points.push(PointDeReprise {
            protege,
            quand,
            cycles: etat.cycles,
            fichier,
            scene,
            precedente,
        });
        if self.ecrire_index(&dossier).is_err() {
            if let Some(point) = self.points.pop() {
                retirer(&dossier, &point.fichier);
            }
            return false;
        }
        self.derniere_prise = Some(std::time::Instant::now());
        true
    }

    /// Recopie un instantane venu d'ailleurs dans le journal.
    ///
    /// Il est relu avant d'etre adopte : un fichier illisible ne doit pas
    /// entrer dans la liste, on ne s'en apercevrait qu'au moment de s'en
    /// servir. Son heure est celle du fichier, a defaut celle du jour.
    pub fn adopter(&mut self, source: &Path, machine: &Machine) -> Result<bool, &'static str> {
        let Some(dossier) = self.dossier.clone() else {
            return Err("save.no_slot");
        };
        let etat = Instantane::lire(source).map_err(|_| "save.snaperror")?;
        if !etat.compatible(machine) {
            return Err("save.incompatible");
        }
        let quand: DateTime<Local> = std::fs::metadata(source)
            .and_then(|m| m.modified())
            .map(DateTime::from)
            .unwrap_or_else(|_| Local::now());
        let fichier = format!(
            "importe-{}-{:016x}.tamastate",
            quand.format("%Y%m%d-%H%M%S"),
            rand::random::<u64>()
        );
        ecrire_nouveau(&etat, &dossier.join(&fichier)).map_err(|_| "save.journal_error")?;
        let (scene, precedente) = apercu(&etat, &dossier.join(&fichier)).unzip();
        self.points.push(PointDeReprise {
            protege: true,
            quand,
            cycles: etat.cycles,
            fichier: fichier.clone(),
            scene,
            precedente,
        });
        self.points.sort_by_key(|p| p.quand);
        if self.ecrire_index(&dossier).is_err() {
            self.points.retain(|p| p.fichier != fichier);
            retirer(&dossier, &fichier);
            return Err("save.journal_error");
        }
        Ok(etat.empreinte.is_none())
    }

    /// Chemin du fichier d'un point, pour le recopier ailleurs.
    pub fn chemin_du_point(&self, indice: usize) -> Option<PathBuf> {
        let dossier = self.dossier.as_ref()?;
        Some(dossier.join(&self.points.get(indice)?.fichier))
    }

    /// Relit le point demande.
    pub fn restaurer(&self, indice: usize) -> Option<Instantane> {
        let dossier = self.dossier.as_ref()?;
        let point = self.points.get(indice)?;
        Instantane::lire(&dossier.join(&point.fichier)).ok()
    }

    /// Efface un point, fichier compris.
    pub fn oublier(&mut self, indice: usize) {
        let Some(dossier) = self.dossier.clone() else {
            return;
        };
        if indice >= self.points.len() || self.points[indice].protege {
            return;
        }
        let point = self.points.remove(indice);
        if self.ecrire_index(&dossier).is_err() {
            self.points.insert(indice, point);
            self.erreur_ecriture = true;
            return;
        }
        retirer(&dossier, &point.fichier);
    }

    /// Ne retirer les fichiers qu'après validation du nouvel index.
    fn elaguer(&mut self, dossier: &Path) {
        let garder = a_garder(&self.points, Local::now());
        if self.points.iter().zip(&garder).all(|(p, g)| p.protege || *g) {
            return;
        }
        let avant = std::mem::take(&mut self.points);
        self.points = avant.iter().zip(&garder)
            .filter(|(p, g)| p.protege || **g)
            .map(|(p, _)| p.clone()).collect();
        if self.ecrire_index(dossier).is_err() {
            self.points = avant;
            self.erreur_ecriture = true;
            return;
        }
        for (point, garde) in avant.into_iter().zip(garder) {
            if !garde && !point.protege {
                retirer(dossier, &point.fichier);
            }
        }
    }

    fn ecrire_index(&self, dossier: &Path) -> std::io::Result<()> {
        use std::io::Write;
        let donnees = serde_json::to_vec_pretty(&self.points)?;
        let tmp = dossier.join("index.tmp");
        let mut fichier = std::fs::File::create(&tmp)?;
        fichier.write_all(&donnees)?;
        fichier.sync_all()?;
        drop(fichier);
        std::fs::rename(tmp, dossier.join("index.json"))
    }
}

/// Dit, pour chaque point, s'il survit a l'elagage fait a l'heure `maintenant`.
///
/// Les points sont ranges du plus ancien au plus recent.
fn a_garder(points: &[PointDeReprise], maintenant: DateTime<Local>) -> Vec<bool> {
    let mut garder = vec![false; points.len()];
    // Les points plus vieux qu'un quart d'heure, du plus ancien au plus
    // recent : le premier de chaque case reste.
    let mut derniere_case = None;
    for (i, point) in points.iter().enumerate() {
        let age = maintenant.signed_duration_since(point.quand);
        if age > age_maximal() {
            continue;
        }
        let Some(case) = case(point.quand, age) else {
            continue;
        };
        if derniere_case != Some(case) {
            derniere_case = Some(case);
            garder[i] = true;
        }
    }
    // Le dernier quart d'heure, du plus recent au plus ancien : chaque point
    // garde doit etre assez loin du precedent.
    let mut precedent: Option<DateTime<Local>> = None;
    for (i, point) in points.iter().enumerate().rev() {
        let age = maintenant.signed_duration_since(point.quand);
        if case(point.quand, age).is_some() {
            break;
        }
        let assez_loin = match precedent {
            None => true,
            Some(p) => p.signed_duration_since(point.quand) >= pas_minimal(),
        };
        if assez_loin {
            precedent = Some(point.quand);
            garder[i] = true;
        }
    }
    garder
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn point(quand: DateTime<Local>) -> PointDeReprise {
        PointDeReprise {
            protege: false,
            quand,
            scene: None,
            precedente: None,
            cycles: 0,
            fichier: String::new(),
        }
    }

    /// Fait tourner le journal comme `suivre` : un point par minute, elague a
    /// chaque prise. Rend les points restants au bout de `minutes`.
    fn journal_apres(minutes: i64) -> (DateTime<Local>, Vec<DateTime<Local>>) {
        let debut = Local.with_ymd_and_hms(2026, 3, 2, 8, 0, 0).unwrap();
        let mut points: Vec<PointDeReprise> = Vec::new();
        let mut maintenant = debut;
        for minute in 0..=minutes {
            maintenant = debut + Duration::minutes(minute);
            points.push(point(maintenant));
            let garder = a_garder(&points, maintenant);
            points = points
                .into_iter()
                .zip(garder)
                .filter(|(_, g)| *g)
                .map(|(p, _)| p)
                .collect();
        }
        (maintenant, points.into_iter().map(|p| p.quand).collect())
    }

    #[test]
    fn une_longue_partie_garde_un_point_par_demi_heure_au_dela_de_l_heure() {
        let (maintenant, points) = journal_apres(9 * 60);
        let ages: Vec<i64> = points
            .iter()
            .map(|q| maintenant.signed_duration_since(*q).num_minutes())
            .collect();
        eprintln!("{} points, ages en minutes : {:?}", ages.len(), ages);

        // Le dernier quart d'heure, minute par minute.
        assert!(ages.iter().filter(|&&a| a < 15).count() >= 14, "{ages:?}");
        // Jamais plus de cinq minutes de trou entre un quart d'heure et une
        // heure, ni plus d'une demi heure au dela.
        for paire in ages.windows(2) {
            let (ancien, recent) = (paire[0], paire[1]);
            let trou = ancien - recent;
            let permis = if ancien <= 60 { 5 } else { 30 };
            assert!(
                trou <= permis,
                "{trou} min between {ancien} and {recent} min ago: {ages:?}"
            );
        }
        // Et le plus ancien point remonte bien au debut de la partie.
        assert!(ages[0] >= 9 * 60 - 30, "{ages:?}");
    }

    #[test]
    fn au_dela_de_douze_heures_un_point_par_jour_est_garde_puis_efface_apres_trente_jours() {
        let maintenant = Local.with_ymd_and_hms(2026, 4, 15, 18, 0, 0).unwrap();
        let mut points = Vec::new();
        // 35 jours avec 3 points par jour.
        for jour in (1..=35).rev() {
            for heure in [9, 14, 20] {
                let t = maintenant - Duration::days(jour) + Duration::hours(heure - 18);
                points.push(point(t));
            }
        }
        points.sort_by_key(|p| p.quand);
        let garder = a_garder(&points, maintenant);
        let restants: Vec<DateTime<Local>> = points
            .into_iter()
            .zip(garder)
            .filter(|(_, g)| *g)
            .map(|(p, _)| p.quand)
            .collect();

        // Aucun point de plus de 30 jours ne survit.
        for q in &restants {
            assert!(
                maintenant.signed_duration_since(*q) <= age_maximal(),
                "point trop ancien garde : {q}"
            );
        }
        // Entre 1 et 29 jours, on garde exactement un point par jour calendaire.
        let mut jours_uniques = std::collections::HashSet::new();
        for q in &restants {
            if maintenant.signed_duration_since(*q) >= Duration::hours(12) {
                assert!(
                    jours_uniques.insert(q.date_naive()),
                    "doublon journalier pour {}",
                    q.date_naive()
                );
            }
        }
        assert!(
            jours_uniques.len() >= 28 && jours_uniques.len() <= 30,
            "attendu ~29 jours retenus, obtenu {}",
            jours_uniques.len()
        );
    }
}

fn ecrire_nouveau(etat: &Instantane, chemin: &Path) -> std::io::Result<()> {
    use std::io::Write;
    let data = serde_json::to_vec(etat)?;
    let mut fichier = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(chemin)?;
    if let Err(e) = fichier.write_all(&data).and_then(|_| fichier.sync_all()) {
        drop(fichier);
        let _ = std::fs::remove_file(chemin);
        return Err(e);
    }
    Ok(())
}

pub fn apercu(etat: &Instantane, chemin: &Path) -> Option<(u16, u16)> {
    let d = &etat.periph.display;
    if d.is_enabled {
        if let Ok(frame) = crate::capture::CaptureFrame::from_rgb565(
            d.width as u32,
            d.height as u32,
            &d.vram,
            true,
        ) {
            let _ =
                crate::capture::screenshot_png(&chemin.with_extension("preview.png"), &frame, 1);
        }
    }
    if d.my_lab {
        return None;
    }
    super::scenes::lire(
        &etat.sram,
        super::Edition::depuis_le_nom(Path::new(&etat.firmware)),
    )
}

fn retirer(dossier: &Path, fichier: &str) {
    let chemin = dossier.join(fichier);
    let _ = std::fs::remove_file(&chemin);
    let _ = std::fs::remove_file(chemin.with_extension("preview.png"));
    let _ = std::fs::remove_file(chemin.with_extension("note.json"));
}

#[cfg(test)]
mod tests_protection {
    use super::*;
    use crate::emulator::scenes::TableScenes;

    #[test]
    fn sauvegarde_ancienne_sans_metadonnees() {
        let point: PointDeReprise = serde_json::from_value(serde_json::json!({
            "quand": Local::now(), "cycles": 42, "fichier": "ancien.tamastate"
        }))
        .unwrap();
        assert!(!point.protege);
        assert_eq!(point.scene, None);
    }

    #[test]
    fn le_dernier_point_avant_danger_survit_au_redemarrage_et_a_la_rotation() {
        let dir = std::env::temp_dir().join(format!("capybara-{:016x}", rand::random::<u64>()));
        let mut j = Journal::default();
        j.ouvrir(dir.clone());
        let mut m = Machine::new();
        m.is_running = true;
        m.periph.display.is_enabled = true;
        m.periph.display.vram[0] = 0xf800;
        m.bus.sram.data[0x1bf4..0x1bf6].fill(0);
        let table = TableScenes {
            base: 0,
            noms: vec![
                "PSID_HOME".into(),
                "PSID_EVENT_DYING".into(),
                "PSID_EVENT_DEAD".into(),
            ],
        };
        assert!(j.prendre_maintenant(&m));
        let path = j.chemin_du_point(0).unwrap();
        let image = image::open(path.with_extension("preview.png"))
            .unwrap()
            .to_rgb8();
        assert_eq!(image.get_pixel(0, 0).0, [255, 0, 0]);
        m.bus.sram.data[0x1bf4] = 1;
        assert!(j.prendre_maintenant(&m));
        assert!(ecrire_nouveau(&m.instantane(), &path).is_err());
        j.surveiller("EVENT_DEAD", &table);
        assert!(j.points[0].protege && !j.points[1].protege);
        j.points[0].quand = Local::now() - Duration::days(40);
        j.elaguer(&dir);
        j.ecrire_index(&dir).unwrap();
        j.fermer();
        assert!(!j.deces());
        j.ouvrir(dir.clone());
        assert!(j.deces());
        j.oublier(0);
        assert_eq!(j.restaurer(0).unwrap().sram[0x1bf4], 0);
        assert!(j.points[0].protege);
        let total = j.points.len();
        j.derniere_prise = None;
        j.suivre(&m);
        assert_eq!(j.points.len(), total);
        j.surveiller("EVENT_BIRTH", &table);
        assert!(!j.deces());
        j.adopter(&path, &m).unwrap();
        j.adopter(&path, &m).unwrap();
        assert_eq!(
            j.points
                .iter()
                .map(|p| &p.fichier)
                .collect::<std::collections::HashSet<_>>()
                .len(),
            total + 2
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}
