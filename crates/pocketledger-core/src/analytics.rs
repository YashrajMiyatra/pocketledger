use crate::model::{step_year_month, Category, LedgerSnapshot, Transaction, TransactionKind};
use std::collections::{BTreeSet, HashMap};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KindFilter {
    All,
    Expense,
    Income,
}

impl KindFilter {
    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => KindFilter::Expense,
            2 => KindFilter::Income,
            _ => KindFilter::All,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LedgerSummary {
    pub total_income_minor: i64,
    pub total_expense_minor: i64,
    pub net_balance_minor: i64,
    pub overall_budget_minor: i64,
    pub budget_remaining_minor: i64,
    /// Unclamped utilization ratio (e.g. `1.12` means 112% of budget used).
    pub budget_ratio: f32,
    pub over_budget: bool,
    /// Percentage of income saved (`(income - expense) / income * 100`), or `0.0` when income is 0.
    pub savings_rate_percent: f32,
    pub transaction_count: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CategoryBreakdownItem {
    pub category: Category,
    pub custom_name: Option<String>,
    pub label: String,
    pub short_tag: String,
    pub color_rgb: (u8, u8, u8),
    pub spent_minor: i64,
    pub limit_minor: i64,
    pub ratio: f32,
    /// Fraction of total expenses in the active period (`0.0..=1.0`).
    pub share_ratio: f32,
    pub over_budget: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum CategoryFilter {
    #[default]
    All,
    Builtin(Category),
    Custom(String),
}

/// Returns sorted distinct `YYYY-MM` month keys present in the ledger, newest first.
pub fn available_months(snapshot: &LedgerSnapshot) -> Vec<String> {
    let mut months = BTreeSet::new();
    for tx in &snapshot.transactions {
        let mk = tx.month_key();
        if mk.len() == 7 {
            months.insert(mk.to_string());
        }
    }
    months.into_iter().rev().collect()
}

/// Filters transactions by optional `YYYY-MM` month, transaction kind, category filter, and search text.
pub fn filtered_transactions_with_filter<'a>(
    snapshot: &'a LedgerSnapshot,
    month_filter: Option<&str>,
    kind_filter: KindFilter,
    category_filter: &CategoryFilter,
    search: &str,
) -> Vec<&'a Transaction> {
    let needle = search.trim().to_lowercase();
    snapshot
        .transactions
        .iter()
        .filter(|tx| {
            if let Some(month) = month_filter {
                if !month.is_empty() && tx.month_key() != month {
                    return false;
                }
            }
            match kind_filter {
                KindFilter::All => {}
                KindFilter::Expense => {
                    if tx.kind != TransactionKind::Expense {
                        return false;
                    }
                }
                KindFilter::Income => {
                    if tx.kind != TransactionKind::Income {
                        return false;
                    }
                }
            }
            match category_filter {
                CategoryFilter::All => {}
                CategoryFilter::Builtin(cat) => {
                    if tx.custom_category.is_some() || tx.category != *cat {
                        return false;
                    }
                }
                CategoryFilter::Custom(name) => {
                    if !tx
                        .custom_category
                        .as_deref()
                        .is_some_and(|n| n.eq_ignore_ascii_case(name))
                    {
                        return false;
                    }
                }
            }
            if !needle.is_empty() {
                let hay_title = tx.title.to_lowercase();
                let hay_note = tx.note.to_lowercase();
                let (cat_label, _, _) = tx.resolved_category_meta(&snapshot.custom_categories);
                let hay_cat = cat_label.to_lowercase();
                if !hay_title.contains(&needle)
                    && !hay_note.contains(&needle)
                    && !hay_cat.contains(&needle)
                {
                    return false;
                }
            }
            true
        })
        .collect()
}

/// Filters transactions by optional `YYYY-MM` month, transaction kind, built-in category, and search text.
pub fn filtered_transactions_with_category<'a>(
    snapshot: &'a LedgerSnapshot,
    month_filter: Option<&str>,
    kind_filter: KindFilter,
    category_filter: Option<Category>,
    search: &str,
) -> Vec<&'a Transaction> {
    let filter = match category_filter {
        Some(cat) => CategoryFilter::Builtin(cat),
        None => CategoryFilter::All,
    };
    filtered_transactions_with_filter(snapshot, month_filter, kind_filter, &filter, search)
}

