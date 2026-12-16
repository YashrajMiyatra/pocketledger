use chrono::{Datelike, Days, Months, NaiveDate};
use serde::{Deserialize, Serialize};
use std::fmt;

/// Supported display and accounting currencies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Currency {
    #[default]
    Usd,
    Eur,
    Gbp,
    Inr,
    Jpy,
}

impl Currency {
    pub const ALL: [Currency; 5] = [
        Currency::Usd,
        Currency::Eur,
        Currency::Gbp,
        Currency::Inr,
        Currency::Jpy,
    ];

    pub fn code(self) -> &'static str {
        match self {
            Currency::Usd => "USD",
            Currency::Eur => "EUR",
            Currency::Gbp => "GBP",
            Currency::Inr => "INR",
            Currency::Jpy => "JPY",
        }
    }

    pub fn symbol(self) -> &'static str {
        match self {
            Currency::Usd => "$",
            Currency::Eur => "€",
            Currency::Gbp => "£",
            Currency::Inr => "₹",
            Currency::Jpy => "¥",
        }
    }

    pub fn decimals(self) -> u8 {
        match self {
            Currency::Jpy => 0,
            _ => 2,
        }
    }

    pub fn from_index(idx: usize) -> Self {
        Self::ALL.get(idx).copied().unwrap_or(Currency::Usd)
    }

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|&c| c == self).unwrap_or(0)
    }

    /// Formats an integer minor-unit amount (e.g. cents) into a grouped currency string.
    pub fn format_minor(self, amount_minor: i64) -> String {
        let negative = amount_minor < 0;
        let abs = amount_minor.unsigned_abs();
        let sign = if negative { "-" } else { "" };
        if self.decimals() == 0 {
            let grouped = group_thousands(abs);
            format!("{sign}{}{grouped}", self.symbol())
        } else {
            let whole = abs / 100;
            let frac = abs % 100;
            let grouped = group_thousands(whole);
            format!("{sign}{}{grouped}.{frac:02}", self.symbol())
        }
    }

    /// Formats a transaction amount with explicit `+` or `-` prefix.
    pub fn format_signed_minor(self, amount_minor: i64, kind: TransactionKind) -> String {
        let abs_formatted = self.format_minor(amount_minor.abs());
        match kind {
            TransactionKind::Expense => format!("-{abs_formatted}"),
            TransactionKind::Income => format!("+{abs_formatted}"),
        }
    }

    /// Formats a minor-unit amount as a plain editable decimal string (no currency symbol or commas).
    pub fn format_editable_minor(self, amount_minor: i64) -> String {
        let abs = amount_minor.unsigned_abs();
        if self.decimals() == 0 {
            abs.to_string()
        } else {
            format!("{}.{:02}", abs / 100, abs % 100)
        }
    }
}

impl fmt::Display for Currency {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({})", self.code(), self.symbol())
    }
}

fn group_thousands(mut n: u64) -> String {
    if n == 0 {
        return "0".to_string();
    }
    let mut parts = Vec::new();
    while n > 0 {
        let chunk = n % 1000;
        n /= 1000;
        if n > 0 {
            parts.push(format!("{chunk:03}"));
        } else {
            parts.push(format!("{chunk}"));
        }
    }
    parts.reverse();
    parts.join(",")
}

/// Parses a user-entered monetary string into non-negative minor units (`>= 0`).
pub fn parse_non_negative_minor(raw: &str, currency: Currency) -> Result<i64, String> {
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|c| !c.is_whitespace() && *c != ',' && !matches!(c, '$' | '€' | '£' | '₹' | '¥'))
        .collect();

    if cleaned.is_empty() {
        return Err("Enter an amount greater than 0.".to_string());
    }
    if cleaned.starts_with('-') {
        return Err("Amount must be positive.".to_string());
    }

    let decimals = currency.decimals() as usize;
    if decimals == 0 {
        if cleaned.contains('.') {
            return Err(format!("{} does not use decimal places.", currency.code()));
        }
        cleaned
            .parse::<i64>()
            .map_err(|_| "Enter a valid whole number amount.".to_string())
    } else {
        let mut split = cleaned.split('.');
        let whole_str = split.next().unwrap_or("");
        let frac_str = split.next();
        if split.next().is_some() {
            return Err("Amount cannot contain multiple decimal points.".to_string());
        }
        let whole: i64 = if whole_str.is_empty() {
            0
        } else {
            whole_str
                .parse()
                .map_err(|_| "Enter a valid numeric amount.".to_string())?
        };
        let frac: i64 = match frac_str {
            None | Some("") => 0,
            Some(f) if f.len() == 1 => {
                let d: i64 = f
                    .parse()
                    .map_err(|_| "Enter a valid numeric amount.".to_string())?;
                d * 10
            }
            Some(f) if f.len() == 2 => f
                .parse()
                .map_err(|_| "Enter a valid numeric amount.".to_string())?,
            Some(_) => return Err("Use at most 2 decimal places.".to_string()),
        };
        whole
            .checked_mul(100)
            .and_then(|w| w.checked_add(frac))
            .ok_or_else(|| "Amount is too large.".to_string())
    }
}

