use crate::model::{
    default_category_budgets, today_iso_date, BudgetRule, Category, Currency, CustomCategory,
    LedgerSnapshot, Recurrence, SavingsGoal, Transaction, TransactionKind,
};
use crate::profiles::{sha256_hex, ProfileRegistry, UserProfile};
use crate::storage::{load_or_seed, seed_demo_snapshot};
use rusqlite::{params, Connection, OptionalExtension};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemeMode {
    #[default]
    System = 0,
    Light = 1,
    Dark = 2,
}

impl ThemeMode {
    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => Self::Light,
            2 => Self::Dark,
            _ => Self::System,
        }
    }

    pub fn from_code(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "light" => Self::Light,
            "dark" => Self::Dark,
            _ => Self::System,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::System => "Auto",
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }

    pub fn index(self) -> i32 {
        self as i32
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ActivitySort {
    #[default]
    Newest = 0,
    Highest = 1,
    Oldest = 2,
}

impl ActivitySort {
    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => Self::Highest,
            2 => Self::Oldest,
            _ => Self::Newest,
        }
    }

    pub fn from_code(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "highest" => Self::Highest,
            "oldest" => Self::Oldest,
            _ => Self::Newest,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::Newest => "newest",
            Self::Highest => "highest",
            Self::Oldest => "oldest",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Newest => "Newest",
            Self::Highest => "Highest",
            Self::Oldest => "Oldest",
        }
    }

    pub fn index(self) -> i32 {
        self as i32
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountRecord {
    pub id: u64,
    pub name: String,
    pub email: String,
    pub provider: String,
    pub google_sub: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GoogleAuthConfig {
    pub client_id: String,
    pub redirect_uri: String,
}

impl GoogleAuthConfig {
    pub fn from_env() -> Self {
        Self {
            client_id: std::env::var("POCKETLEDGER_GOOGLE_CLIENT_ID").unwrap_or_default(),
            redirect_uri: std::env::var("POCKETLEDGER_GOOGLE_REDIRECT_URI")
                .unwrap_or_else(|_| "com.pocketledger.app://auth/callback".to_string()),
        }
    }

    pub fn is_configured(&self) -> bool {
        !self.client_id.trim().is_empty()
    }
}

/// Unified embedded SQLite store replacing standalone JSON ledger files while preserving
/// automatic one-time migration from existing `profiles.json` and `ledger*.json` files.
pub struct PocketDb {
    path: PathBuf,
    conn: Connection,
}

fn to_io_err(err: impl std::fmt::Display) -> io::Error {
    io::Error::other(err.to_string())
}

fn hash_password(email: &str, password: &str) -> String {
    sha256_hex(&format!("pocketledger:auth:v1:{}:{password}", email.trim().to_lowercase()))
}

fn validate_email(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim().to_lowercase();
    let Some((local, domain)) = trimmed.split_once('@') else {
        return Err("Enter a valid email address.".to_string());
    };
    if local.is_empty() || !domain.contains('.') || domain.starts_with('.') || domain.ends_with('.')
    {
        return Err("Enter a valid email address.".to_string());
    }
    Ok(trimmed)
}

fn category_from_code(label: &str) -> Category {
    Category::ALL
        .iter()
        .copied()
        .find(|c| c.label().eq_ignore_ascii_case(label.trim()))
        .unwrap_or(Category::Other)
}

fn currency_from_code(code: &str) -> Currency {
    Currency::ALL
        .iter()
        .copied()
        .find(|c| c.code().eq_ignore_ascii_case(code.trim()))
        .unwrap_or(Currency::Usd)
}

fn kind_to_str(kind: TransactionKind) -> &'static str {
    match kind {
        TransactionKind::Expense => "Expense",
        TransactionKind::Income => "Income",
    }
}

fn kind_from_str(s: &str) -> TransactionKind {
    if s.eq_ignore_ascii_case("Income") {
        TransactionKind::Income
    } else {
        TransactionKind::Expense
    }
}

fn recurrence_to_str(rec: Recurrence) -> &'static str {
    match rec {
        Recurrence::None => "None",
        Recurrence::Weekly => "Weekly",
        Recurrence::Monthly => "Monthly",
    }
}