/// Filters transactions by optional `YYYY-MM` month, transaction kind, and case-insensitive search text.
pub fn filtered_transactions<'a>(
    snapshot: &'a LedgerSnapshot,
    month_filter: Option<&str>,
    kind_filter: KindFilter,
    search: &str,
) -> Vec<&'a Transaction> {
    filtered_transactions_with_category(snapshot, month_filter, kind_filter, None, search)
}

/// Computes income, expense, net balance, and overall budget utilization for a month (or all time if `None`).
pub fn compute_summary(snapshot: &LedgerSnapshot, month_filter: Option<&str>) -> LedgerSummary {
    let txs = filtered_transactions(snapshot, month_filter, KindFilter::All, "");
    let mut total_income_minor: i64 = 0;
    let mut total_expense_minor: i64 = 0;

    for tx in &txs {
        match tx.kind {
            TransactionKind::Income => {
                total_income_minor = total_income_minor.saturating_add(tx.amount_minor);
            }
            TransactionKind::Expense => {
                total_expense_minor = total_expense_minor.saturating_add(tx.amount_minor);
            }
        }
    }

    let net_balance_minor = total_income_minor.saturating_sub(total_expense_minor);
    let overall_budget_minor = snapshot.overall_monthly_budget_minor.max(0);
    let budget_remaining_minor = overall_budget_minor.saturating_sub(total_expense_minor);
    let budget_ratio = if overall_budget_minor > 0 {
        total_expense_minor as f32 / overall_budget_minor as f32
    } else {
        0.0
    };
    let savings_rate_percent = if total_income_minor > 0 {
        (net_balance_minor as f32 / total_income_minor as f32) * 100.0
    } else {
        0.0
    };

    LedgerSummary {
        total_income_minor,
        total_expense_minor,
        net_balance_minor,
        overall_budget_minor,
        budget_remaining_minor,
        budget_ratio,
        over_budget: overall_budget_minor > 0 && total_expense_minor > overall_budget_minor,
        savings_rate_percent,
        transaction_count: txs.len(),
    }
}

/// Computes per-category expense totals against configured category budget limits.
pub fn compute_category_breakdown(
    snapshot: &LedgerSnapshot,
    month_filter: Option<&str>,
) -> Vec<CategoryBreakdownItem> {
    let txs = filtered_transactions(snapshot, month_filter, KindFilter::Expense, "");
    let mut spent_by_cat: HashMap<Category, i64> = HashMap::new();
    let mut spent_by_custom: HashMap<String, i64> = HashMap::new();
    let mut total_spent: i64 = 0;
    for tx in txs {
        if let Some(custom) = &tx.custom_category {
            *spent_by_custom.entry(custom.to_lowercase()).or_insert(0) += tx.amount_minor;
        } else {
            *spent_by_cat.entry(tx.category).or_insert(0) += tx.amount_minor;
        }
        total_spent = total_spent.saturating_add(tx.amount_minor);
    }

    let limits_by_cat: HashMap<Category, i64> = snapshot
        .category_budgets
        .iter()
        .filter(|b| b.custom_category.is_none())
        .map(|b| (b.category, b.monthly_limit_minor))
        .collect();

    let limits_by_custom: HashMap<String, i64> = snapshot
        .category_budgets
        .iter()
        .filter_map(|b| {
            b.custom_category
                .as_ref()
                .map(|c| (c.to_lowercase(), b.monthly_limit_minor))
        })
        .collect();

    let make_item = |category: Category,
                     custom_name: Option<String>,
                     label: String,
                     short_tag: String,
                     color_rgb: (u8, u8, u8),
                     spent_minor: i64,
                     limit_minor: i64| {
        let ratio = if limit_minor > 0 {
            spent_minor as f32 / limit_minor as f32
        } else {
            0.0
        };
        let share_ratio = if total_spent > 0 {
            spent_minor as f32 / total_spent as f32
        } else {
            0.0
        };
        CategoryBreakdownItem {
            category,
            custom_name,
            label,
            short_tag,
            color_rgb,
            spent_minor,
            limit_minor,
            ratio,
            share_ratio,
            over_budget: limit_minor > 0 && spent_minor > limit_minor,
        }
    };

    let mut items: Vec<CategoryBreakdownItem> = Category::EXPENSE_CATEGORIES
        .iter()
        .map(|&cat| {
            let spent_minor = spent_by_cat.get(&cat).copied().unwrap_or(0);
            let limit_minor = limits_by_cat.get(&cat).copied().unwrap_or(0);
            make_item(
                cat,
                None,
                cat.label().to_string(),
                cat.short_tag().to_string(),
                cat.color_rgb(),
                spent_minor,
                limit_minor,
            )
        })
        .collect();

    for custom in snapshot.custom_categories.iter().filter(|c| !c.is_income) {
        let key = custom.name.to_lowercase();
        let spent_minor = spent_by_custom.get(&key).copied().unwrap_or(0);
        let limit_minor = limits_by_custom.get(&key).copied().unwrap_or(0);
        items.push(make_item(
            Category::Other,
            Some(custom.name.clone()),
            custom.name.clone(),
            custom.short_tag.clone(),
            custom.color_rgb,
            spent_minor,
            limit_minor,
        ));
    }

    items.sort_by(|a, b| {
        b.spent_minor
            .cmp(&a.spent_minor)
            .then_with(|| b.limit_minor.cmp(&a.limit_minor))
    });
    items
}

