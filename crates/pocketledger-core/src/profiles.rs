use crate::storage::save_json_atomic;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserProfile {
    pub id: u64,
    pub name: String,
    #[serde(default)]
    pub pin_hash: Option<String>,
    #[serde(default)]
    pub biometric_enabled: bool,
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
                pin_hash: None,
                biometric_enabled: false,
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
        self.profiles.push(UserProfile {
            id,
            name,
            pin_hash: None,
            biometric_enabled: false,
        });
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

    pub fn set_active_profile_pin(&mut self, raw_pin: &str) -> Result<(), String> {
        let pin = raw_pin.trim();
        if !(4..=6).contains(&pin.len()) || !pin.chars().all(|c| c.is_ascii_digit()) {
            return Err("PIN must be 4 to 6 digits.".to_string());
        }
        let active_id = self.active_profile_id;
        let hash = hash_pin(active_id, pin);
        let profile = self
            .profiles
            .iter_mut()
            .find(|p| p.id == active_id)
            .ok_or_else(|| "Active profile not found.".to_string())?;
        profile.pin_hash = Some(hash);
        Ok(())
    }

    pub fn clear_active_profile_pin(&mut self) {
        let active_id = self.active_profile_id;
        if let Some(profile) = self.profiles.iter_mut().find(|p| p.id == active_id) {
            profile.pin_hash = None;
            profile.biometric_enabled = false;
        }
    }

    pub fn set_active_profile_biometric(&mut self, enabled: bool) -> Result<(), String> {
        let active_id = self.active_profile_id;
        let profile = self
            .profiles
            .iter_mut()
            .find(|p| p.id == active_id)
            .ok_or_else(|| "Active profile not found.".to_string())?;
        if enabled && profile.pin_hash.is_none() {
            return Err("Set a profile PIN before enabling biometric unlock.".to_string());
        }
        profile.biometric_enabled = enabled;
        Ok(())
    }

    pub fn profile_biometric_enabled(&self, id: u64) -> bool {
        self.profiles
            .iter()
            .find(|p| p.id == id)
            .is_some_and(|p| p.pin_hash.is_some() && p.biometric_enabled)
    }

    pub fn profile_has_pin(&self, id: u64) -> bool {
        self.profiles
            .iter()
            .find(|p| p.id == id)
            .and_then(|p| p.pin_hash.as_ref())
            .is_some()
    }

    pub fn verify_profile_pin(&self, id: u64, raw_pin: &str) -> bool {
        let Some(expected) = self
            .profiles
            .iter()
            .find(|p| p.id == id)
            .and_then(|p| p.pin_hash.as_deref())
        else {
            return true;
        };
        hash_pin(id, raw_pin.trim()) == expected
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

/// Computes a lowercase hex-encoded SHA-256 digest without external crypto crates.
pub(crate) fn sha256_hex(input: &str) -> String {
    let digest = sha256(input.as_bytes());
    let mut hex = String::with_capacity(64);
    for byte in digest {
        hex.push_str(&format!("{byte:02x}"));
    }
    hex
}

/// Computes a salted SHA-256 hex digest for a profile PIN without external crypto crates.
fn hash_pin(profile_id: u64, pin: &str) -> String {
    sha256_hex(&format!("pocketledger:v1:{profile_id}:{pin}"))
}

fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
        0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = data.to_vec();
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (i, bytes) in chunk.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(*bytes);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}