/// Parses a user-entered monetary string (such as `"12.50"`, `"$1,200"`, `"45.5"`) into positive minor units.
pub fn parse_positive_minor(raw: &str, currency: Currency) -> Result<i64, String> {
    let minor = parse_non_negative_minor(raw, currency)?;
    if minor <= 0 {
        return Err("Amount must be greater than 0.".to_string());
    }
    Ok(minor)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TransactionKind {
    Expense,
    Income,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Category {
    Food,
    Transport,
    Housing,
    Utilities,
    Shopping,
    Health,
    Entertainment,
    Salary,
    Freelance,
    Other,
}

impl Category {
    pub const EXPENSE_CATEGORIES: [Category; 8] = [
        Category::Food,
        Category::Transport,
        Category::Housing,
        Category::Utilities,
        Category::Shopping,
        Category::Health,
        Category::Entertainment,
        Category::Other,
    ];

    pub const ALL: [Category; 10] = [
        Category::Food,
        Category::Transport,
        Category::Housing,
        Category::Utilities,
        Category::Shopping,
        Category::Health,
        Category::Entertainment,
        Category::Salary,
        Category::Freelance,
        Category::Other,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Category::Food => "Food & Dining",
            Category::Transport => "Transport",
            Category::Housing => "Housing",
            Category::Utilities => "Utilities",
            Category::Shopping => "Shopping",
            Category::Health => "Health",
            Category::Entertainment => "Entertainment",
            Category::Salary => "Salary",
            Category::Freelance => "Freelance",
            Category::Other => "Other",
        }
    }

    pub fn short_tag(self) -> &'static str {
        match self {
            Category::Food => "FD",
            Category::Transport => "TR",
            Category::Housing => "HM",
            Category::Utilities => "UT",
            Category::Shopping => "SH",
            Category::Health => "HL",
            Category::Entertainment => "EN",
            Category::Salary => "SL",
            Category::Freelance => "FL",
            Category::Other => "OT",
        }
    }

    /// RGB hex color tuple `(r, g, b)` used by Slint category pills and bars.
    pub fn color_rgb(self) -> (u8, u8, u8) {
        match self {
            Category::Food => (245, 158, 11),         // amber
            Category::Transport => (56, 189, 248),    // sky
            Category::Housing => (168, 85, 247),      // purple
            Category::Utilities => (20, 184, 166),    // teal
            Category::Shopping => (236, 72, 153),     // pink
            Category::Health => (34, 197, 94),        // green
            Category::Entertainment => (99, 102, 241),// indigo
            Category::Salary => (16, 185, 129),       // emerald
            Category::Freelance => (59, 130, 246),    // blue
            Category::Other => (148, 163, 184),       // slate
        }
    }

    pub fn from_index(idx: usize) -> Self {
        Self::ALL.get(idx).copied().unwrap_or(Category::Other)
    }

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|&c| c == self).unwrap_or(9)
    }
}

