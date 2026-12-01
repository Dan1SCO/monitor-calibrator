//! Day and night profiles: each screen keeps a profile per time of day (`data/daynight.toml`) and one click switches.
//! The choices are kept in the screen's Profiles folder on the stick. The switch itself is a change like any other:
//! `writers::ProfileWriter` (key `profile_switch`) makes the slot's profile the screen's own and loads its curves, and
//! the engine checks it, reads it back and logs it.

use crate::{data::read_toml, naming::DisplayDirs, paths};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::PathBuf};

#[derive(Debug, Clone, Deserialize)]
pub struct Slot {
    pub id: String,
    pub label_key: String,
    pub targets: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    pub file: String,
    pub slot: Vec<Slot>,
}

pub fn config() -> Result<Config> {
    read_toml(&paths::data_dir().join("daynight.toml"))
}

/// Slot id to the profile's file name (in the screen's Profiles folder).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Choices(pub BTreeMap<String, String>);

impl Config {
    /// The slot a calibration for this target fills.
    pub fn slot_for(&self, target_key: &str) -> Option<&Slot> {
        self.slot
            .iter()
            .find(|s| s.targets.iter().any(|t| t == target_key))
    }

    fn file(&self, dirs: &DisplayDirs) -> PathBuf {
        dirs.profiles().join(&self.file)
    }

    pub fn load(&self, dirs: &DisplayDirs) -> Choices {
        fs::read_to_string(self.file(dirs))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    /// Remember a finished calibration for its slot (a later one for the same slot replaces the choice; the older
    /// profile file stays in the folder).
    pub fn assign(
        &self,
        dirs: &DisplayDirs,
        target_key: &str,
        profile: &str,
    ) -> Result<Option<String>> {
        let Some(slot) = self.slot_for(target_key) else {
            return Ok(None);
        };
        let mut c = self.load(dirs);
        c.0.insert(slot.id.clone(), profile.to_string());
        fs::create_dir_all(dirs.profiles())?;
        let f = self.file(dirs);
        fs::write(&f, serde_json::to_string_pretty(&c)?)
            .with_context(|| format!("cannot write {}", f.display()))?;
        Ok(Some(slot.id.clone()))
    }

    /// The stick copy of the profile a slot holds, when it has one and the file is there.
    pub fn profile_of(&self, dirs: &DisplayDirs, slot: &str) -> Option<PathBuf> {
        let name = self.load(dirs).0.get(slot)?.clone();
        let p = dirs.profiles().join(name);
        p.is_file().then_some(p)
    }
}
