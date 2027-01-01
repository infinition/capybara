use capybara::emulator::{sauvegarde::Sauvegarde, Machine};

#[test]
fn regression_isolation_des_emplacements() {
    let dir = std::env::temp_dir().join(format!("capy-{:016x}", rand::random::<u64>()));
    let mut m = Machine::new();
    m.bus.flash.figer_reference();
    for (slot, offset, octet) in [("A", 0x1000, 41), ("B", 0x2000, 82)] {
        m.bus.flash.revenir_a_la_reference();
        m.bus.flash.write_u8(offset, octet);
        Sauvegarde::depuis(&m).ecrire(&dir.join(slot)).unwrap();
    }
    for (nom, page, valeur) in [("A", 1, 41), ("B", 2, 82), ("A", 1, 41)] {
        let path = dir.join(nom);
        m.ouvrir_sauvegarde(path.clone()).unwrap();
        m.reset();
        m.ecrire_sauvegarde().unwrap();
        let pages = Sauvegarde::lire(&path).unwrap().pages;
        assert_eq!(pages.len(), 1);
        assert_eq!(pages[&page][0], valeur);
    }
    std::fs::write(dir.join("B"), b"incomplet").unwrap();
    assert!(m.ouvrir_sauvegarde(dir.join("B")).is_err());
    assert_eq!(m.sauvegarde_active, Some(dir.join("A")));
    assert_eq!(m.bus.flash.read_u8(0x1000), 41);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn regression_index_et_protection() {
    use capybara::emulator::reprises::Journal;
    let dir = std::env::temp_dir().join(format!("capy-{:016x}", rand::random::<u64>()));
    let mut j = Journal::default();
    let m = Machine::new();
    assert!(!j.prendre_manuel(&m));
    j.ouvrir(dir.clone());
    assert!(j.prendre_maintenant(&m));
    let tmp = dir.join("index.tmp");
    std::fs::create_dir(&tmp).unwrap();
    assert!(!j.prendre_manuel(&m));
    assert_eq!(j.points().len(), 1);
    j.proteger(0);
    assert!(j.prendre_erreur());
    assert!(!j.points()[0].protege);
    j.oublier(0);
    assert!(j.prendre_erreur());
    assert!(j.restaurer(0).is_some());
    std::fs::remove_dir(&tmp).unwrap();
    assert!(j.prendre_manuel(&m));
    j.ouvrir(dir.clone());
    assert_eq!(j.points().len(), 2);
    assert!(j.points()[1].protege);
    std::fs::write(dir.join("index.json"), b"[").unwrap();
    j.ouvrir(dir.clone());
    assert!(j.prendre_erreur());
    assert!(!j.prendre_manuel(&m));
    assert_eq!(std::fs::read(dir.join("index.json")).unwrap(), b"[");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn regression_instantanes_incompatibles_et_anciens() {
    use capybara::emulator::reprises::Journal;
    let dir = std::env::temp_dir().join(format!("capy-{:016x}", rand::random::<u64>()));
    let mut j = Journal::default();
    j.ouvrir(dir.clone());
    let path = dir.join("source.tamastate");
    let mut m = Machine::new();
    m.firmware_path = Some("neon.bin".into());
    m.empreinte = Some("neon-12345678".into());
    let mut etat = m.instantane();
    etat.periph.display.my_lab = true;
    etat.ecrire(&path).unwrap();
    assert_eq!(j.adopter(&path, &m), Err("save.incompatible"));
    m.restaurer(&etat);
    assert!(!m.periph.display.my_lab);
    etat.periph.display.my_lab = false;
    etat.empreinte = Some("neon-abcdefab".into());
    assert!(!etat.compatible(&m));
    etat.empreinte = Some("copie-12345678".into());
    etat.firmware = "copie.bin".into();
    etat.ecrire(&path).unwrap();
    assert_eq!(j.adopter(&path, &m), Ok(false));
    etat.empreinte = None;
    assert!(!etat.compatible(&m));
    etat.firmware = "neon.bin".into();
    etat.ecrire(&path).unwrap();
    assert_eq!(j.adopter(&path, &m), Ok(true));
    assert!(j.points().iter().all(|p| p.protege));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn regression_bonus_annule_sur_erreur_disque() {
    use capybara::emulator::compagnon::{enregistrer_modif_flash, ModifFlash};
    let dir = std::env::temp_dir().join(format!("capy-{:016x}", rand::random::<u64>()));
    let mut m = Machine::new();
    let chemin = dir.join("a.tamasave");
    m.ouvrir_sauvegarde(chemin.clone()).unwrap();
    let modif = ModifFlash {
        pages: vec![(4096, vec![7; 4096])],
    };
    let tmp = chemin.with_extension("tamasave.tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    let avant = m.bus.flash.read_u8(4096);
    assert!(enregistrer_modif_flash(&mut m, &modif).is_err());
    assert_eq!(m.bus.flash.read_u8(4096), avant);
    assert!(m.bus.flash.pages_salies.is_empty());
    assert!(!m.sauvegarde_a_ecrire());
    std::fs::remove_dir(&tmp).unwrap();
    enregistrer_modif_flash(&mut m, &modif).unwrap();
    assert_eq!(Sauvegarde::lire(&chemin).unwrap().pages[&1][0], 7);
    std::fs::remove_dir_all(dir).unwrap();
}
