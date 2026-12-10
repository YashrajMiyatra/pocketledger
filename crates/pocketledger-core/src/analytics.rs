use crate::model::{Category, LedgerSnapshot, Transaction, TransactionKind};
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
    pub spent_minor: i64,
    pub limit_minor: i64,
    pub ratio: f32,
    /// Fraction of total expenses in the active period (`0.0..=1.0`).
    pub share_ratio: f32,
    pub over_budget: bool,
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

/// Filters transactions by optional `YYYY-MM` month, transaction kind, and case-insensitive search text.
pub fn filtered_transactions<'a>(
    snapshot: &'a LedgerSnapshot,
    month_filter: Option<&str>,
    kind_filter: KindFilter,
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
            if !needle.is_empty() {
                let hay_title = tx.title.to_lowercase();
                let hay_note = tx.note.to_lowercase();
                let hay_cat = tx.category.label().to_lowercase();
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
    let mut total_spent: i64 = 0;
    for tx in txs {
        *spent_by_cat.entry(tx.category).or_insert(0) += tx.amount_minor;
        total_spent = total_spent.saturating_add(tx.amount_minor);
    }

    let limits_by_cat: HashMap<Category, i64> = snapshot
        .category_budgets
        .iter()
        .map(|b| (b.category, b.monthly_limit_minor))
        .collect();

    let mut items: Vec<CategoryBreakdownItem> = Category::EXPENSE_CATEGORIES
        .iter()
        .map(|&cat| {
            let spent_minor = spent_by_cat.get(&cat).copied().unwrap_or(0);
            let limit_minor = limits_by_cat.get(&cat).copied().unwrap_or(0);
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
                category: cat,
                spent_minor,
                limit_minor,
                ratio,
                share_ratio,
                over_budget: limit_minor > 0 && spent_minor > limit_minor,
            }
        })
        .collect();

    items.sort_by(|a, b| {
        b.spent_minor
            .cmp(&a.spent_minor)
            .then_with(|| b.limit_minor.cmp(&a.limit_minor))
    });
    items
}
