use egui::Pos2;
use std::path::PathBuf;

fn config_path() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "Capybara")
        .map(|dirs| dirs.config_dir().join("window-position.json"))
}

pub fn load() -> Option<Pos2> {
    let contents = std::fs::read_to_string(config_path()?).ok()?;
    let position: [f32; 2] = serde_json::from_str(&contents).ok()?;

    if position.iter().all(|value| value.is_finite()) {
        Some(Pos2::new(position[0], position[1]))
    } else {
        None
    }
}

pub fn save(position: Pos2) {
    let Some(path) = config_path() else { return };
    let Some(parent) = path.parent() else { return };

    if std::fs::create_dir_all(parent).is_err() {
        return;
    }

    let contents = [position.x, position.y];
    let Ok(json) = serde_json::to_string(&contents) else {
        return;
    };

    let temporary = path.with_extension("tmp");

    if std::fs::write(&temporary, json).is_ok() {
        let _ = std::fs::rename(temporary, path);
    }
}

