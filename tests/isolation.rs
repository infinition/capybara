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
