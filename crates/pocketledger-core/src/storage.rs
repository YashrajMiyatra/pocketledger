use crate::model::{
    default_category_budgets, parse_positive_minor, Category, Currency, LedgerSnapshot,
    NewTransactionInput, Recurrence, SavingsGoal, Transaction, TransactionKind,
};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Loads an existing ledger JSON file or seeds a realistic initial ledger on first launch.
pub fn load_or_seed(path: &Path) -> io::Result<LedgerSnapshot> {
    if path.exists() {
        let content = fs::read_to_string(path)?;
        let mut snapshot = parse_snapshot_json(&content)
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
        snapshot.sort_transactions_desc();
        return Ok(snapshot);
    }

    let seeded = seed_demo_snapshot();
    save_atomic(path, &seeded)?;
    Ok(seeded)
}

fn write_text_atomic(path: &Path, content: &str) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp_path = temp_sibling(path);
    fs::write(&tmp_path, content)?;
    fs::rename(&tmp_path, path)?;
    Ok(())
}

/// Atomically writes any serializable JSON payload to disk via a sibling temp file + rename.
pub fn save_json_atomic<T: serde::Serialize>(path: &Path, value: &T) -> io::Result<()> {
    let json = serde_json::to_string_pretty(value)
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
    write_text_atomic(path, &json)
}

/// Atomically writes the ledger JSON to disk via a sibling temp file + rename.
pub fn save_atomic(path: &Path, snapshot: &LedgerSnapshot) -> io::Result<()> {
    save_json_atomic(path, snapshot)
}

/// Serializes a full ledger backup as pretty-printed JSON.
pub fn backup_json_string(snapshot: &LedgerSnapshot) -> io::Result<String> {
    serde_json::to_string_pretty(snapshot)
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))
}

fn parse_snapshot_json(content: &str) -> Result<LedgerSnapshot, String> {
    let mut snapshot: LedgerSnapshot =
        serde_json::from_str(content).map_err(|err| format!("Invalid backup JSON: {err}"))?;
    if snapshot.category_budgets.is_empty() {
        snapshot.category_budgets = default_category_budgets();
    }
    let max_tx_id = snapshot.transactions.iter().map(|t| t.id).max().unwrap_or(0);
    if snapshot.next_id <= max_tx_id {
        snapshot.next_id = max_tx_id + 1;
    }
    let max_goal_id = snapshot.savings_goals.iter().map(|g| g.id).max().unwrap_or(0);
    if snapshot.next_goal_id <= max_goal_id {
        snapshot.next_goal_id = max_goal_id + 1;
    }
    snapshot.sort_transactions_desc();
    Ok(snapshot)
}

/// Parses and validates a JSON backup string into a normalized `LedgerSnapshot`.
pub fn restore_snapshot_json(json_str: &str) -> Result<LedgerSnapshot, String> {
    parse_snapshot_json(json_str)
}

fn temp_sibling(path: &Path) -> PathBuf {
    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("ledger.json");
    path.with_file_name(format!(".{file_name}.tmp"))
}

/// Formats the provided ledger snapshot as an RFC-4180 compatible CSV string.
pub fn export_csv_string(snapshot: &LedgerSnapshot) -> String {
    let mut out = String::from("id,date,kind,category,title,amount,currency,note\n");
    for tx in &snapshot.transactions {
        let kind = match tx.kind {
            TransactionKind::Expense => "Expense",
            TransactionKind::Income => "Income",
        };
        let amount = snapshot.currency.format_editable_minor(tx.amount_minor);
        let (cat_label, _, _) = tx.resolved_category_meta(&snapshot.custom_categories);
        out.push_str(&format!(
            "{},{},{},{},{},{},{},{}\n",
            tx.id,
            csv_escape(&tx.date),
            kind,
            csv_escape(cat_label),
            csv_escape(&tx.title),
            amount,
            snapshot.currency.code(),
            csv_escape(&tx.note),
        ));
    }
    out
}

/// Exports the provided transactions as RFC-4180 compatible CSV.
pub fn export_csv(path: &Path, snapshot: &LedgerSnapshot) -> io::Result<usize> {
    let out = export_csv_string(snapshot);
    write_text_atomic(path, &out)?;
    Ok(snapshot.transactions.len())
}

fn parse_csv_line(line: &str) -> Result<Vec<String>, String> {
    let mut fields = Vec::new();
    let mut current = String::new();
    let mut chars = line.chars().peekable();
    let mut in_quotes = false;

    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    current.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                current.push(ch);
            }
        } else if ch == '"' && current.is_empty() {
            in_quotes = true;
        } else if ch == ',' {
            fields.push(std::mem::take(&mut current));
        } else {
            current.push(ch);
        }
    }
    if in_quotes {
        return Err("Unclosed quote in CSV row.".to_string());
    }
    fields.push(current);
    Ok(fields)
}

