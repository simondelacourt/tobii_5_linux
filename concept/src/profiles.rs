use gtk::glib;
use std::path::Path;

pub const PRESETS: usize = 3;
const KEYS: [&str; 3] = ["horizontal", "vertical", "dead-zone"];

#[derive(Debug, PartialEq)]
pub struct Profile {
    pub name: String,
    pub values: [f64; 3],
}

pub struct Profiles {
    pub items: Vec<Profile>,
    pub selected: usize,
}

impl Default for Profiles {
    fn default() -> Self {
        let items = [
            ("Default profile", [60., 50., 6.]),
            ("Gentle", [40., 35., 10.]),
            ("Responsive", [85., 72., 3.]),
        ]
        .map(|(name, values)| Profile {
            name: name.into(),
            values,
        })
        .into();
        Self { items, selected: 0 }
    }
}

impl Profiles {
    pub fn path() -> std::path::PathBuf {
        glib::user_config_dir().join("head-tracking-concept/profiles.ini")
    }

    pub fn validate(&self, name: &str) -> Result<(), &'static str> {
        if name.trim().is_empty() {
            return Err("Enter a profile name.");
        }
        if self
            .items
            .iter()
            .any(|p| p.name.to_lowercase() == name.trim().to_lowercase())
        {
            return Err("That name is already in use.");
        }
        Ok(())
    }

    pub fn load(path: &Path) -> Result<Self, Box<dyn std::error::Error>> {
        let mut profiles = Self::default();
        if !path.try_exists()? {
            return Ok(profiles);
        }
        let file = glib::KeyFile::new();
        file.load_from_file(path, glib::KeyFileFlags::NONE)?;
        for group in file.groups().iter().filter(|s| s.as_str() != "Settings") {
            let group = group.as_str();
            let name = file.string(group, "name")?.to_string();
            profiles.validate(&name)?;
            let mut values = [0.; 3];
            for (i, key) in KEYS.iter().enumerate() {
                let v = file.double(group, key)?;
                let valid = if i == 2 { 0.0..=30. } else { 10.0..=100. };
                if !valid.contains(&v) {
                    return Err("Invalid slider value".into());
                }
                values[i] = v;
            }
            profiles.items.push(Profile { name, values });
        }
        let active = file.string("Settings", "active")?;
        profiles.selected = profiles
            .items
            .iter()
            .position(|p| p.name == active.as_str())
            .unwrap_or_default();
        Ok(profiles)
    }

    pub fn save(&self, path: &Path) -> Result<(), Box<dyn std::error::Error>> {
        let file = glib::KeyFile::new();
        file.set_string("Settings", "active", &self.items[self.selected].name);
        for (i, p) in self.items.iter().enumerate().skip(PRESETS) {
            let group = format!("Profile {i}");
            file.set_string(&group, "name", &p.name);
            for (key, value) in KEYS.iter().zip(p.values) {
                file.set_double(&group, key, value);
            }
        }
        std::fs::create_dir_all(path.parent().unwrap())?;
        file.save_to_file(path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn persist_custom_profiles_only() {
        let dir = std::env::temp_dir().join(format!("headtracking-{}", glib::uuid_string_random()));
        let path = dir.join("profiles.ini");
        let mut profiles = Profiles::load(&path).unwrap();
        profiles.items[0].values[1] = 80.;
        for name in ["Flight [A]", "My seat"] {
            profiles.items.push(Profile {
                name: name.into(),
                values: profiles.items[0].values,
            });
        }
        profiles.selected = 4;
        profiles.items[4].values[0] = 42.;
        profiles.save(&path).unwrap();
        let loaded = Profiles::load(&path).unwrap();
        assert_eq!(loaded.selected, 4);
        assert_eq!(&loaded.items[3..], &profiles.items[3..]);
        assert_eq!(loaded.items[..3], Profiles::default().items[..]);
        assert!(loaded.validate("  my SEAT ").is_err());
        assert!(loaded.validate(" ").is_err());
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
}