pub const CATEGORY_COLOR_PALETTE: [(u8, u8, u8); 8] = [
    (244, 63, 94),  // rose
    (245, 158, 11), // amber
    (16, 185, 129), // emerald
    (56, 189, 248), // sky
    (99, 102, 241), // indigo
    (168, 85, 247), // purple
    (236, 72, 153), // pink
    (20, 184, 166), // teal
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomCategory {
    pub id: u64,
    pub name: String,
    pub short_tag: String,
    pub color_rgb: (u8, u8, u8),
    #[serde(default)]
    pub is_income: bool,
}

fn derive_short_tag(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().filter(|w| !w.is_empty()).collect();
    if words.len() >= 2 {
        let a = words[0].chars().next().unwrap_or('C');
        let b = words[1].chars().next().unwrap_or('T');
        return format!("{a}{b}").to_uppercase();
    }
    let letters: String = name
        .chars()
        .filter(|c| c.is_alphanumeric())
        .take(2)
        .collect();
    if letters.is_empty() {
        "CT".to_string()
    } else {
        letters.to_uppercase()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Recurrence {
    #[default]
    None,
    Weekly,
    Monthly,
}

impl Recurrence {
    pub fn label(self) -> &'static str {
        match self {
            Recurrence::None => "One-time",
            Recurrence::Weekly => "Weekly",
            Recurrence::Monthly => "Monthly",
        }
    }

    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => Recurrence::Weekly,
            2 => Recurrence::Monthly,
            _ => Recurrence::None,
        }
    }

    pub fn index(self) -> i32 {
        match self {
            Recurrence::None => 0,
            Recurrence::Weekly => 1,
            Recurrence::Monthly => 2,
        }
    }

    pub fn next_date(self, date: &str) -> Option<String> {
        let parsed = NaiveDate::parse_from_str(date.trim(), "%Y-%m-%d").ok()?;
        let next = match self {
            Recurrence::None => return None,
            Recurrence::Weekly => parsed.checked_add_days(Days::new(7))?,
            Recurrence::Monthly => parsed.checked_add_months(Months::new(1))?,
        };
        Some(next.format("%Y-%m-%d").to_string())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Transaction {
    pub id: u64,
    pub title: String,
    pub amount_minor: i64,
    pub kind: TransactionKind,
    pub category: Category,
    /// Optional custom category name; when `None`, uses built-in `category`.
    #[serde(default)]
    pub custom_category: Option<String>,
    /// ISO date string `YYYY-MM-DD`.
    pub date: String,
    pub note: String,
    #[serde(default)]
    pub recurrence: Recurrence,
    #[serde(default)]
    pub next_due_date: Option<String>,
}

impl Transaction {
    pub fn month_key(&self) -> &str {
        self.date.get(0..7).unwrap_or("")
    }

    pub fn resolved_category_meta<'a>(
        &'a self,
        custom_categories: &'a [CustomCategory],
    ) -> (&'a str, &'a str, (u8, u8, u8)) {
        if let Some(custom_name) = self.custom_category.as_deref() {
            if let Some(found) = custom_categories
                .iter()
                .find(|c| c.name.eq_ignore_ascii_case(custom_name))
            {
                return (&found.name, &found.short_tag, found.color_rgb);
            }
            return (custom_name, "CT", (148, 163, 184));
        }
        (
            self.category.label(),
            self.category.short_tag(),
            self.category.color_rgb(),
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BudgetRule {
    pub category: Category,
    #[serde(default)]
    pub custom_category: Option<String>,
    pub monthly_limit_minor: i64,
}

impl BudgetRule {
    pub fn key_label(&self) -> &str {
        self.custom_category
            .as_deref()
            .unwrap_or_else(|| self.category.label())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavingsGoal {
    pub id: u64,
    pub name: String,
    pub target_minor: i64,
    pub saved_minor: i64,
    #[serde(default)]
    pub target_date: String,
}

impl SavingsGoal {
    pub fn progress_ratio(&self) -> f32 {
        if self.target_minor > 0 {
            self.saved_minor.max(0) as f32 / self.target_minor as f32
        } else {
            0.0
        }
    }
}

fn default_next_goal_id() -> u64 {
    1
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LedgerSnapshot {
    pub currency: Currency,
    pub overall_monthly_budget_minor: i64,
    pub transactions: Vec<Transaction>,
    pub category_budgets: Vec<BudgetRule>,
    pub next_id: u64,
    #[serde(default)]
    pub savings_goals: Vec<SavingsGoal>,
    #[serde(default = "default_next_goal_id")]
    pub next_goal_id: u64,
    #[serde(default)]
    pub custom_categories: Vec<CustomCategory>,
    #[serde(default = "default_next_goal_id")]
    pub next_category_id: u64,
}

impl Default for LedgerSnapshot {
    fn default() -> Self {
        Self {
            currency: Currency::Usd,
            overall_monthly_budget_minor: 250_000, // $2,500.00
            transactions: Vec::new(),
            category_budgets: default_category_budgets(),
            next_id: 1,
            savings_goals: Vec::new(),
            next_goal_id: 1,
            custom_categories: Vec::new(),
            next_category_id: 1,
        }
    }
}

pub fn default_category_budgets() -> Vec<BudgetRule> {
    vec![
        BudgetRule { category: Category::Food, custom_category: None, monthly_limit_minor: 55_000 },
        BudgetRule { category: Category::Housing, custom_category: None, monthly_limit_minor: 120_000 },
        BudgetRule { category: Category::Transport, custom_category: None, monthly_limit_minor: 25_000 },
        BudgetRule { category: Category::Utilities, custom_category: None, monthly_limit_minor: 20_000 },
        BudgetRule { category: Category::Shopping, custom_category: None, monthly_limit_minor: 30_000 },
        BudgetRule { category: Category::Health, custom_category: None, monthly_limit_minor: 15_000 },
        BudgetRule { category: Category::Entertainment, custom_category: None, monthly_limit_minor: 18_000 },
        BudgetRule { category: Category::Other, custom_category: None, monthly_limit_minor: 15_000 },
    ]
}

/// Validates a `YYYY-MM-DD` date string with calendar month/day bounds.
pub fn validate_iso_date(date: &str) -> Result<String, String> {
    let trimmed = date.trim();
    let bytes = trimmed.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return Err("Date must use YYYY-MM-DD format.".to_string());
    }
    let year: i32 = trimmed[0..4]
        .parse()
        .map_err(|_| "Date must start with a 4-digit year.".to_string())?;
    let month: u32 = trimmed[5..7]
        .parse()
        .map_err(|_| "Invalid month in date.".to_string())?;
    let day: u32 = trimmed[8..10]
        .parse()
        .map_err(|_| "Invalid day in date.".to_string())?;

    if !(1900..=2100).contains(&year) || !(1..=12).contains(&month) {
        return Err("Month must be between 01 and 12.".to_string());
    }
    let max_day = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            let is_leap = (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0);
            if is_leap { 29 } else { 28 }
        }
        _ => unreachable!(),
    };
    if day < 1 || day > max_day {
        return Err(format!("Day must be between 01 and {max_day:02} for month {month:02}."));
    }
    Ok(trimmed.to_string())
}

/// Returns the current local calendar date formatted as `YYYY-MM-DD`.
pub fn today_iso_date() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

/// Shifts a valid `YYYY-MM-DD` date by `delta_days`, or falls back to today if invalid.
pub fn shift_iso_date_days(date: &str, delta_days: i64) -> String {
    let base = NaiveDate::parse_from_str(date.trim(), "%Y-%m-%d")
        .unwrap_or_else(|_| chrono::Local::now().date_naive());
    let shifted = if delta_days >= 0 {
        base.checked_add_days(Days::new(delta_days as u64)).unwrap_or(base)
    } else {
        base.checked_sub_days(Days::new(delta_days.unsigned_abs())).unwrap_or(base)
    };
    shifted.format("%Y-%m-%d").to_string()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalendarCell {
    pub day: u8,
    pub date_iso: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonthCalendar {
    pub year: i32,
    pub month: u32,
    pub title: String,
    pub cells: Vec<CalendarCell>,
}

pub fn step_year_month(year: i32, month: u32, delta_months: i32) -> (i32, u32) {
    let total = year * 12 + (month as i32 - 1) + delta_months;
    let clamped = total.clamp(1900 * 12, 2100 * 12 + 11);
    (clamped / 12, (clamped % 12) as u32 + 1)
}

/// Builds a 42-cell Monday-first calendar grid for `(year, month)`.
pub fn build_month_calendar(year: i32, month: u32) -> MonthCalendar {
    let safe_month = month.clamp(1, 12);
    let safe_year = year.clamp(1900, 2100);
    let first = NaiveDate::from_ymd_opt(safe_year, safe_month, 1).unwrap();
    let leading = first.weekday().num_days_from_monday() as usize;
    let next_month_first = first.checked_add_months(Months::new(1)).unwrap();
    let days_in_month = next_month_first.signed_duration_since(first).num_days() as u8;

    let mut cells = Vec::with_capacity(42);
    for idx in 0..42 {
        if idx < leading || idx >= leading + days_in_month as usize {
            cells.push(CalendarCell {
                day: 0,
                date_iso: String::new(),
            });
        } else {
            let day = (idx - leading + 1) as u8;
            cells.push(CalendarCell {
                day,
                date_iso: format!("{safe_year:04}-{safe_month:02}-{day:02}"),
            });
        }
    }

    let month_name = match safe_month {
        1 => "January",
        2 => "February",
        3 => "March",
        4 => "April",
        5 => "May",
        6 => "June",
        7 => "July",
        8 => "August",
        9 => "September",
        10 => "October",
        11 => "November",
        12 => "December",
        _ => "",
    };

    MonthCalendar {
        year: safe_year,
        month: safe_month,
        title: format!("{month_name} {safe_year}"),
        cells,
    }
}

#[derive(Debug, Clone)]
pub struct NewTransactionInput {
    pub title: String,
    pub amount_raw: String,
    pub kind: TransactionKind,
    pub category: Category,
    pub date: String,
    pub note: String,
    pub recurrence: Recurrence,
}

struct ValidatedTransactionFields {
    title: String,
    amount_minor: i64,
    kind: TransactionKind,
    category: Category,
    date: String,
    note: String,
    recurrence: Recurrence,
    next_due_date: Option<String>,
}

fn validate_transaction_fields(
    input: &NewTransactionInput,
    currency: Currency,
) -> Result<ValidatedTransactionFields, String> {
    let title = input.title.trim().to_string();
    if title.is_empty() {
        return Err("Title cannot be empty.".to_string());
    }
    let amount_minor = parse_positive_minor(&input.amount_raw, currency)?;
    let date = validate_iso_date(&input.date)?;
    let note = input.note.trim().to_string();
    let next_due_date = input.recurrence.next_date(&date);
    Ok(ValidatedTransactionFields {
        title,
        amount_minor,
        kind: input.kind,
        category: input.category,
        date,
        note,
        recurrence: input.recurrence,
        next_due_date,
    })
}

impl LedgerSnapshot {
    pub fn add_transaction(&mut self, input: NewTransactionInput) -> Result<u64, String> {
        let fields = validate_transaction_fields(&input, self.currency)?;

        let id = self.next_id;
        self.next_id += 1;

        self.transactions.push(Transaction {
            id,
            title: fields.title,
            amount_minor: fields.amount_minor,
            kind: fields.kind,
            category: fields.category,
            custom_category: None,
            date: fields.date,
            note: fields.note,
            recurrence: fields.recurrence,
            next_due_date: fields.next_due_date,
        });
        self.sort_transactions_desc();
        Ok(id)
    }

    pub fn update_transaction(
        &mut self,
        id: u64,
        input: NewTransactionInput,
    ) -> Result<(), String> {
        let fields = validate_transaction_fields(&input, self.currency)?;
        let tx = self
            .transactions
            .iter_mut()
            .find(|t| t.id == id)
            .ok_or_else(|| format!("Transaction #{id} was not found."))?;

        tx.title = fields.title;
        tx.amount_minor = fields.amount_minor;
        tx.kind = fields.kind;
        tx.category = fields.category;
        tx.custom_category = None;
        tx.date = fields.date;
        tx.note = fields.note;
        tx.recurrence = fields.recurrence;
        tx.next_due_date = fields.next_due_date;
        self.sort_transactions_desc();
        Ok(())
    }

    /// Materializes due recurring transactions up through `today` (`YYYY-MM-DD`).
    pub fn materialize_recurring(&mut self, today: &str) -> usize {
        let Ok(today_date) = NaiveDate::parse_from_str(today.trim(), "%Y-%m-%d") else {
            return 0;
        };
        let mut generated = Vec::new();
        for tx in &mut self.transactions {
            if tx.recurrence == Recurrence::None {
                continue;
            }
            let Some(mut due_str) = tx.next_due_date.take() else {
                continue;
            };
            let mut steps = 0usize;
            while let Ok(due_date) = NaiveDate::parse_from_str(&due_str, "%Y-%m-%d") {
                if due_date > today_date || steps >= 24 {
                    tx.next_due_date = Some(due_str);
                    break;
                }
                let new_id = self.next_id;
                self.next_id += 1;
                generated.push(Transaction {
                    id: new_id,
                    title: tx.title.clone(),
                    amount_minor: tx.amount_minor,
                    kind: tx.kind,
                    category: tx.category,
                    custom_category: tx.custom_category.clone(),
                    date: due_str.clone(),
                    note: tx.note.clone(),
                    recurrence: tx.recurrence,
                    next_due_date: None,
                });
                steps += 1;
                match tx.recurrence.next_date(&due_str) {
                    Some(n) => due_str = n,
                    None => break,
                }
            }
        }

        let added = generated.len();
        if added > 0 {
            self.transactions.extend(generated);
            self.sort_transactions_desc();
        }
        added
    }

    /// Lists active recurring transaction templates ordered by next due date ascending.
    pub fn active_recurring(&self) -> Vec<&Transaction> {
        let mut active: Vec<&Transaction> = self
            .transactions
            .iter()
            .filter(|tx| tx.recurrence != Recurrence::None && tx.next_due_date.is_some())
            .collect();
        active.sort_by(|a, b| {
            a.next_due_date
                .cmp(&b.next_due_date)
                .then_with(|| a.id.cmp(&b.id))
        });
        active
    }

    /// Stops future automatic generation for the given recurring transaction.
    pub fn stop_recurrence(&mut self, id: u64) -> Result<(), String> {
        let tx = self
            .transactions
            .iter_mut()
            .find(|t| t.id == id)
            .ok_or_else(|| format!("Transaction #{id} was not found."))?;
        tx.recurrence = Recurrence::None;
        tx.next_due_date = None;
        Ok(())
    }

    pub fn get_transaction(&self, id: u64) -> Option<&Transaction> {
        self.transactions.iter().find(|tx| tx.id == id)
    }

    pub fn delete_transaction(&mut self, id: u64) -> bool {
        self.take_transaction(id).is_some()
    }

    pub fn take_transaction(&mut self, id: u64) -> Option<Transaction> {
        let pos = self.transactions.iter().position(|tx| tx.id == id)?;
        Some(self.transactions.remove(pos))
    }

    pub fn restore_transaction(&mut self, tx: Transaction) {
        if self.transactions.iter().all(|existing| existing.id != tx.id) {
            if tx.id >= self.next_id {
                self.next_id = tx.id + 1;
            }
            self.transactions.push(tx);
            self.sort_transactions_desc();
        }
    }

    pub fn set_category_budget(&mut self, category: Category, limit_raw: &str) -> Result<(), String> {
        let limit_minor = parse_positive_minor(limit_raw, self.currency)?;
        if let Some(rule) = self
            .category_budgets
            .iter_mut()
            .find(|r| r.custom_category.is_none() && r.category == category)
        {
            rule.monthly_limit_minor = limit_minor;
        } else {
            self.category_budgets.push(BudgetRule {
                category,
                custom_category: None,
                monthly_limit_minor: limit_minor,
            });
        }
        Ok(())
    }

    pub fn set_custom_category_budget(
        &mut self,
        custom_name: &str,
        limit_raw: &str,
    ) -> Result<(), String> {
        let trimmed = custom_name.trim();
        let limit_minor = parse_positive_minor(limit_raw, self.currency)?;
        if let Some(rule) = self.category_budgets.iter_mut().find(|r| {
            r.custom_category
                .as_deref()
                .is_some_and(|n| n.eq_ignore_ascii_case(trimmed))
        }) {
            rule.monthly_limit_minor = limit_minor;
        } else {
            self.category_budgets.push(BudgetRule {
                category: Category::Other,
                custom_category: Some(trimmed.to_string()),
                monthly_limit_minor: limit_minor,
            });
        }
        Ok(())
    }

    pub fn set_transaction_custom_category(&mut self, id: u64, custom_name: Option<String>) {
        if let Some(tx) = self.transactions.iter_mut().find(|t| t.id == id) {
            if let Some(name) = custom_name {
                tx.category = Category::Other;
                tx.custom_category = Some(name);
            } else {
                tx.custom_category = None;
            }
        }
    }

    fn validate_custom_category_name(
        &self,
        raw_name: &str,
        ignore_id: Option<u64>,
    ) -> Result<String, String> {
        let trimmed = raw_name.trim();
        if trimmed.is_empty() {
            return Err("Category name cannot be empty.".to_string());
        }
        if trimmed.chars().count() > 20 {
            return Err("Category name must be 20 characters or fewer.".to_string());
        }
        let lower = trimmed.to_lowercase();
        if Category::ALL
            .iter()
            .any(|c| c.label().to_lowercase() == lower)
            || self
                .custom_categories
                .iter()
                .any(|c| Some(c.id) != ignore_id && c.name.to_lowercase() == lower)
        {
            return Err(format!("Category '{trimmed}' already exists."));
        }
        Ok(trimmed.to_string())
    }

    pub fn add_custom_category(
        &mut self,
        raw_name: &str,
        color_idx: usize,
        is_income: bool,
    ) -> Result<u64, String> {
        let name = self.validate_custom_category_name(raw_name, None)?;
        let id = self.next_category_id.max(1);
        self.next_category_id = id + 1;
        let short_tag = derive_short_tag(&name);
        let color_rgb = CATEGORY_COLOR_PALETTE[color_idx % CATEGORY_COLOR_PALETTE.len()];
        self.custom_categories.push(CustomCategory {
            id,
            name,
            short_tag,
            color_rgb,
            is_income,
        });
        Ok(id)
    }

    pub fn rename_custom_category(&mut self, id: u64, raw_new_name: &str) -> Result<(), String> {
        let new_name = self.validate_custom_category_name(raw_new_name, Some(id))?;
        let old_name = self
            .custom_categories
            .iter()
            .find(|c| c.id == id)
            .map(|c| c.name.clone())
            .ok_or_else(|| format!("Custom category #{id} was not found."))?;
        let new_tag = derive_short_tag(&new_name);
        if let Some(cat) = self.custom_categories.iter_mut().find(|c| c.id == id) {
            cat.name = new_name.clone();
            cat.short_tag = new_tag;
        }
        for tx in &mut self.transactions {
            if tx
                .custom_category
                .as_deref()
                .is_some_and(|n| n.eq_ignore_ascii_case(&old_name))
            {
                tx.custom_category = Some(new_name.clone());
            }
        }
        for rule in &mut self.category_budgets {
            if rule
                .custom_category
                .as_deref()
                .is_some_and(|n| n.eq_ignore_ascii_case(&old_name))
            {
                rule.custom_category = Some(new_name.clone());
            }
        }
        Ok(())
    }

    pub fn delete_custom_category(&mut self, id: u64) -> bool {
        let Some(pos) = self.custom_categories.iter().position(|c| c.id == id) else {
            return false;
        };
        let removed = self.custom_categories.remove(pos);
        for tx in &mut self.transactions {
            if tx
                .custom_category
                .as_deref()
                .is_some_and(|n| n.eq_ignore_ascii_case(&removed.name))
            {
                tx.custom_category = None;
                tx.category = Category::Other;
            }
        }
        self.category_budgets.retain(|r| {
            !r.custom_category
                .as_deref()
                .is_some_and(|n| n.eq_ignore_ascii_case(&removed.name))
        });
        true
    }

    pub fn set_overall_budget(&mut self, limit_raw: &str) -> Result<(), String> {
        let limit_minor = parse_positive_minor(limit_raw, self.currency)?;
        self.overall_monthly_budget_minor = limit_minor;
        Ok(())
    }

    pub fn sort_transactions_desc(&mut self) {
        self.transactions
            .sort_by(|a, b| b.date.cmp(&a.date).then_with(|| b.id.cmp(&a.id)));
    }

    pub fn add_savings_goal(
        &mut self,
        name: &str,
        target_raw: &str,
        saved_raw: &str,
        target_date: &str,
    ) -> Result<u64, String> {
        let trimmed_name = name.trim();
        if trimmed_name.is_empty() {
            return Err("Goal name cannot be empty.".to_string());
        }
        let target_minor = parse_positive_minor(target_raw, self.currency)?;
        let saved_minor = if saved_raw.trim().is_empty() {
            0
        } else {
            parse_non_negative_minor(saved_raw, self.currency)?
        };
        let normalized_date = if target_date.trim().is_empty() {
            String::new()
        } else {
            validate_iso_date(target_date)?
        };

        let id = self.next_goal_id.max(1);
        self.next_goal_id = id + 1;
        self.savings_goals.push(SavingsGoal {
            id,
            name: trimmed_name.to_string(),
            target_minor,
            saved_minor,
            target_date: normalized_date,
        });
        Ok(id)
    }

    pub fn contribute_to_goal(&mut self, id: u64, delta_minor: i64) -> Result<(), String> {
        let goal = self
            .savings_goals
            .iter_mut()
            .find(|g| g.id == id)
            .ok_or_else(|| format!("Savings goal #{id} was not found."))?;
        goal.saved_minor = goal.saved_minor.saturating_add(delta_minor).max(0);
        Ok(())
    }

    pub fn delete_savings_goal(&mut self, id: u64) -> bool {
        let Some(pos) = self.savings_goals.iter().position(|g| g.id == id) else {
            return false;
        };
        self.savings_goals.remove(pos);
        true
    }
}
