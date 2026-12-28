use display_info::DisplayInfo;
use egui::Pos2;
use std::path::PathBuf;

fn config_path() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "Capybara")
        .map(|dirs| dirs.config_dir().join("window-position.json"))
}

pub fn load() -> Option<Pos2> {
    let contents = std::fs::read_to_string(config_path()?).ok()?;
    let coordinates: [f32; 2] = serde_json::from_str(&contents).ok()?;

    if !coordinates.iter().all(|value| value.is_finite()) {
        return None;
    }

    let position = Pos2::new(coordinates[0], coordinates[1]);

    if !is_visible_on_any_display(position) {
        return None;
    }

    return Some(position);
}

fn is_visible_on_any_display(position: Pos2) -> bool {
    let displays = match DisplayInfo::all() {
        Ok(displays) => displays,
        Err(_) => {
            // If display detection fails, let the operating system choose the initial position.
            return false;
        }
    };

    for display in displays {
        let left = display.x as f32;
        let top = display.y as f32;
        let right = left + display.width as f32;
        let bottom = top + display.height as f32;

        let x_is_inside = position.x >= left && position.x < right;
        let y_is_inside = position.y >= top && position.y < bottom;
        let position_is_inside = x_is_inside && y_is_inside;

        if position_is_inside {
            return true;
        }
    }

    return false;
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
