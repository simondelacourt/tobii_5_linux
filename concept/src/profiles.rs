use gtk::glib;
use std::path::Path;

pub const PRESETS: usize = 3;
const INVERT_KEYS: [&str; 2] = ["invert-yaw", "invert-pitch"];
const DEFAULT_INVERT: [bool; 2] = [true, true];
const KEYS: [&str; 5] = ["horizontal", "vertical", "dead-zone", "curve", "smoothing"];
pub const LIMITS: [(f64, f64); 5] = [(10., 100.), (10., 100.), (0., 30.), (0., 100.), (0., 100.)];

#[derive(Debug, PartialEq)]
pub struct Profile {
    pub name: String,
    pub invert: [bool; 2],
    pub values: [f64; 5],
}

pub struct Profiles {
    pub spatial: bool,
    pub roll: bool,
    pub items: Vec<Profile>,
    pub selected: usize,
}

impl Default for Profiles {
    fn default() -> Self {
        let items = [
            ("Default profile", [60., 50., 6., 50., 45.]),
            ("Gentle", [40., 35., 10., 75., 70.]),
            ("Responsive", [85., 72., 3., 20., 20.]),
        ]
        .map(|(name, values)| Profile {
            name: name.into(),
            invert: DEFAULT_INVERT,
            values,
        })
        .into();
        Self {
            items,
            selected: 0,
            spatial: false,
            roll: false,
        }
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
            let mut values = profiles.items[0].values;
            for (i, key) in KEYS.iter().enumerate() {
                if i >= 3 && !file.has_key(group, key)? {
                    continue;
                }
                let v = file.double(group, key)?;
                let (min, max) = LIMITS[i];
                let valid = min..=max;
                if !valid.contains(&v) {
                    return Err("Invalid slider value".into());
                }
                values[i] = v;
            }
            let mut invert = DEFAULT_INVERT;
            for (i, key) in INVERT_KEYS.iter().enumerate() {
                if file.has_key(group, key)? {
                    invert[i] = file.boolean(group, key)?;
                }
            }
            profiles.items.push(Profile {
                name,
                values,
                invert,
            });
        }
        if file.has_key("Settings", "spatial")? {
            profiles.spatial = file.boolean("Settings", "spatial")?;
        }
        if file.has_key("Settings", "roll")? {
            profiles.roll = file.boolean("Settings", "roll")?;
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
        file.set_boolean("Settings", "spatial", self.spatial);
        file.set_boolean("Settings", "roll", self.roll);
        file.set_string("Settings", "active", &self.items[self.selected].name);
        for (i, p) in self.items.iter().enumerate().skip(PRESETS) {
            let group = format!("Profile {i}");
            file.set_string(&group, "name", &p.name);
            for (key, value) in INVERT_KEYS.iter().zip(p.invert) {
                file.set_boolean(&group, key, value);
            }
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
                invert: DEFAULT_INVERT,
                values: profiles.items[0].values,
            });
        }
        assert!(!profiles.spatial);
        profiles.spatial = true;
        profiles.roll = true;
        profiles.selected = 4;
        profiles.items[4].values = [42., 80., 6., 0., 92.];
        profiles.items[4].invert = [false, true];
        profiles.save(&path).unwrap();
        let loaded = Profiles::load(&path).unwrap();
        assert!(loaded.spatial);
        assert!(loaded.roll);
        assert_eq!(loaded.selected, 4);
        assert_eq!(&loaded.items[3..], &profiles.items[3..]);
        assert_eq!(loaded.items[..3], Profiles::default().items[..]);
        assert!(loaded.validate("  my SEAT ").is_err());
        assert!(loaded.validate(" ").is_err());
        let old = std::fs::read_to_string(&path)
            .unwrap()
            .lines()
            .filter(|l| !l.starts_with("curve=") && !l.starts_with("smoothing="))
            .collect::<Vec<_>>()
            .join("\n");
        std::fs::write(&path, old).unwrap();
        let upgraded = Profiles::load(&path).unwrap();
        assert_eq!(upgraded.items[4].values, [42., 80., 6., 50., 45.]);
        assert_eq!(upgraded.items[4].invert, [false, true]);
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
}