fn recurrence_from_str(s: &str) -> Recurrence {
    if s.eq_ignore_ascii_case("Weekly") {
        Recurrence::Weekly
    } else if s.eq_ignore_ascii_case("Monthly") {
        Recurrence::Monthly
    } else {
        Recurrence::None
    }
}

impl PocketDb {
    pub fn db_path(data_dir: &Path) -> PathBuf {
        data_dir.join("pocketledger.db")
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn open_or_migrate(data_dir: &Path) -> io::Result<Self> {
        fs::create_dir_all(data_dir)?;
        let path = Self::db_path(data_dir);
        let conn = Connection::open(&path).map_err(to_io_err)?;
        conn.execute_batch(
            "
            PRAGMA foreign_keys = ON;
            CREATE TABLE IF NOT EXISTS meta (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS accounts (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                email TEXT NOT NULL UNIQUE,
                password_hash TEXT NOT NULL,
                provider TEXT NOT NULL,
                google_sub TEXT,
                created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS profiles (
                id INTEGER PRIMARY KEY,
                name TEXT NOT NULL,
                pin_hash TEXT,
                biometric_enabled INTEGER NOT NULL DEFAULT 0,
                currency_code TEXT NOT NULL DEFAULT 'USD',
                overall_budget_minor INTEGER NOT NULL DEFAULT 250000,
                next_tx_id INTEGER NOT NULL DEFAULT 1,
                next_goal_id INTEGER NOT NULL DEFAULT 1
            );
            CREATE TABLE IF NOT EXISTS transactions (
                id INTEGER NOT NULL,
                profile_id INTEGER NOT NULL,
                title TEXT NOT NULL,
                amount_minor INTEGER NOT NULL,
                kind TEXT NOT NULL,
                category TEXT NOT NULL,
                date TEXT NOT NULL,
                note TEXT NOT NULL,
                recurrence TEXT NOT NULL,
                next_due_date TEXT,
                PRIMARY KEY (profile_id, id),
                FOREIGN KEY (profile_id) REFERENCES profiles(id) ON DELETE CASCADE
            );
            CREATE TABLE IF NOT EXISTS category_budgets (
                profile_id INTEGER NOT NULL,
                category TEXT NOT NULL,
                monthly_limit_minor INTEGER NOT NULL,
                PRIMARY KEY (profile_id, category),
                FOREIGN KEY (profile_id) REFERENCES profiles(id) ON DELETE CASCADE
            );
            CREATE TABLE IF NOT EXISTS savings_goals (
                id INTEGER NOT NULL,
                profile_id INTEGER NOT NULL,
                name TEXT NOT NULL,
                target_minor INTEGER NOT NULL,
                saved_minor INTEGER NOT NULL,
                target_date TEXT NOT NULL,
                PRIMARY KEY (profile_id, id),
                FOREIGN KEY (profile_id) REFERENCES profiles(id) ON DELETE CASCADE
            );
            CREATE TABLE IF NOT EXISTS custom_categories (
                id INTEGER NOT NULL,
                profile_id INTEGER NOT NULL,
                name TEXT NOT NULL,
                short_tag TEXT NOT NULL,
                color_r INTEGER NOT NULL,
                color_g INTEGER NOT NULL,
                color_b INTEGER NOT NULL,
                is_income INTEGER NOT NULL DEFAULT 0,
                PRIMARY KEY (profile_id, id),
                FOREIGN KEY (profile_id) REFERENCES profiles(id) ON DELETE CASCADE
            );
            ",
        )
        .map_err(to_io_err)?;

        let mut db = Self { path, conn };
        db.ensure_column("profiles", "next_category_id", "INTEGER NOT NULL DEFAULT 1")?;
        db.ensure_column("transactions", "custom_category", "TEXT")?;
        db.ensure_column("category_budgets", "custom_category", "TEXT")?;
        let profile_count: i64 = db
            .conn
            .query_row("SELECT COUNT(*) FROM profiles", [], |r| r.get(0))
            .map_err(to_io_err)?;

        if profile_count == 0 {
            db.migrate_legacy_json_or_seed(data_dir)?;
        }
        Ok(db)
    }

    fn migrate_legacy_json_or_seed(&mut self, data_dir: &Path) -> io::Result<()> {
        let profiles_json = ProfileRegistry::registry_path(data_dir);
        let legacy_ledger = data_dir.join("ledger.json");

        if profiles_json.exists() {
            let reg = ProfileRegistry::load_or_init(data_dir)?;
            self.set_meta("active_profile_id", &reg.active_profile_id.to_string())?;
            self.set_meta("next_profile_id", &reg.next_profile_id.to_string())?;
            for profile in &reg.profiles {
                let p_path = ProfileRegistry::ledger_path_for(data_dir, profile.id);
                let snapshot = if p_path.exists() {
                    load_or_seed(&p_path)?
                } else {
                    seed_demo_snapshot()
                };
                self.upsert_profile_with_snapshot(profile, &snapshot)?;
            }
            return Ok(());
        }

        let reg = ProfileRegistry::default();
        let snapshot = if legacy_ledger.exists() {
            load_or_seed(&legacy_ledger)?
        } else {
            seed_demo_snapshot()
        };
        self.set_meta("active_profile_id", &reg.active_profile_id.to_string())?;
        self.set_meta("next_profile_id", &reg.next_profile_id.to_string())?;
        self.upsert_profile_with_snapshot(&reg.profiles[0], &snapshot)?;
        Ok(())
    }

    fn ensure_column(&self, table: &str, column: &str, definition: &str) -> io::Result<()> {
        let mut stmt = self
            .conn
            .prepare(&format!("PRAGMA table_info({table})"))
            .map_err(to_io_err)?;
        let cols: Vec<String> = stmt
            .query_map([], |row| row.get::<_, String>(1))
            .map_err(to_io_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(to_io_err)?;
        if !cols.iter().any(|c| c == column) {
            self.conn
                .execute(
                    &format!("ALTER TABLE {table} ADD COLUMN {column} {definition}"),
                    [],
                )
                .map_err(to_io_err)?;
        }
        Ok(())
    }

    fn set_meta(&self, key: &str, value: &str) -> io::Result<()> {
        self.conn
            .execute(
                "INSERT INTO meta (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )
            .map_err(to_io_err)?;
        Ok(())
    }

    fn get_meta(&self, key: &str) -> io::Result<Option<String>> {
        self.conn
            .query_row(
                "SELECT value FROM meta WHERE key = ?1",
                params![key],
                |r| r.get(0),
            )
            .optional()
            .map_err(to_io_err)
    }

    fn delete_meta(&self, key: &str) -> io::Result<()> {
        self.conn
            .execute("DELETE FROM meta WHERE key = ?1", params![key])
            .map_err(to_io_err)?;
        Ok(())
    }

    fn upsert_profile_with_snapshot(
        &mut self,
        profile: &UserProfile,
        snapshot: &LedgerSnapshot,
    ) -> io::Result<()> {
        let tx = self.conn.transaction().map_err(to_io_err)?;
        tx.execute(
            "INSERT INTO profiles (id, name, pin_hash, biometric_enabled, currency_code, overall_budget_minor, next_tx_id, next_goal_id, next_category_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(id) DO UPDATE SET
               name = excluded.name,
               pin_hash = excluded.pin_hash,
               biometric_enabled = excluded.biometric_enabled,
               currency_code = excluded.currency_code,
               overall_budget_minor = excluded.overall_budget_minor,
               next_tx_id = excluded.next_tx_id,
               next_goal_id = excluded.next_goal_id,
               next_category_id = excluded.next_category_id",
            params![
                profile.id as i64,
                profile.name,
                profile.pin_hash,
                i64::from(profile.biometric_enabled),
                snapshot.currency.code(),
                snapshot.overall_monthly_budget_minor,
                snapshot.next_id as i64,
                snapshot.next_goal_id as i64,
                snapshot.next_category_id as i64,
            ],
        )
        .map_err(to_io_err)?;

        Self::write_snapshot_rows(&tx, profile.id, snapshot)?;
        tx.commit().map_err(to_io_err)?;
        Ok(())
    }

    fn write_snapshot_rows(
        tx: &rusqlite::Transaction<'_>,
        profile_id: u64,
        snapshot: &LedgerSnapshot,
    ) -> io::Result<()> {
        let pid = profile_id as i64;
        tx.execute("DELETE FROM transactions WHERE profile_id = ?1", params![pid])
            .map_err(to_io_err)?;
        for entry in &snapshot.transactions {
            tx.execute(
                "INSERT INTO transactions (id, profile_id, title, amount_minor, kind, category, custom_category, date, note, recurrence, next_due_date)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    entry.id as i64,
                    pid,
                    entry.title,
                    entry.amount_minor,
                    kind_to_str(entry.kind),
                    entry.category.label(),
                    entry.custom_category,
                    entry.date,
                    entry.note,
                    recurrence_to_str(entry.recurrence),
                    entry.next_due_date,
                ],
            )
            .map_err(to_io_err)?;
        }

        tx.execute(
            "DELETE FROM category_budgets WHERE profile_id = ?1",
            params![pid],
        )
        .map_err(to_io_err)?;
        for rule in &snapshot.category_budgets {
            tx.execute(
                "INSERT INTO category_budgets (profile_id, category, custom_category, monthly_limit_minor)
                 VALUES (?1, ?2, ?3, ?4)",
                params![
                    pid,
                    rule.key_label(),
                    rule.custom_category,
                    rule.monthly_limit_minor
                ],
            )
            .map_err(to_io_err)?;
        }

        tx.execute("DELETE FROM savings_goals WHERE profile_id = ?1", params![pid])
            .map_err(to_io_err)?;
        for goal in &snapshot.savings_goals {
            tx.execute(
                "INSERT INTO savings_goals (id, profile_id, name, target_minor, saved_minor, target_date)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    goal.id as i64,
                    pid,
                    goal.name,
                    goal.target_minor,
                    goal.saved_minor,
                    goal.target_date,
                ],
            )
            .map_err(to_io_err)?;
        }

        tx.execute(
            "DELETE FROM custom_categories WHERE profile_id = ?1",
            params![pid],
        )
        .map_err(to_io_err)?;
        for cat in &snapshot.custom_categories {
            tx.execute(
                "INSERT INTO custom_categories (id, profile_id, name, short_tag, color_r, color_g, color_b, is_income)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    cat.id as i64,
                    pid,
                    cat.name,
                    cat.short_tag,
                    i64::from(cat.color_rgb.0),
                    i64::from(cat.color_rgb.1),
                    i64::from(cat.color_rgb.2),
                    i64::from(cat.is_income),
                ],
            )
            .map_err(to_io_err)?;
        }
        Ok(())
    }

    pub fn load_profiles(&self) -> io::Result<ProfileRegistry> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, name, pin_hash, biometric_enabled FROM profiles ORDER BY id ASC")
            .map_err(to_io_err)?;
        let rows = stmt
            .query_map([], |row| {
                let id_raw: i64 = row.get(0)?;
                let bio_raw: i64 = row.get(3)?;
                Ok(UserProfile {
                    id: id_raw.max(1) as u64,
                    name: row.get(1)?,
                    pin_hash: row.get(2)?,
                    biometric_enabled: bio_raw != 0,
                })
            })
            .map_err(to_io_err)?;

        let mut profiles = Vec::new();
        for row in rows {
            profiles.push(row.map_err(to_io_err)?);
        }
        if profiles.is_empty() {
            return Ok(ProfileRegistry::default());
        }

        let active_id = self
            .get_meta("active_profile_id")?
            .and_then(|s| s.parse::<u64>().ok())
            .filter(|id| profiles.iter().any(|p| p.id == *id))
            .unwrap_or(profiles[0].id);

        let max_id = profiles.iter().map(|p| p.id).max().unwrap_or(1);
        let next_profile_id = self
            .get_meta("next_profile_id")?
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(max_id + 1)
            .max(max_id + 1);

        Ok(ProfileRegistry {
            active_profile_id: active_id,
            profiles,
            next_profile_id,
        })
    }

    pub fn save_profiles(&mut self, reg: &ProfileRegistry) -> io::Result<()> {
        self.set_meta("active_profile_id", &reg.active_profile_id.to_string())?;
        self.set_meta("next_profile_id", &reg.next_profile_id.to_string())?;

        let existing = self.load_profiles()?;
        let tx = self.conn.transaction().map_err(to_io_err)?;

        for old in &existing.profiles {
            if !reg.profiles.iter().any(|p| p.id == old.id) {
                tx.execute("DELETE FROM profiles WHERE id = ?1", params![old.id as i64])
                    .map_err(to_io_err)?;
            }
        }

        for profile in &reg.profiles {
            let exists_in_db: bool = tx
                .query_row(
                    "SELECT COUNT(*) FROM profiles WHERE id = ?1",
                    params![profile.id as i64],
                    |r| r.get::<_, i64>(0),
                )
                .map_err(to_io_err)?
                > 0;

            if exists_in_db {
                tx.execute(
                    "UPDATE profiles SET name = ?1, pin_hash = ?2, biometric_enabled = ?3 WHERE id = ?4",
                    params![
                        profile.name,
                        profile.pin_hash,
                        i64::from(profile.biometric_enabled),
                        profile.id as i64,
                    ],
                )
                .map_err(to_io_err)?;
            } else {
                let seeded = seed_demo_snapshot();
                tx.execute(
                    "INSERT INTO profiles (id, name, pin_hash, biometric_enabled, currency_code, overall_budget_minor, next_tx_id, next_goal_id, next_category_id)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                    params![
                        profile.id as i64,
                        profile.name,
                        profile.pin_hash,
                        i64::from(profile.biometric_enabled),
                        seeded.currency.code(),
                        seeded.overall_monthly_budget_minor,
                        seeded.next_id as i64,
                        seeded.next_goal_id as i64,
                        seeded.next_category_id as i64,
                    ],
                )
                .map_err(to_io_err)?;
                Self::write_snapshot_rows(&tx, profile.id, &seeded)?;
            }
        }
        tx.commit().map_err(to_io_err)?;
        Ok(())
    }

