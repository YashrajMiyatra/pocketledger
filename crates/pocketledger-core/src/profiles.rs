use crate::storage::save_json_atomic;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserProfile {
    pub id: u64,
    pub name: String,
}

/// Manages local user/workspace profiles (e.g. Personal, Business, Household).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileRegistry {
    pub active_profile_id: u64,
    pub profiles: Vec<UserProfile>,
    pub next_profile_id: u64,
}

impl Default for ProfileRegistry {
    fn default() -> Self {
        Self {
            active_profile_id: 1,
            profiles: vec![UserProfile {
                id: 1,
                name: "Personal".to_string(),
            }],
            next_profile_id: 2,
        }
    }
}

impl ProfileRegistry {
    pub fn registry_path(data_dir: &Path) -> PathBuf {
        data_dir.join("profiles.json")
    }

    pub fn load_or_init(data_dir: &Path) -> io::Result<Self> {
        let path = Self::registry_path(data_dir);
        if path.exists() {
            let content = fs::read_to_string(&path)?;
            let mut reg: Self = serde_json::from_str(&content)
                .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
            if reg.profiles.is_empty() {
                reg = Self::default();
            } else if !reg.profiles.iter().any(|p| p.id == reg.active_profile_id) {
                reg.active_profile_id = reg.profiles[0].id;
            }
            return Ok(reg);
        }

        let reg = Self::default();
        save_json_atomic(&path, &reg)?;
        Ok(reg)
    }

    pub fn save(&self, data_dir: &Path) -> io::Result<()> {
        save_json_atomic(&Self::registry_path(data_dir), self)
    }

    pub fn active_profile(&self) -> &UserProfile {
        self.profiles
            .iter()
            .find(|p| p.id == self.active_profile_id)
            .unwrap_or(&self.profiles[0])
    }

    /// Returns the ledger file path for a given profile ID, keeping `ledger.json` for profile 1.
    pub fn ledger_path_for(data_dir: &Path, profile_id: u64) -> PathBuf {
        if profile_id == 1 {
            data_dir.join("ledger.json")
        } else {
            data_dir.join(format!("ledger_profile_{profile_id}.json"))
        }
    }

    pub fn active_ledger_path(&self, data_dir: &Path) -> PathBuf {
        Self::ledger_path_for(data_dir, self.active_profile_id)
    }

    fn validate_profile_name(&self, raw_name: &str, ignore_id: Option<u64>) -> Result<String, String> {
        let trimmed = raw_name.trim();
        if trimmed.is_empty() {
            return Err("Profile name cannot be empty.".to_string());
        }
        if trimmed.chars().count() > 24 {
            return Err("Profile name must be 24 characters or fewer.".to_string());
        }
        let lower = trimmed.to_lowercase();
        if self
            .profiles
            .iter()
            .any(|p| Some(p.id) != ignore_id && p.name.to_lowercase() == lower)
        {
            return Err(format!("Profile '{trimmed}' already exists."));
        }
        Ok(trimmed.to_string())
    }

    pub fn add_profile(&mut self, raw_name: &str) -> Result<u64, String> {
        let name = self.validate_profile_name(raw_name, None)?;
        let id = self.next_profile_id;
        self.next_profile_id += 1;
        self.profiles.push(UserProfile { id, name });
        self.active_profile_id = id;
        Ok(id)
    }

    pub fn rename_active_profile(&mut self, raw_name: &str) -> Result<(), String> {
        let active_id = self.active_profile_id;
        let name = self.validate_profile_name(raw_name, Some(active_id))?;
        let profile = self
            .profiles
            .iter_mut()
            .find(|p| p.id == active_id)
            .ok_or_else(|| "Active profile not found.".to_string())?;
        profile.name = name;
        Ok(())
    }

    pub fn switch_profile(&mut self, id: u64) -> Result<(), String> {
        if !self.profiles.iter().any(|p| p.id == id) {
            return Err(format!("Profile #{id} does not exist."));
        }
        self.active_profile_id = id;
        Ok(())
    }

    pub fn delete_profile(&mut self, data_dir: &Path, id: u64) -> Result<(), String> {
        if self.profiles.len() <= 1 {
            return Err("At least one profile must remain.".to_string());
        }
        let pos = self
            .profiles
            .iter()
            .position(|p| p.id == id)
            .ok_or_else(|| format!("Profile #{id} does not exist."))?;
        self.profiles.remove(pos);
        if self.active_profile_id == id {
            self.active_profile_id = self.profiles[0].id;
        }
        let path = Self::ledger_path_for(data_dir, id);
        if path.exists() {
            let _ = fs::remove_file(path);
        }
        Ok(())
    }
}
