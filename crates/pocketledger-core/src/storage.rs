use crate::model::{
    default_category_budgets, Category, Currency, LedgerSnapshot, Recurrence, Transaction,
    TransactionKind,
};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Loads an existing ledger JSON file or seeds a realistic initial ledger on first launch.
pub fn load_or_seed(path: &Path) -> io::Result<LedgerSnapshot> {
    if path.exists() {
        let content = fs::read_to_string(path)?;
        let mut snapshot: LedgerSnapshot = serde_json::from_str(&content)
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
        snapshot.sort_transactions_desc();
        return Ok(snapshot);
    }

    let seeded = seed_demo_snapshot();
    save_atomic(path, &seeded)?;
    Ok(seeded)
}

/// Atomically writes any serializable JSON payload to disk via a sibling temp file + rename.
pub fn save_json_atomic<T: serde::Serialize>(path: &Path, value: &T) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp_path = temp_sibling(path);
    let json = serde_json::to_string_pretty(value)
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
    fs::write(&tmp_path, json)?;
    fs::rename(&tmp_path, path)?;
    Ok(())
}

/// Atomically writes the ledger JSON to disk via a sibling temp file + rename.
pub fn save_atomic(path: &Path, snapshot: &LedgerSnapshot) -> io::Result<()> {
    save_json_atomic(path, snapshot)
}

fn temp_sibling(path: &Path) -> PathBuf {
    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("ledger.json");
    path.with_file_name(format!(".{file_name}.tmp"))
}

/// Exports the provided transactions as RFC-4180 compatible CSV.
pub fn export_csv(path: &Path, snapshot: &LedgerSnapshot) -> io::Result<usize> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut out = String::from("id,date,kind,category,title,amount,currency,note\n");
    for tx in &snapshot.transactions {
        let kind = match tx.kind {
            TransactionKind::Expense => "Expense",
            TransactionKind::Income => "Income",
        };
        let amount = snapshot.currency.format_editable_minor(tx.amount_minor);
        out.push_str(&format!(
            "{},{},{},{},{},{},{},{}\n",
            tx.id,
            csv_escape(&tx.date),
            kind,
            csv_escape(tx.category.label()),
            csv_escape(&tx.title),
            amount,
            snapshot.currency.code(),
            csv_escape(&tx.note),
        ));
    }
    let tmp_path = temp_sibling(path);
    fs::write(&tmp_path, out)?;
    fs::rename(&tmp_path, path)?;
    Ok(snapshot.transactions.len())
}

fn csv_escape(field: &str) -> String {
    if field.contains([',', '"', '\n', '\r']) {
        let escaped = field.replace('"', "\"\"");
        format!("\"{escaped}\"")
    } else {
        field.to_string()
    }
}

/// Builds a fresh demo ledger so first-time users can immediately explore analytics and budgets.
pub fn seed_demo_snapshot() -> LedgerSnapshot {
    let mut snapshot = LedgerSnapshot {
        currency: Currency::Usd,
        overall_monthly_budget_minor: 260_000,
        transactions: vec![
            Transaction {
                id: 1,
                title: "Monthly Salary".to_string(),
                amount_minor: 420_000,
                kind: TransactionKind::Income,
                category: Category::Salary,
                date: "2026-12-01".to_string(),
                note: "Primary paycheck".to_string(),
                recurrence: Recurrence::Monthly,
                next_due_date: Some("2027-01-01".to_string()),
            },
            Transaction {
                id: 2,
                title: "Apartment Rent".to_string(),
                amount_minor: 115_000,
                kind: TransactionKind::Expense,
                category: Category::Housing,
                date: "2026-12-02".to_string(),
                note: "December rent".to_string(),
                recurrence: Recurrence::Monthly,
                next_due_date: Some("2027-01-02".to_string()),
            },
            Transaction {
                id: 3,
                title: "Trader Joe's Groceries".to_string(),
                amount_minor: 14_850,
                kind: TransactionKind::Expense,
                category: Category::Food,
                date: "2026-12-04".to_string(),
                note: "Weekly pantry & produce".to_string(),
                recurrence: Recurrence::None,
                next_due_date: None,
            },
            Transaction {
                id: 4,
                title: "Metro Transit Pass".to_string(),
                amount_minor: 8_900,
                kind: TransactionKind::Expense,
                category: Category::Transport,
                date: "2026-12-05".to_string(),
                note: "Monthly commuter pass".to_string(),
                recurrence: Recurrence::None,
                next_due_date: None,
            },
            Transaction {
                id: 5,
                title: "Electric & Fiber Internet".to_string(),
                amount_minor: 13_420,
                kind: TransactionKind::Expense,
                category: Category::Utilities,
                date: "2026-12-06".to_string(),
                note: "Auto-pay bills".to_string(),
                recurrence: Recurrence::None,
                next_due_date: None,
            },
            Transaction {
                id: 6,
                title: "UI Design Consulting".to_string(),
                amount_minor: 65_000,
                kind: TransactionKind::Income,
                category: Category::Freelance,
                date: "2026-12-07".to_string(),
                note: "Weekend sprint".to_string(),
                recurrence: Recurrence::None,
                next_due_date: None,
            },
            Transaction {
                id: 7,
                title: "Coffee & Lunch Out".to_string(),
                amount_minor: 3_675,
                kind: TransactionKind::Expense,
                category: Category::Food,
                date: "2026-12-08".to_string(),
                note: "Team lunch".to_string(),
                recurrence: Recurrence::None,
                next_due_date: None,
            },
            Transaction {
                id: 8,
                title: "Running Shoes".to_string(),
                amount_minor: 12_999,
                kind: TransactionKind::Expense,
                category: Category::Shopping,
                date: "2026-12-09".to_string(),
                note: "Daily trainers".to_string(),
                recurrence: Recurrence::None,
                next_due_date: None,
            },
            Transaction {
                id: 9,
                title: "November Salary".to_string(),
                amount_minor: 420_000,
                kind: TransactionKind::Income,
                category: Category::Salary,
                date: "2026-11-01".to_string(),
                note: "November paycheck".to_string(),
                recurrence: Recurrence::None,
                next_due_date: None,
            },
            Transaction {
                id: 10,
                title: "November Rent".to_string(),
                amount_minor: 115_000,
                kind: TransactionKind::Expense,
                category: Category::Housing,
                date: "2026-11-02".to_string(),
                note: "November rent".to_string(),
                recurrence: Recurrence::None,
                next_due_date: None,
            },
        ],
        category_budgets: default_category_budgets(),
        next_id: 11,
    };
    snapshot.sort_transactions_desc();
    snapshot
}