    pub fn load_ledger(&mut self, profile_id: u64) -> io::Result<LedgerSnapshot> {
        let pid = profile_id as i64;
        let meta: Option<(String, i64, i64, i64, i64)> = self
            .conn
            .query_row(
                "SELECT currency_code, overall_budget_minor, next_tx_id, next_goal_id, next_category_id
                 FROM profiles WHERE id = ?1",
                params![pid],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .optional()
            .map_err(to_io_err)?;

        let Some((currency_code, overall_budget_minor, next_tx_id, next_goal_id, next_category_id)) = meta else {
            let seeded = seed_demo_snapshot();
            let fallback = UserProfile {
                id: profile_id,
                name: format!("Profile {profile_id}"),
                pin_hash: None,
                biometric_enabled: false,
            };
            self.upsert_profile_with_snapshot(&fallback, &seeded)?;
            return Ok(seeded);
        };

        let mut tx_stmt = self
            .conn
            .prepare(
                "SELECT id, title, amount_minor, kind, category, custom_category, date, note, recurrence, next_due_date
                 FROM transactions WHERE profile_id = ?1 ORDER BY date DESC, id DESC",
            )
            .map_err(to_io_err)?;
        let tx_rows = tx_stmt
            .query_map(params![pid], |row| {
                let id_raw: i64 = row.get(0)?;
                let kind_s: String = row.get(3)?;
                let cat_s: String = row.get(4)?;
                let custom_cat: Option<String> = row.get(5)?;
                let rec_s: String = row.get(8)?;
                Ok(Transaction {
                    id: id_raw.max(1) as u64,
                    title: row.get(1)?,
                    amount_minor: row.get(2)?,
                    kind: kind_from_str(&kind_s),
                    category: category_from_code(&cat_s),
                    custom_category: custom_cat,
                    date: row.get(6)?,
                    note: row.get(7)?,
                    recurrence: recurrence_from_str(&rec_s),
                    next_due_date: row.get(9)?,
                })
            })
            .map_err(to_io_err)?;
        let mut transactions = Vec::new();
        for row in tx_rows {
            transactions.push(row.map_err(to_io_err)?);
        }

        let mut b_stmt = self
            .conn
            .prepare(
                "SELECT category, custom_category, monthly_limit_minor FROM category_budgets WHERE profile_id = ?1",
            )
            .map_err(to_io_err)?;
        let b_rows = b_stmt
            .query_map(params![pid], |row| {
                let cat_s: String = row.get(0)?;
                let custom_cat: Option<String> = row.get(1)?;
                Ok(BudgetRule {
                    category: category_from_code(&cat_s),
                    custom_category: custom_cat,
                    monthly_limit_minor: row.get(2)?,
                })
            })
            .map_err(to_io_err)?;
        let mut category_budgets = Vec::new();
        for row in b_rows {
            category_budgets.push(row.map_err(to_io_err)?);
        }
        if category_budgets.is_empty() {
            category_budgets = default_category_budgets();
        }

        let mut g_stmt = self
            .conn
            .prepare(
                "SELECT id, name, target_minor, saved_minor, target_date
                 FROM savings_goals WHERE profile_id = ?1 ORDER BY id ASC",
            )
            .map_err(to_io_err)?;
        let g_rows = g_stmt
            .query_map(params![pid], |row| {
                let id_raw: i64 = row.get(0)?;
                Ok(SavingsGoal {
                    id: id_raw.max(1) as u64,
                    name: row.get(1)?,
                    target_minor: row.get(2)?,
                    saved_minor: row.get(3)?,
                    target_date: row.get(4)?,
                })
            })
            .map_err(to_io_err)?;
        let mut savings_goals = Vec::new();
        for row in g_rows {
            savings_goals.push(row.map_err(to_io_err)?);
        }

        let mut c_stmt = self
            .conn
            .prepare(
                "SELECT id, name, short_tag, color_r, color_g, color_b, is_income
                 FROM custom_categories WHERE profile_id = ?1 ORDER BY id ASC",
            )
            .map_err(to_io_err)?;
        let c_rows = c_stmt
            .query_map(params![pid], |row| {
                let id_raw: i64 = row.get(0)?;
                let r: i64 = row.get(3)?;
                let g: i64 = row.get(4)?;
                let b: i64 = row.get(5)?;
                let inc: i64 = row.get(6)?;
                Ok(CustomCategory {
                    id: id_raw.max(1) as u64,
                    name: row.get(1)?,
                    short_tag: row.get(2)?,
                    color_rgb: (r as u8, g as u8, b as u8),
                    is_income: inc != 0,
                })
            })
            .map_err(to_io_err)?;
        let mut custom_categories = Vec::new();
        for row in c_rows {
            custom_categories.push(row.map_err(to_io_err)?);
        }

        let mut snapshot = LedgerSnapshot {
            currency: currency_from_code(&currency_code),
            overall_monthly_budget_minor: overall_budget_minor,
            transactions,
            category_budgets,
            next_id: next_tx_id.max(1) as u64,
            savings_goals,
            next_goal_id: next_goal_id.max(1) as u64,
            custom_categories,
            next_category_id: next_category_id.max(1) as u64,
        };
        snapshot.sort_transactions_desc();
        Ok(snapshot)
    }

    pub fn save_ledger(&mut self, profile_id: u64, snapshot: &LedgerSnapshot) -> io::Result<()> {
        let tx = self.conn.transaction().map_err(to_io_err)?;
        tx.execute(
            "UPDATE profiles
             SET currency_code = ?1, overall_budget_minor = ?2, next_tx_id = ?3, next_goal_id = ?4, next_category_id = ?5
             WHERE id = ?6",
            params![
                snapshot.currency.code(),
                snapshot.overall_monthly_budget_minor,
                snapshot.next_id as i64,
                snapshot.next_goal_id as i64,
                snapshot.next_category_id as i64,
                profile_id as i64,
            ],
        )
        .map_err(to_io_err)?;
        Self::write_snapshot_rows(&tx, profile_id, snapshot)?;
        tx.commit().map_err(to_io_err)?;
        Ok(())
    }

    pub fn active_account(&self) -> io::Result<Option<AccountRecord>> {
        let Some(raw_id) = self.get_meta("active_account_id")? else {
            return Ok(None);
        };
        let Ok(id) = raw_id.parse::<i64>() else {
            return Ok(None);
        };
        self.conn
            .query_row(
                "SELECT id, name, email, provider, google_sub, created_at FROM accounts WHERE id = ?1",
                params![id],
                |r| {
                    let id_raw: i64 = r.get(0)?;
                    Ok(AccountRecord {
                        id: id_raw.max(1) as u64,
                        name: r.get(1)?,
                        email: r.get(2)?,
                        provider: r.get(3)?,
                        google_sub: r.get(4)?,
                        created_at: r.get(5)?,
                    })
                },
            )
            .optional()
            .map_err(to_io_err)
    }

    pub fn sign_up_email(
        &self,
        raw_name: &str,
        raw_email: &str,
        password: &str,
    ) -> Result<AccountRecord, String> {
        let name = raw_name.trim();
        if name.is_empty() {
            return Err("Full name cannot be empty.".to_string());
        }
        let email = validate_email(raw_email)?;
        if password.trim().len() < 6 {
            return Err("Password must be at least 6 characters.".to_string());
        }

        let exists: i64 = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM accounts WHERE email = ?1",
                params![email],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        if exists > 0 {
            return Err("An account with this email already exists. Try Sign In.".to_string());
        }

        let pw_hash = hash_password(&email, password);
        let created_at = today_iso_date();
        self.conn
            .execute(
                "INSERT INTO accounts (name, email, password_hash, provider, google_sub, created_at)
                 VALUES (?1, ?2, ?3, 'email', NULL, ?4)",
                params![name, email, pw_hash, created_at],
            )
            .map_err(|e| e.to_string())?;

        let id = self.conn.last_insert_rowid().max(1) as u64;
        self.set_meta("active_account_id", &id.to_string())
            .map_err(|e| e.to_string())?;

        Ok(AccountRecord {
            id,
            name: name.to_string(),
            email,
            provider: "email".to_string(),
            google_sub: None,
            created_at,
        })
    }

    pub fn sign_in_email(&self, raw_email: &str, password: &str) -> Result<AccountRecord, String> {
        let email = validate_email(raw_email)?;
        if password.is_empty() {
            return Err("Enter your password.".to_string());
        }
        let row: Option<(i64, String, String, String, Option<String>, String)> = self
            .conn
            .query_row(
                "SELECT id, name, password_hash, provider, google_sub, created_at
                 FROM accounts WHERE email = ?1",
                params![email],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
            )
            .optional()
            .map_err(|e| e.to_string())?;

        let Some((id_raw, name, expected_hash, provider, google_sub, created_at)) = row else {
            return Err("Invalid email or password.".to_string());
        };
        if provider == "google" && expected_hash.is_empty() {
            return Err("This email uses Google Sign-In.".to_string());
        }
        if hash_password(&email, password) != expected_hash {
            return Err("Invalid email or password.".to_string());
        }

        let id = id_raw.max(1) as u64;
        self.set_meta("active_account_id", &id.to_string())
            .map_err(|e| e.to_string())?;

        Ok(AccountRecord {
            id,
            name,
            email,
            provider,
            google_sub,
            created_at,
        })
    }

    /// Upserts an authenticated Google account profile once an OAuth token/profile is returned.
    pub fn sign_in_google_profile(
        &self,
        raw_name: &str,
        raw_email: &str,
        google_sub: &str,
    ) -> Result<AccountRecord, String> {
        let email = validate_email(raw_email)?;
        let name = if raw_name.trim().is_empty() {
            email.split('@').next().unwrap_or("Google User").to_string()
        } else {
            raw_name.trim().to_string()
        };
        let sub = google_sub.trim();
        if sub.is_empty() {
            return Err("Missing Google account subject ID.".to_string());
        }

        let existing: Option<(i64, String)> = self
            .conn
            .query_row(
                "SELECT id, created_at FROM accounts WHERE email = ?1",
                params![email],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(|e| e.to_string())?;

        let (id, created_at) = if let Some((eid, created)) = existing {
            self.conn
                .execute(
                    "UPDATE accounts SET name = ?1, provider = 'google', google_sub = ?2 WHERE id = ?3",
                    params![name, sub, eid],
                )
                .map_err(|e| e.to_string())?;
            (eid.max(1) as u64, created)
        } else {
            let created = today_iso_date();
            self.conn
                .execute(
                    "INSERT INTO accounts (name, email, password_hash, provider, google_sub, created_at)
                     VALUES (?1, ?2, '', 'google', ?3, ?4)",
                    params![name, email, sub, created],
                )
                .map_err(|e| e.to_string())?;
            (self.conn.last_insert_rowid().max(1) as u64, created)
        };

        self.set_meta("active_account_id", &id.to_string())
            .map_err(|e| e.to_string())?;

        Ok(AccountRecord {
            id,
            name,
            email,
            provider: "google".to_string(),
            google_sub: Some(sub.to_string()),
            created_at,
        })
    }

    pub fn sign_out(&self) -> io::Result<()> {
        self.delete_meta("active_account_id")
    }

    pub fn theme_mode(&self) -> io::Result<ThemeMode> {
        let raw = self.get_meta("theme_mode")?;
        Ok(raw
            .as_deref()
            .map(ThemeMode::from_code)
            .unwrap_or(ThemeMode::System))
    }

    pub fn set_theme_mode(&self, mode: ThemeMode) -> io::Result<()> {
        self.set_meta("theme_mode", mode.code())
    }

    pub fn hide_balances(&self) -> io::Result<bool> {
        Ok(self.get_meta("hide_balances")?.as_deref() == Some("1"))
    }

    pub fn set_hide_balances(&self, hidden: bool) -> io::Result<()> {
        self.set_meta("hide_balances", if hidden { "1" } else { "0" })
    }

    pub fn compact_mode(&self) -> io::Result<bool> {
        Ok(self.get_meta("compact_mode")?.as_deref() == Some("1"))
    }

    pub fn set_compact_mode(&self, compact: bool) -> io::Result<()> {
        self.set_meta("compact_mode", if compact { "1" } else { "0" })
    }

    pub fn show_overview_charts(&self) -> io::Result<bool> {
        Ok(self.get_meta("show_overview_charts")?.as_deref() != Some("0"))
    }

    pub fn set_show_overview_charts(&self, show: bool) -> io::Result<()> {
        self.set_meta("show_overview_charts", if show { "1" } else { "0" })
    }

    pub fn activity_sort(&self) -> io::Result<ActivitySort> {
        let raw = self.get_meta("activity_sort")?;
        Ok(raw
            .as_deref()
            .map(ActivitySort::from_code)
            .unwrap_or(ActivitySort::Newest))
    }

    pub fn set_activity_sort(&self, sort: ActivitySort) -> io::Result<()> {
        self.set_meta("activity_sort", sort.code())
    }

    pub fn stats_summary(&self) -> io::Result<(usize, usize)> {
        let accounts: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM accounts", [], |r| r.get(0))
            .map_err(to_io_err)?;
        let tx_count: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM transactions", [], |r| r.get(0))
            .map_err(to_io_err)?;
        Ok((accounts.max(0) as usize, tx_count.max(0) as usize))
    }
}