fn category_from_csv_label(label: &str) -> Category {
    let trimmed = label.trim();
    Category::ALL
        .iter()
        .copied()
        .find(|c| c.label().eq_ignore_ascii_case(trimmed))
        .unwrap_or(Category::Other)
}

/// Imports rows from a PocketLedger CSV file (`[id,]date,kind,category,title,amount,currency,note`)
/// into `snapshot`, appending validated entries and returning the count imported.
pub fn import_csv_into_snapshot(
    snapshot: &mut LedgerSnapshot,
    csv_text: &str,
) -> Result<usize, String> {
    let mut lines = csv_text
        .lines()
        .map(|l| l.trim_end_matches('\r'))
        .filter(|l| !l.trim().is_empty())
        .peekable();

    let Some(first_line) = lines.peek().copied() else {
        return Err("CSV file is empty.".to_string());
    };
    let first_cols = parse_csv_line(first_line)?;
    let has_id_col = first_cols
        .first()
        .is_some_and(|c| c.trim().eq_ignore_ascii_case("id"));
    let is_header = has_id_col
        || first_cols
            .first()
            .is_some_and(|c| c.trim().eq_ignore_ascii_case("date"));
    if is_header {
        lines.next();
    }

    let mut staged = Vec::new();
    for (idx, line) in lines.enumerate() {
        let row_num = idx + if is_header { 2 } else { 1 };
        let cols = parse_csv_line(line).map_err(|e| format!("Row {row_num}: {e}"))?;
        let offset = usize::from(has_id_col);
        if cols.len() < offset + 5 {
            return Err(format!(
                "Row {row_num}: expected at least {} columns.",
                offset + 5
            ));
        }
        let date = cols[offset].trim();
        let kind_str = cols[offset + 1].trim();
        let cat_str = cols[offset + 2].trim();
        let title = cols[offset + 3].trim();
        let amount_raw = cols[offset + 4].trim();
        let currency_col = cols.get(offset + 5).map(|s| s.trim()).unwrap_or("");
        let note = cols.get(offset + 6).map(|s| s.trim()).unwrap_or("");

        if !currency_col.is_empty()
            && !currency_col.eq_ignore_ascii_case(snapshot.currency.code())
        {
            return Err(format!(
                "Row {row_num}: CSV currency {currency_col} differs from active {}.",
                snapshot.currency.code()
            ));
        }

        let kind = if kind_str.eq_ignore_ascii_case("Income") {
            TransactionKind::Income
        } else if kind_str.eq_ignore_ascii_case("Expense") {
            TransactionKind::Expense
        } else {
            return Err(format!("Row {row_num}: unknown kind '{kind_str}'."));
        };
        parse_positive_minor(amount_raw, snapshot.currency)
            .map_err(|e| format!("Row {row_num}: {e}"))?;

        let custom_match = snapshot
            .custom_categories
            .iter()
            .find(|c| c.name.eq_ignore_ascii_case(cat_str.trim()))
            .map(|c| c.name.clone());

        staged.push((
            NewTransactionInput {
                title: title.to_string(),
                amount_raw: amount_raw.to_string(),
                kind,
                category: category_from_csv_label(cat_str),
                date: date.to_string(),
                note: note.to_string(),
                recurrence: Recurrence::None,
            },
            custom_match,
        ));
    }

    if staged.is_empty() {
        return Err("No transaction rows found in CSV.".to_string());
    }

    let count = staged.len();
    for (input, custom_match) in staged {
        let id = snapshot.add_transaction(input)?;
        if custom_match.is_some() {
            snapshot.set_transaction_custom_category(id, custom_match);
        }
    }
    Ok(count)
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
                custom_category: None,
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
                custom_category: None,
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
                custom_category: None,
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
                custom_category: None,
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
                custom_category: None,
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
                custom_category: None,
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
                custom_category: None,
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
                custom_category: None,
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
                custom_category: None,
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
                custom_category: None,
                date: "2026-11-02".to_string(),
                note: "November rent".to_string(),
                recurrence: Recurrence::None,
                next_due_date: None,
            },
        ],
        category_budgets: default_category_budgets(),
        next_id: 11,
        savings_goals: vec![
            SavingsGoal {
                id: 1,
                name: "Emergency Fund".to_string(),
                target_minor: 500_000,
                saved_minor: 210_000,
                target_date: "2027-06-30".to_string(),
            },
            SavingsGoal {
                id: 2,
                name: "Vacation Fund".to_string(),
                target_minor: 200_000,
                saved_minor: 85_000,
                target_date: "2027-04-15".to_string(),
            },
        ],
        next_goal_id: 3,
        custom_categories: Vec::new(),
        next_category_id: 1,
    };
    snapshot.sort_transactions_desc();
    snapshot
}