#[derive(Debug, Clone, PartialEq)]
pub struct MonthlyTrendPoint {
    pub month_key: String,
    pub label: String,
    pub income_minor: i64,
    pub expense_minor: i64,
    pub income_ratio: f32,
    pub expense_ratio: f32,
}

fn short_month_label(month: u32) -> &'static str {
    match month {
        1 => "Jan",
        2 => "Feb",
        3 => "Mar",
        4 => "Apr",
        5 => "May",
        6 => "Jun",
        7 => "Jul",
        8 => "Aug",
        9 => "Sep",
        10 => "Oct",
        11 => "Nov",
        _ => "Dec",
    }
}

fn parse_year_month(key: &str) -> Option<(i32, u32)> {
    let bytes = key.trim().as_bytes();
    if bytes.len() != 7 || bytes[4] != b'-' {
        return None;
    }
    let y = key[0..4].parse::<i32>().ok()?;
    let m = key[5..7].parse::<u32>().ok()?;
    (1900..=2100).contains(&y).then_some(())?;
    (1..=12).contains(&m).then_some((y, m))
}

/// Computes chronological monthly cashflow bars ending at `anchor_period` (or latest month).
pub fn compute_monthly_trend(
    snapshot: &LedgerSnapshot,
    anchor_period: Option<&str>,
    count: usize,
) -> Vec<MonthlyTrendPoint> {
    let count = count.clamp(1, 12);
    let anchor = anchor_period
        .and_then(parse_year_month)
        .or_else(|| {
            snapshot
                .transactions
                .iter()
                .filter_map(|t| parse_year_month(t.month_key()))
                .max()
        })
        .unwrap_or((2026, 12));

    let mut totals_by_month: HashMap<String, (i64, i64)> = HashMap::new();
    for tx in &snapshot.transactions {
        let entry = totals_by_month
            .entry(tx.month_key().to_string())
            .or_insert((0, 0));
        match tx.kind {
            TransactionKind::Income => entry.0 = entry.0.saturating_add(tx.amount_minor),
            TransactionKind::Expense => entry.1 = entry.1.saturating_add(tx.amount_minor),
        }
    }

    let mut buckets = Vec::with_capacity(count);
    let mut peak: i64 = 1;
    for offset in (0..count as i32).rev() {
        let (y, m) = step_year_month(anchor.0, anchor.1, -offset);
        let key = format!("{y:04}-{m:02}");
        let (income_minor, expense_minor) = totals_by_month.get(&key).copied().unwrap_or((0, 0));
        peak = peak.max(income_minor).max(expense_minor);
        buckets.push((key, short_month_label(m).to_string(), income_minor, expense_minor));
    }

    buckets
        .into_iter()
        .map(|(month_key, label, income_minor, expense_minor)| MonthlyTrendPoint {
            month_key,
            label,
            income_minor,
            expense_minor,
            income_ratio: income_minor as f32 / peak as f32,
            expense_ratio: expense_minor as f32 / peak as f32,
        })
        .collect()
}
