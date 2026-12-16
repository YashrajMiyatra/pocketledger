#[cfg(target_os = "android")]
mod android_bridge;
mod biometric;

use directories::ProjectDirs;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use directories::UserDirs;
use pocketledger_core::{
    available_months, backup_json_string, build_month_calendar, compute_category_breakdown,
    compute_monthly_trend, compute_summary, export_csv, filtered_transactions,
    filtered_transactions_with_filter, import_csv_into_snapshot, restore_snapshot_json,
    seed_demo_snapshot, shift_iso_date_days, step_year_month, today_iso_date, AccountRecord,
    ActivitySort, Category, CategoryFilter, Currency, CustomCategory, GoogleAuthConfig, KindFilter,
    LedgerSnapshot, NewTransactionInput, PocketDb, ProfileRegistry, Recurrence, ThemeMode,
    Transaction, TransactionKind, CATEGORY_COLOR_PALETTE,
};
use slint::{Color, ComponentHandle, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

slint::include_modules!();

struct AppController {
    data_dir: PathBuf,
    db: PocketDb,
    active_account: Option<AccountRecord>,
    profiles: ProfileRegistry,
    ledger: LedgerSnapshot,
    storage_path: PathBuf,
    export_path: PathBuf,
    periods: Vec<Option<String>>,
    period_idx: usize,
    search_query: String,
    kind_filter: KindFilter,
    category_filter: CategoryFilter,
    last_deleted: Option<Transaction>,
    unlocked_profile_id: Option<u64>,
    theme_mode: ThemeMode,
    hide_balances: bool,
    compact_mode: bool,
    show_overview_charts: bool,
    activity_sort: ActivitySort,
    cal_year: i32,
    cal_month: u32,
    #[cfg(target_os = "android")]
    android_app: Option<slint::android::AndroidApp>,
}

impl AppController {
    fn new(data_dir: PathBuf) -> Result<Self, String> {
        let mut db = PocketDb::open_or_migrate(&data_dir).map_err(|e| e.to_string())?;
        let active_account = db.active_account().map_err(|e| e.to_string())?;
        let profiles = db.load_profiles().map_err(|e| e.to_string())?;
        let theme_mode = db.theme_mode().map_err(|e| e.to_string())?;
        let hide_balances = db.hide_balances().map_err(|e| e.to_string())?;
        let compact_mode = db.compact_mode().map_err(|e| e.to_string())?;
        let show_overview_charts = db.show_overview_charts().map_err(|e| e.to_string())?;
        let activity_sort = db.activity_sort().map_err(|e| e.to_string())?;
        let storage_path = db.path().to_path_buf();
        let export_path = default_export_path(&data_dir);
        let mut ledger = db
            .load_ledger(profiles.active_profile_id)
            .map_err(|e| e.to_string())?;
        if ledger.materialize_recurring(&today_iso_date()) > 0 {
            let _ = db.save_ledger(profiles.active_profile_id, &ledger);
        }
        let (cal_year, cal_month) = parse_year_month(&today_iso_date());
        let mut controller = Self {
            data_dir,
            db,
            active_account,
            profiles,
            ledger,
            storage_path,
            export_path,
            periods: Vec::new(),
            period_idx: 0,
            search_query: String::new(),
            kind_filter: KindFilter::All,
            category_filter: CategoryFilter::All,
            last_deleted: None,
            unlocked_profile_id: None,
            theme_mode,
            hide_balances,
            compact_mode,
            show_overview_charts,
            activity_sort,
            cal_year,
            cal_month,
            #[cfg(target_os = "android")]
            android_app: None,
        };
        controller.rebuild_periods(None);
        Ok(controller)
    }

    fn is_locked(&self) -> bool {
        let id = self.profiles.active_profile_id;
        self.profiles.profile_has_pin(id) && self.unlocked_profile_id != Some(id)
    }

    fn reload_active_profile(&mut self) -> Result<(), String> {
        self.storage_path = self.db.path().to_path_buf();
        let mut ledger = self
            .db
            .load_ledger(self.profiles.active_profile_id)
            .map_err(|e| e.to_string())?;
        if ledger.materialize_recurring(&today_iso_date()) > 0 {
            let _ = self
                .db
                .save_ledger(self.profiles.active_profile_id, &ledger);
        }
        self.ledger = ledger;
        self.last_deleted = None;
        self.search_query.clear();
        self.kind_filter = KindFilter::All;
        self.category_filter = CategoryFilter::All;
        self.rebuild_periods(None);
        Ok(())
    }

    fn switch_profile(&mut self, id: u64) -> Result<(), String> {
        self.profiles.switch_profile(id)?;
        self.db.save_profiles(&self.profiles).map_err(|e| e.to_string())?;
        self.reload_active_profile()
    }

    fn create_profile(&mut self, name: &str) -> Result<u64, String> {
        let id = self.profiles.add_profile(name)?;
        self.db.save_profiles(&self.profiles).map_err(|e| e.to_string())?;
        self.unlocked_profile_id = Some(id);
        self.reload_active_profile()?;
        Ok(id)
    }

    fn rename_active_profile(&mut self, name: &str) -> Result<(), String> {
        self.profiles.rename_active_profile(name)?;
        self.db.save_profiles(&self.profiles).map_err(|e| e.to_string())
    }

    fn set_active_pin(&mut self, pin: &str) -> Result<(), String> {
        self.profiles.set_active_profile_pin(pin)?;
        self.db.save_profiles(&self.profiles).map_err(|e| e.to_string())?;
        self.unlocked_profile_id = Some(self.profiles.active_profile_id);
        Ok(())
    }

    fn clear_active_pin(&mut self) -> Result<(), String> {
        self.profiles.clear_active_profile_pin();
        self.db.save_profiles(&self.profiles).map_err(|e| e.to_string())
    }

    fn toggle_active_biometric(&mut self) -> Result<bool, String> {
        let next = !self
            .profiles
            .profile_biometric_enabled(self.profiles.active_profile_id);
        self.profiles.set_active_profile_biometric(next)?;
        self.db.save_profiles(&self.profiles).map_err(|e| e.to_string())?;
        Ok(next)
    }

    fn lock_active_profile(&mut self) {
        if self.profiles.profile_has_pin(self.profiles.active_profile_id) {
            self.unlocked_profile_id = None;
        }
    }

    fn unlock_active_profile(&mut self, pin: &str) -> bool {
        let id = self.profiles.active_profile_id;
        if self.profiles.verify_profile_pin(id, pin) {
            self.unlocked_profile_id = Some(id);
            true
        } else {
            false
        }
    }

    fn unlock_active_by_biometric(&mut self) {
        let id = self.profiles.active_profile_id;
        if self.profiles.profile_has_pin(id) {
            self.unlocked_profile_id = Some(id);
        }
    }

    fn delete_active_profile(&mut self) -> Result<(), String> {
        let id = self.profiles.active_profile_id;
        self.profiles.delete_profile(&self.data_dir, id)?;
        self.db.save_profiles(&self.profiles).map_err(|e| e.to_string())?;
        self.reload_active_profile()
    }

    fn delete_with_undo(&mut self, id: u64) -> Option<String> {
        let active = self.current_period().map(str::to_string);
        let tx = self.ledger.take_transaction(id)?;
        let title = tx.title.clone();
        self.last_deleted = Some(tx);
        let _ = self.persist();
        self.rebuild_periods(active);
        Some(title)
    }

    fn undo_last_delete(&mut self) -> bool {
        let Some(tx) = self.last_deleted.take() else {
            return false;
        };
        let month = tx.month_key().to_string();
        self.ledger.restore_transaction(tx);
        let _ = self.persist();
        self.rebuild_periods(Some(month));
        true
    }

    fn submit_entry_with_custom(
        &mut self,
        editing_id: Option<u64>,
        input: NewTransactionInput,
        custom_category: Option<String>,
    ) -> Result<(), String> {
        let target_month = input.date.trim().get(0..7).map(str::to_string);
        let id = match editing_id {
            Some(id) => {
                self.ledger.update_transaction(id, input)?;
                id
            }
            None => self.ledger.add_transaction(input)?,
        };
        self.ledger
            .set_transaction_custom_category(id, custom_category);
        let _ = self.ledger.materialize_recurring(&today_iso_date());
        self.persist()
            .map_err(|err| format!("Save failed: {err}"))?;
        self.rebuild_periods(target_month);
        Ok(())
    }

    fn current_period(&self) -> Option<&str> {
        self.periods
            .get(self.period_idx)
            .and_then(|p| p.as_deref())
    }

    fn period_label(&self) -> String {
        self.current_period().unwrap_or("All Time").to_string()
    }

    fn rebuild_periods(&mut self, preferred: Option<String>) {
        let mut list: Vec<Option<String>> = available_months(&self.ledger)
            .into_iter()
            .map(Some)
            .collect();
        list.push(None); // "All Time" at the end
        self.periods = list;

        if let Some(target) = preferred {
            if let Some(pos) = self
                .periods
                .iter()
                .position(|p| p.as_deref() == Some(target.as_str()))
            {
                self.period_idx = pos;
                return;
            }
        }
        self.period_idx = 0;
    }

    fn persist(&mut self) -> Result<(), String> {
        self.db
            .save_ledger(self.profiles.active_profile_id, &self.ledger)
            .map_err(|e| e.to_string())
    }
}

fn color_from_rgb(rgb: (u8, u8, u8)) -> Color {
    Color::from_rgb_u8(rgb.0, rgb.1, rgb.2)
}

fn map_tx_item(
    tx: &Transaction,
    custom_categories: &[CustomCategory],
    currency: Currency,
) -> TxItem {
    let rec_label = match tx.recurrence {
        Recurrence::None => "",
        Recurrence::Weekly => "Weekly",
        Recurrence::Monthly => "Monthly",
    };
    let (cat_label, cat_tag, cat_rgb) = tx.resolved_category_meta(custom_categories);
    TxItem {
        id: tx.id as i32,
        title: SharedString::from(tx.title.as_str()),
        category_label: SharedString::from(cat_label),
        category_tag: SharedString::from(cat_tag),
        category_color: color_from_rgb(cat_rgb),
        date: SharedString::from(tx.date.as_str()),
        amount_text: SharedString::from(currency.format_signed_minor(tx.amount_minor, tx.kind)),
        is_income: tx.kind == TransactionKind::Income,
        note: SharedString::from(tx.note.as_str()),
        recurrence_label: SharedString::from(rec_label),
    }
}

struct CategoryOption {
    label: String,
    color_rgb: (u8, u8, u8),
    filter: CategoryFilter,
    builtin: Category,
    custom_name: Option<String>,
    is_income: bool,
}

fn all_category_options(ledger: &LedgerSnapshot) -> Vec<CategoryOption> {
    let mut list: Vec<CategoryOption> = Category::ALL
        .iter()
        .map(|&cat| CategoryOption {
            label: cat.label().to_string(),
            color_rgb: cat.color_rgb(),
            filter: CategoryFilter::Builtin(cat),
            builtin: cat,
            custom_name: None,
            is_income: matches!(cat, Category::Salary | Category::Freelance),
        })
        .collect();
    for c in &ledger.custom_categories {
        list.push(CategoryOption {
            label: c.name.clone(),
            color_rgb: c.color_rgb,
            filter: CategoryFilter::Custom(c.name.clone()),
            builtin: Category::Other,
            custom_name: Some(c.name.clone()),
            is_income: c.is_income,
        });
    }
    list
}

fn category_filter_index(ledger: &LedgerSnapshot, filter: &CategoryFilter) -> i32 {
    if matches!(filter, CategoryFilter::All) {
        return -1;
    }
    all_category_options(ledger)
        .iter()
        .position(|opt| &opt.filter == filter)
        .map(|i| i as i32)
        .unwrap_or(-1)
}

fn tx_category_index(ledger: &LedgerSnapshot, tx: &Transaction) -> usize {
    if let Some(custom) = tx.custom_category.as_deref() {
        let target = CategoryFilter::Custom(custom.to_string());
        if let Some(idx) = all_category_options(ledger)
            .iter()
            .position(|o| match (&o.filter, &target) {
                (CategoryFilter::Custom(a), CategoryFilter::Custom(b)) => {
                    a.eq_ignore_ascii_case(b)
                }
                _ => false,
            })
        {
            return idx;
        }
    }
    tx.category.index()
}

fn build_color_swatches(selected_idx: usize) -> ModelRc<OptionChip> {
    let chips: Vec<OptionChip> = CATEGORY_COLOR_PALETTE
        .iter()
        .enumerate()
        .map(|(idx, &rgb)| OptionChip {
            index: idx as i32,
            label: SharedString::from(""),
            selected: idx == selected_idx,
            accent: color_from_rgb(rgb),
        })
        .collect();
    ModelRc::new(VecModel::from(chips))
}

fn parse_year_month(date_iso: &str) -> (i32, u32) {
    let mut parts = date_iso.trim().split('-');
    let year = parts
        .next()
        .and_then(|s| s.parse::<i32>().ok())
        .filter(|y| (1900..=2100).contains(y));
    let month = parts
        .next()
        .and_then(|s| s.parse::<u32>().ok())
        .filter(|m| (1..=12).contains(m));
    if let (Some(y), Some(m)) = (year, month) {
        (y, m)
    } else {
        let today = today_iso_date();
        let mut t = today.split('-');
        let ty = t.next().and_then(|s| s.parse().ok()).unwrap_or(2026);
        let tm = t.next().and_then(|s| s.parse().ok()).unwrap_or(12);
        (ty, tm)
    }
}

fn sync_calendar(ui: &MainWindow, ctrl: &AppController) {
    let selected_date = ui.get_form_date().to_string();
    let today = today_iso_date();
    let cal = build_month_calendar(ctrl.cal_year, ctrl.cal_month);
    ui.set_calendar_month_title(SharedString::from(cal.title));
    let cells: Vec<CalendarDayCell> = cal
        .cells
        .into_iter()
        .map(|cell| CalendarDayCell {
            day: cell.day as i32,
            selected: !cell.date_iso.is_empty() && cell.date_iso == selected_date.trim(),
            is_today: !cell.date_iso.is_empty() && cell.date_iso == today,
            date_iso: SharedString::from(cell.date_iso),
        })
        .collect();
    ui.set_calendar_cells(ModelRc::new(VecModel::from(cells)));
}

fn build_currency_chips(active: Currency) -> ModelRc<OptionChip> {
    let chips: Vec<OptionChip> = Currency::ALL
        .iter()
        .enumerate()
        .map(|(idx, &c)| OptionChip {
            index: idx as i32,
            label: SharedString::from(format!("{} {}", c.code(), c.symbol())),
            selected: c == active,
            accent: Color::from_rgb_u8(56, 189, 248),
        })
        .collect();
    ModelRc::new(VecModel::from(chips))
}

fn build_activity_category_chips(
    ledger: &LedgerSnapshot,
    selected: &CategoryFilter,
) -> ModelRc<OptionChip> {
    let opts = all_category_options(ledger);
    let mut chips = Vec::with_capacity(opts.len() + 1);
    chips.push(OptionChip {
        index: -1,
        label: SharedString::from("All Categories"),
        selected: matches!(selected, CategoryFilter::All),
        accent: Color::from_rgb_u8(56, 189, 248),
    });
    for (idx, opt) in opts.into_iter().enumerate() {
        let is_selected = match (selected, &opt.filter) {
            (CategoryFilter::Builtin(a), CategoryFilter::Builtin(b)) => a == b,
            (CategoryFilter::Custom(a), CategoryFilter::Custom(b)) => a.eq_ignore_ascii_case(b),
            _ => false,
        };
        chips.push(OptionChip {
            index: idx as i32,
            label: SharedString::from(opt.label),
            selected: is_selected,
            accent: color_from_rgb(opt.color_rgb),
        });
    }
    ModelRc::new(VecModel::from(chips))
}

fn build_category_chips(ledger: &LedgerSnapshot, selected_idx: usize) -> ModelRc<OptionChip> {
    let chips: Vec<OptionChip> = all_category_options(ledger)
        .into_iter()
        .enumerate()
        .map(|(idx, opt)| OptionChip {
            index: idx as i32,
            label: SharedString::from(opt.label),
            selected: idx == selected_idx,
            accent: color_from_rgb(opt.color_rgb),
        })
        .collect();
    ModelRc::new(VecModel::from(chips))
}

fn build_profile_chips(profiles: &ProfileRegistry) -> ModelRc<OptionChip> {
    let chips: Vec<OptionChip> = profiles
        .profiles
        .iter()
        .map(|p| OptionChip {
            index: p.id as i32,
            label: SharedString::from(p.name.as_str()),
            selected: p.id == profiles.active_profile_id,
            accent: Color::from_rgb_u8(56, 189, 248),
        })
        .collect();
    ModelRc::new(VecModel::from(chips))
}

fn sync_budget_editor(ui: &MainWindow, ctrl: &AppController) {
    let opts = all_category_options(&ctrl.ledger);
    let idx = ui.get_selected_budget_category().max(0) as usize;
    let opt = opts.get(idx);
    let label = opt
        .map(|o| o.label.clone())
        .unwrap_or_else(|| Category::Food.label().to_string());
    ui.set_selected_budget_category_label(SharedString::from(label.as_str()));

    let limit = match opt.and_then(|o| o.custom_name.as_deref()) {
        Some(custom_name) => ctrl
            .ledger
            .category_budgets
            .iter()
            .find(|b| {
                b.custom_category
                    .as_deref()
                    .is_some_and(|n| n.eq_ignore_ascii_case(custom_name))
            })
            .map(|b| b.monthly_limit_minor)
            .unwrap_or(0),
        None => {
            let builtin = opt.map(|o| o.builtin).unwrap_or(Category::Food);
            ctrl.ledger
                .category_budgets
                .iter()
                .find(|b| b.custom_category.is_none() && b.category == builtin)
                .map(|b| b.monthly_limit_minor)
                .unwrap_or(0)
        }
    };
    ui.set_budget_limit_input(SharedString::from(
        ctrl.ledger.currency.format_editable_minor(limit),
    ));
}

fn sync_ui(ui: &MainWindow, ctrl: &AppController) {
    let cur = ctrl.ledger.currency;
    let period = ctrl.current_period();
    let summary = compute_summary(&ctrl.ledger, period);

    ui.set_period_label(SharedString::from(ctrl.period_label()));
    ui.set_net_balance_text(SharedString::from(cur.format_minor(summary.net_balance_minor)));
    ui.set_total_income_text(SharedString::from(cur.format_minor(summary.total_income_minor)));
    ui.set_total_expense_text(SharedString::from(cur.format_minor(summary.total_expense_minor)));
    ui.set_budget_ratio(summary.budget_ratio);
    ui.set_over_budget(summary.over_budget);
    ui.set_budget_percent_text(SharedString::from(format!(
        "{:.0}%",
        (summary.budget_ratio * 100.0).max(0.0)
    )));
    let budget_status = if summary.budget_remaining_minor >= 0 {
        format!("{} left", cur.format_minor(summary.budget_remaining_minor))
    } else {
        format!("{} over", cur.format_minor(summary.budget_remaining_minor.abs()))
    };
    ui.set_budget_status_text(SharedString::from(budget_status));
    let savings_text = if summary.total_income_minor <= 0 {
        "No income yet".to_string()
    } else if summary.savings_rate_percent >= 0.0 {
        format!("{:.0}% saved", summary.savings_rate_percent)
    } else {
        format!("{:.0}% overspent", summary.savings_rate_percent.abs())
    };
    ui.set_savings_rate_text(SharedString::from(savings_text));
    let active_profile_name = ctrl.profiles.active_profile().name.clone();
    ui.set_active_profile_name(SharedString::from(active_profile_name.as_str()));
    ui.set_transaction_count_text(SharedString::from(format!(
        "{} · {} entries · {}",
        active_profile_name,
        summary.transaction_count,
        ctrl.period_label()
    )));

    // Recent transactions (period-filtered, top 5)
    let period_txs = filtered_transactions(&ctrl.ledger, period, KindFilter::All, "");
    let recent: Vec<TxItem> = period_txs
        .iter()
        .take(5)
        .map(|tx| map_tx_item(tx, &ctrl.ledger.custom_categories, cur))
        .collect();
    ui.set_recent_transactions(ModelRc::new(VecModel::from(recent)));

    // Activity tab filtered transactions
    let mut filtered = filtered_transactions_with_filter(
        &ctrl.ledger,
        period,
        ctrl.kind_filter,
        &ctrl.category_filter,
        &ctrl.search_query,
    );
    match ctrl.activity_sort {
        ActivitySort::Newest => {}
        ActivitySort::Highest => {
            filtered.sort_by(|a, b| b.amount_minor.cmp(&a.amount_minor).then_with(|| b.date.cmp(&a.date)));
        }
        ActivitySort::Oldest => {
            filtered.sort_by(|a, b| a.date.cmp(&b.date).then_with(|| a.id.cmp(&b.id)));
        }
    }
    ui.set_category_filter(category_filter_index(&ctrl.ledger, &ctrl.category_filter));
    ui.set_activity_category_chips(build_activity_category_chips(
        &ctrl.ledger,
        &ctrl.category_filter,
    ));
    let filtered_net_minor: i64 = filtered.iter().fold(0i64, |acc, tx| match tx.kind {
        TransactionKind::Income => acc.saturating_add(tx.amount_minor),
        TransactionKind::Expense => acc.saturating_sub(tx.amount_minor),
    });
    let activity_summary = if filtered.is_empty() {
        String::new()
    } else {
        format!(
            "{} shown · {} net",
            filtered.len(),
            cur.format_minor(filtered_net_minor)
        )
    };
    ui.set_activity_summary_text(SharedString::from(activity_summary));
    let filtered_items: Vec<TxItem> = filtered
        .into_iter()
        .map(|tx| map_tx_item(tx, &ctrl.ledger.custom_categories, cur))
        .collect();
    ui.set_filtered_transactions(ModelRc::new(VecModel::from(filtered_items)));

    // Undo banner
    let undo_text = ctrl
        .last_deleted
        .as_ref()
        .map(|tx| format!("Deleted \"{}\"", tx.title))
        .unwrap_or_default();
    ui.set_undo_banner_text(SharedString::from(undo_text));

    // Category breakdown
    let all_opts = all_category_options(&ctrl.ledger);
    let breakdown = compute_category_breakdown(&ctrl.ledger, period);
    let budget_items: Vec<CategoryBudgetItem> = breakdown
        .into_iter()
        .map(|b| {
            let idx = if let Some(ref cname) = b.custom_name {
                all_opts
                    .iter()
                    .position(|o| {
                        o.custom_name
                            .as_deref()
                            .is_some_and(|n| n.eq_ignore_ascii_case(cname))
                    })
                    .unwrap_or(Category::Other.index())
            } else {
                b.category.index()
            };
            CategoryBudgetItem {
                category_index: idx as i32,
                label: SharedString::from(b.label),
                tag: SharedString::from(b.short_tag),
                accent: color_from_rgb(b.color_rgb),
                spent_text: SharedString::from(cur.format_minor(b.spent_minor)),
                limit_text: SharedString::from(cur.format_minor(b.limit_minor)),
                percent_text: SharedString::from(format!("{:.0}%", (b.ratio * 100.0).max(0.0))),
                ratio: b.ratio,
                share_ratio: b.share_ratio,
                share_percent_text: SharedString::from(format!(
                    "{:.0}%",
                    (b.share_ratio * 100.0).max(0.0)
                )),
                over_budget: b.over_budget,
            }
        })
        .collect();
    ui.set_category_budgets(ModelRc::new(VecModel::from(budget_items)));

    // Custom categories & color swatches
    let custom_cat_items: Vec<CustomCategoryItem> = ctrl
        .ledger
        .custom_categories
        .iter()
        .map(|cc| CustomCategoryItem {
            id: cc.id as i32,
            name: SharedString::from(cc.name.as_str()),
            tag: SharedString::from(cc.short_tag.as_str()),
            accent: color_from_rgb(cc.color_rgb),
            is_income: cc.is_income,
        })
        .collect();
    ui.set_custom_categories(ModelRc::new(VecModel::from(custom_cat_items)));
    ui.set_category_color_swatches(build_color_swatches(
        ui.get_custom_category_color().max(0) as usize,
    ));

    // 4-month cashflow trend
    let trend_points = compute_monthly_trend(&ctrl.ledger, period, 4);
    let trend_items: Vec<TrendMonthItem> = trend_points
        .into_iter()
        .map(|pt| {
            let net_minor = pt.income_minor.saturating_sub(pt.expense_minor);
            TrendMonthItem {
                label: SharedString::from(pt.label),
                income_text: SharedString::from(cur.format_minor(pt.income_minor)),
                expense_text: SharedString::from(cur.format_minor(pt.expense_minor)),
                net_text: SharedString::from(cur.format_minor(net_minor)),
                income_ratio: pt.income_ratio,
                expense_ratio: pt.expense_ratio,
                positive_net: net_minor >= 0,
            }
        })
        .collect();
    ui.set_trend_months(ModelRc::new(VecModel::from(trend_items)));

    // Savings goals
    let goal_step = goal_deposit_step_minor(cur);
    ui.set_goal_step_label(SharedString::from(format!("+{}", cur.format_minor(goal_step))));
    let goal_items: Vec<SavingsGoalItem> = ctrl
        .ledger
        .savings_goals
        .iter()
        .map(|g| {
            let ratio = g.progress_ratio();
            SavingsGoalItem {
                id: g.id as i32,
                name: SharedString::from(g.name.as_str()),
                saved_text: SharedString::from(cur.format_minor(g.saved_minor)),
                target_text: SharedString::from(cur.format_minor(g.target_minor)),
                percent_text: SharedString::from(format!("{:.0}%", (ratio * 100.0).max(0.0))),
                target_date: SharedString::from(g.target_date.as_str()),
                ratio,
                completed: g.saved_minor >= g.target_minor && g.target_minor > 0,
            }
        })
        .collect();
    ui.set_savings_goals(ModelRc::new(VecModel::from(goal_items)));

    // Active recurring schedules
    let recurring_items: Vec<RecurringItem> = ctrl
        .ledger
        .active_recurring()
        .into_iter()
        .map(|tx| {
            let is_income = tx.kind == TransactionKind::Income;
            RecurringItem {
                id: tx.id as i32,
                title: SharedString::from(tx.title.as_str()),
                category_label: SharedString::from(tx.category.label()),
                category_tag: SharedString::from(tx.category.short_tag()),
                category_color: color_from_rgb(tx.category.color_rgb()),
                recurrence_label: SharedString::from(tx.recurrence.label()),
                next_due_date: SharedString::from(tx.next_due_date.as_deref().unwrap_or("")),
                amount_text: SharedString::from(cur.format_signed_minor(tx.amount_minor, tx.kind)),
                is_income,
            }
        })
        .collect();
    ui.set_recurring_items(ModelRc::new(VecModel::from(recurring_items)));

    // Settings, Account, profiles & chips
    match &ctrl.active_account {
        Some(acc) => {
            ui.set_is_account_signed_in(true);
            let tag = if acc.provider == "google" { "Google" } else { "Email" };
            let initial = acc
                .name
                .trim()
                .chars()
                .next()
                .map(|c| c.to_ascii_uppercase().to_string())
                .unwrap_or_else(|| "U".to_string());
            ui.set_account_avatar_tag(SharedString::from(initial));
            ui.set_active_account_label(SharedString::from(acc.name.as_str()));
            ui.set_account_subtitle_text(SharedString::from(format!("{} · {tag}", acc.email)));
        }
        None => {
            ui.set_is_account_signed_in(false);
            ui.set_account_avatar_tag(SharedString::from("G"));
            ui.set_active_account_label(SharedString::from("Guest Mode"));
            ui.set_account_subtitle_text(SharedString::from("Local SQLite · Offline session"));
        }
    }
    if let Ok((acc_count, tx_count)) = ctrl.db.stats_summary() {
        ui.set_db_stats_text(SharedString::from(format!(
            "SQLite DB: {acc_count} account(s) · {tx_count} stored transaction(s)"
        )));
    }
    ui.set_profile_chips(build_profile_chips(&ctrl.profiles));
    ui.set_rename_profile_input(SharedString::from(active_profile_name.as_str()));
    let active_id = ctrl.profiles.active_profile_id;
    ui.set_active_profile_has_pin(ctrl.profiles.profile_has_pin(active_id));
    ui.set_active_profile_biometric(ctrl.profiles.profile_biometric_enabled(active_id));
    #[cfg(target_os = "android")]
    let bio_avail = biometric::is_available(ctrl.android_app.as_ref());
    #[cfg(not(target_os = "android"))]
    let bio_avail = biometric::is_available(None);
    ui.set_biometric_available(bio_avail);
    ui.set_is_profile_locked(ctrl.is_locked());
    ui.set_can_delete_profile(ctrl.profiles.profiles.len() > 1);
    ui.set_currency_chips(build_currency_chips(cur));
    ui.set_overall_budget_input(SharedString::from(
        cur.format_editable_minor(ctrl.ledger.overall_monthly_budget_minor),
    ));
    ui.set_storage_path_text(SharedString::from(ctrl.storage_path.display().to_string()));
    ui.set_theme_mode(ctrl.theme_mode.index());
    ui.set_hide_balances(ctrl.hide_balances);
    ui.set_compact_mode(ctrl.compact_mode);
    ui.set_show_overview_charts(ctrl.show_overview_charts);
    ui.set_activity_sort(ctrl.activity_sort.index());
    ui.global::<Palette>()
        .set_theme_mode(ctrl.theme_mode.index());
    #[cfg(target_os = "android")]
    if let Some(app) = ctrl.android_app.as_ref() {
        if let Ok(is_dark) = android_bridge::is_system_dark_mode(app) {
            let palette = ui.global::<Palette>();
            palette.set_has_native_dark(true);
            palette.set_native_dark(is_dark);
        }
    }
}

pub fn default_data_dir() -> PathBuf {
    if let Some(proj) = ProjectDirs::from("com", "pocketledger", "PocketLedger") {
        proj.data_local_dir().to_path_buf()
    } else {
        std::env::temp_dir().join("pocketledger")
    }
}

fn goal_deposit_step_minor(_currency: Currency) -> i64 {
    // 5,000 minor units = $50.00 (2-decimal currencies) or ¥5,000 (0-decimal JPY)
    5_000
}

fn default_export_path(data_dir: &std::path::Path) -> PathBuf {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    if let Some(user_dirs) = UserDirs::new() {
        if let Some(downloads) = user_dirs.download_dir() {
            return downloads.join("pocketledger_export.csv");
        }
    }
    data_dir.join("pocketledger_export.csv")
}

fn share_exported_payload(
    _ctrl: &AppController,
    local_path: &std::path::Path,
    _file_name: &str,
    _mime_type: &str,
    _payload: &str,
    prefix: &str,
) -> String {
    #[cfg(target_os = "android")]
    if let Some(app) = _ctrl.android_app.as_ref() {
        return match android_bridge::share_and_save_file(app, _file_name, _mime_type, _payload) {
            Ok(status) => format!("{prefix}. {status}"),
            Err(err) => format!("{prefix} internally ({err})"),
        };
    }
    format!("{prefix} to {}", local_path.display())
}

pub fn build_ui(data_dir: PathBuf) -> Result<MainWindow, String> {
    build_ui_with_android_app(
        data_dir,
        #[cfg(target_os = "android")]
        None,
    )
}

fn build_ui_with_android_app(
    data_dir: PathBuf,
    #[cfg(target_os = "android")] android_app: Option<slint::android::AndroidApp>,
) -> Result<MainWindow, String> {
    #[cfg_attr(not(target_os = "android"), allow(unused_mut))]
    let mut initial_ctrl = AppController::new(data_dir)?;
    #[cfg(target_os = "android")]
    {
        initial_ctrl.android_app = android_app;
    }
    let controller = Rc::new(RefCell::new(initial_ctrl));
    let ui = MainWindow::new().map_err(|e| e.to_string())?;

    if cfg!(target_os = "ios") {
        ui.set_safe_top(12.0);
        ui.set_safe_bottom(12.0);
    }

    ui.set_selected_budget_category(Category::Food.index() as i32);
    ui.set_form_category_index(Category::Food.index() as i32);
    {
        let ctrl = controller.borrow();
        ui.set_form_category_chips(build_category_chips(&ctrl.ledger, Category::Food.index()));
        ui.set_show_auth_page(ctrl.active_account.is_none());
        sync_ui(&ui, &ctrl);
        sync_budget_editor(&ui, &ctrl);
    }

    // Account Sign Up / Sign In / Google / Guest callbacks
    {
        let ctrl = Rc::clone(&controller);
        let ui_weak = ui.as_weak();
        ui.on_submit_auth(move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let is_signup = ui.get_auth_is_signup();
            let name = ui.get_auth_name_input().to_string();
            let email = ui.get_auth_email_input().to_string();
            let password = ui.get_auth_password_input().to_string();
            let mut c = ctrl.borrow_mut();
            let res = if is_signup {
                c.db.sign_up_email(&name, &email, &password)
            } else {
                c.db.sign_in_email(&email, &password)
            };
            match res {
                Ok(acc) => {
                    c.active_account = Some(acc);
                    ui.set_auth_error(SharedString::from(""));
                    ui.set_auth_password_input(SharedString::from(""));
                    ui.set_show_auth_page(false);
                    sync_ui(&ui, &c);
                }
                Err(err) => {
                    ui.set_auth_error(SharedString::from(err));
                }
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        ui.on_continue_with_google(move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let cfg = GoogleAuthConfig::from_env();
            if cfg.is_configured() {
                ui.set_auth_error(SharedString::from(
                    "Google OAuth client detected; connect Supabase/OAuth PKCE redirect handler in Phase 2.",
                ));
            } else {
                ui.set_auth_error(SharedString::from(
                    "Google Sign-In needs a Google OAuth Client ID (Phase 2 cloud setup). Use Email Sign-Up or Continue Offline for now.",
                ));
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        ui.on_continue_as_guest(move || {
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_auth_error(SharedString::from(""));
                ui.set_show_auth_page(false);
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        ui.on_open_auth_page(move || {
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_auth_error(SharedString::from(""));
                ui.set_show_auth_page(true);
            }
        });
    }
    {
        let ctrl = Rc::clone(&controller);
        let ui_weak = ui.as_weak();
        ui.on_sign_out_account(move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let mut c = ctrl.borrow_mut();
            let _ = c.db.sign_out();
            c.active_account = None;
            ui.set_auth_password_input(SharedString::from(""));
            ui.set_auth_error(SharedString::from(""));
            ui.set_auth_is_signup(false);
            ui.set_show_auth_page(true);
            sync_ui(&ui, &c);
        });
    }

    // Period switching
    {
        let ctrl = Rc::clone(&controller);
        let ui_weak = ui.as_weak();
        ui.on_prev_period(move || {
            let mut c = ctrl.borrow_mut();
            if c.period_idx + 1 < c.periods.len() {
                c.period_idx += 1;
            }
            if let Some(ui) = ui_weak.upgrade() {
                sync_ui(&ui, &c);
            }
        });
    }
    {
        let ctrl = Rc::clone(&controller);
        let ui_weak = ui.as_weak();
        ui.on_next_period(move || {
            let mut c = ctrl.borrow_mut();
            if c.period_idx > 0 {
                c.period_idx -= 1;
            }
            if let Some(ui) = ui_weak.upgrade() {
                sync_ui(&ui, &c);
            }
        });
    }

    // Search & kind filter
    {
        let ctrl = Rc::clone(&controller);
        let ui_weak = ui.as_weak();
        ui.on_search_changed(move |query| {
            let mut c = ctrl.borrow_mut();
            c.search_query = query.to_string();
            if let Some(ui) = ui_weak.upgrade() {
                sync_ui(&ui, &c);
            }
        });
    }
    {
        let ctrl = Rc::clone(&controller);
        let ui_weak = ui.as_weak();
        ui.on_kind_filter_changed(move |kind| {
            let mut c = ctrl.borrow_mut();
            c.kind_filter = KindFilter::from_index(kind);
            if let Some(ui) = ui_weak.upgrade() {
                sync_ui(&ui, &c);
            }
        });
    }
    {
        let ctrl = Rc::clone(&controller);
        let ui_weak = ui.as_weak();
        ui.on_category_filter_changed(move |cat_idx| {
            let mut c = ctrl.borrow_mut();
            c.category_filter = if cat_idx >= 0 {
                all_category_options(&c.ledger)
                    .get(cat_idx as usize)
                    .map(|o| o.filter.clone())
                    .unwrap_or(CategoryFilter::All)
            } else {
                CategoryFilter::All
            };
            if let Some(ui) = ui_weak.upgrade() {
                sync_ui(&ui, &c);
            }
        });
    }
    {
        let ctrl = Rc::clone(&controller);
        let ui_weak = ui.as_weak();
        ui.on_open_category_activity(move |cat_idx| {
            let mut c = ctrl.borrow_mut();
            c.category_filter = if cat_idx >= 0 {
                all_category_options(&c.ledger)
                    .get(cat_idx as usize)
                    .map(|o| o.filter.clone())
                    .unwrap_or(CategoryFilter::All)
            } else {
                CategoryFilter::All
            };
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_active_tab(1);
                sync_ui(&ui, &c);
            }
        });
    }
    {
        let ctrl = Rc::clone(&controller);
        let ui_weak = ui.as_weak();
        ui.on_stop_recurring(move |id| {
            if id < 0 {
                return;
            }
            let mut c = ctrl.borrow_mut();
            if c.ledger.stop_recurrence(id as u64).is_ok() {
                let _ = c.persist();
                if let Some(ui) = ui_weak.upgrade() {
                    ui.set_goal_feedback_error(false);
                    ui.set_goal_feedback(SharedString::from("Stopped recurring schedule."));
                    sync_ui(&ui, &c);
                }
            }
        });
    }
    {
        let ctrl = Rc::clone(&controller);
        let ui_weak = ui.as_weak();
        ui.on_run_due_recurring(move || {
            let mut c = ctrl.borrow_mut();
            let generated = c.ledger.materialize_recurring(&today_iso_date());
            if generated > 0 {
                let _ = c.persist();
                c.rebuild_periods(None);
            }
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_goal_feedback_error(false);
                let msg = if generated > 0 {
                    format!("Posted {generated} due recurring entry(s).")
                } else {
                    "All recurring schedules are up to date.".to_string()
                };
                ui.set_goal_feedback(SharedString::from(msg));
                sync_ui(&ui, &c);
            }
        });
    }

    // Delete & Undo transaction
    {
        let ctrl = Rc::clone(&controller);
        let ui_weak = ui.as_weak();
        ui.on_delete_transaction(move |id| {
            if id < 0 {
                return;
            }
            let mut c = ctrl.borrow_mut();
            if c.delete_with_undo(id as u64).is_some() {
                if let Some(ui) = ui_weak.upgrade() {
                    sync_ui(&ui, &c);
                }
            }
        });
    }
    {
        let ctrl = Rc::clone(&controller);
        let ui_weak = ui.as_weak();
        ui.on_undo_delete(move || {
            let mut c = ctrl.borrow_mut();
            if c.undo_last_delete() {
                if let Some(ui) = ui_weak.upgrade() {
                    sync_ui(&ui, &c);
                }
            }
        });
    }
    {
        let ctrl = Rc::clone(&controller);
        let ui_weak = ui.as_weak();
        ui.on_dismiss_undo(move || {
            let mut c = ctrl.borrow_mut();
            c.last_deleted = None;
            if let Some(ui) = ui_weak.upgrade() {
                sync_ui(&ui, &c);
            }
        });
    }

    // Add / Edit Transaction modal & calendar picker
    fn open_new_tx_modal(ui: &MainWindow, c: &mut AppController, is_income: bool) {
        let today = today_iso_date();
        let (y, m) = parse_year_month(&today);
        c.cal_year = y;
        c.cal_month = m;
        let default_cat = if is_income {
            Category::Salary
        } else {
            Category::Food
        };
        ui.set_editing_tx_id(-1);
        ui.set_form_is_income(is_income);
        ui.set_form_title(SharedString::from(""));
        ui.set_form_amount(SharedString::from(""));
        ui.set_form_date(SharedString::from(today));
        ui.set_form_note(SharedString::from(""));
        ui.set_form_error(SharedString::from(""));
        ui.set_form_recurrence(0);
        ui.set_form_category_index(default_cat.index() as i32);
        ui.set_form_category_chips(build_category_chips(&c.ledger, default_cat.index()));
        ui.set_show_calendar_picker(false);
        sync_calendar(ui, c);
        ui.set_show_add_modal(true);
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl = Rc::clone(&controller);
        ui.on_open_add_modal(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let mut c = ctrl.borrow_mut();
                open_new_tx_modal(&ui, &mut c, false);
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl = Rc::clone(&controller);
        ui.on_open_add_modal_with_kind(move |is_income| {
            if let Some(ui) = ui_weak.upgrade() {
                let mut c = ctrl.borrow_mut();
                open_new_tx_modal(&ui, &mut c, is_income);
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl = Rc::clone(&controller);
        ui.on_open_edit_modal(move |id| {
            if id < 0 {
                return;
            }
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let mut c = ctrl.borrow_mut();
            let Some(tx) = c.ledger.get_transaction(id as u64).cloned() else {
                return;
            };
            let (y, m) = parse_year_month(&tx.date);
            c.cal_year = y;
            c.cal_month = m;
            let cat_idx = tx_category_index(&c.ledger, &tx);
            ui.set_editing_tx_id(id);
            ui.set_form_is_income(tx.kind == TransactionKind::Income);
            ui.set_form_title(SharedString::from(tx.title.as_str()));
            ui.set_form_amount(SharedString::from(
                c.ledger.currency.format_editable_minor(tx.amount_minor),
            ));
            ui.set_form_date(SharedString::from(tx.date.as_str()));
            ui.set_form_note(SharedString::from(tx.note.as_str()));
            ui.set_form_error(SharedString::from(""));
            ui.set_form_recurrence(tx.recurrence.index());
            ui.set_form_category_index(cat_idx as i32);
            ui.set_form_category_chips(build_category_chips(&c.ledger, cat_idx));
            ui.set_show_calendar_picker(false);
            sync_calendar(&ui, &c);
            ui.set_show_add_modal(true);
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl = Rc::clone(&controller);
        ui.on_toggle_calendar_picker(move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let next = !ui.get_show_calendar_picker();
            if next {
                let (y, m) = parse_year_month(&ui.get_form_date());
                let mut c = ctrl.borrow_mut();
                c.cal_year = y;
                c.cal_month = m;
                sync_calendar(&ui, &c);
            }
            ui.set_show_calendar_picker(next);
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl = Rc::clone(&controller);
        ui.on_step_calendar_month(move |delta| {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let mut c = ctrl.borrow_mut();
            let (ny, nm) = step_year_month(c.cal_year, c.cal_month, delta);
            c.cal_year = ny;
            c.cal_month = nm;
            sync_calendar(&ui, &c);
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl = Rc::clone(&controller);
        ui.on_select_calendar_day(move |date_iso| {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            ui.set_form_date(date_iso);
            ui.set_show_calendar_picker(false);
            let c = ctrl.borrow();
            sync_calendar(&ui, &c);
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl = Rc::clone(&controller);
        ui.on_shift_form_date(move |delta| {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let shifted = shift_iso_date_days(&ui.get_form_date(), delta as i64);
            let (y, m) = parse_year_month(&shifted);
            ui.set_form_date(SharedString::from(shifted));
            let mut c = ctrl.borrow_mut();
            c.cal_year = y;
            c.cal_month = m;
            sync_calendar(&ui, &c);
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl = Rc::clone(&controller);
        ui.on_set_form_date_today(move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let today = today_iso_date();
            let (y, m) = parse_year_month(&today);
            ui.set_form_date(SharedString::from(today));
            let mut c = ctrl.borrow_mut();
            c.cal_year = y;
            c.cal_month = m;
            sync_calendar(&ui, &c);
        });
    }
    {
        let ctrl = Rc::clone(&controller);
        let ui_weak = ui.as_weak();
        ui.on_toggle_form_kind(move |is_income| {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            if ui.get_editing_tx_id() >= 0 {
                return;
            }
            let c = ctrl.borrow();
            let opts = all_category_options(&c.ledger);
            let cur_idx = ui.get_form_category_index().max(0) as usize;
            let cur_is_income = opts.get(cur_idx).is_some_and(|o| o.is_income);
            if is_income != cur_is_income {
                let target_cat = if is_income { Category::Salary } else { Category::Food };
                let idx = target_cat.index();
                ui.set_form_category_index(idx as i32);
                ui.set_form_category_chips(build_category_chips(&c.ledger, idx));
            }
        });
    }
    {
        let ctrl = Rc::clone(&controller);
        let ui_weak = ui.as_weak();
        ui.on_select_form_category(move |idx| {
            if let Some(ui) = ui_weak.upgrade() {
                let safe_idx = idx.max(0) as usize;
                let c = ctrl.borrow();
                ui.set_form_category_index(safe_idx as i32);
                ui.set_form_category_chips(build_category_chips(&c.ledger, safe_idx));
            }
        });
    }
    {
        let ctrl = Rc::clone(&controller);
        let ui_weak = ui.as_weak();
        ui.on_submit_transaction(move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let kind = if ui.get_form_is_income() {
                TransactionKind::Income
            } else {
                TransactionKind::Expense
            };
            let mut c = ctrl.borrow_mut();
            let opts = all_category_options(&c.ledger);
            let cat_idx = ui.get_form_category_index().max(0) as usize;
            let (cat, custom_name) = opts
                .get(cat_idx)
                .map(|o| (o.builtin, o.custom_name.clone()))
                .unwrap_or((Category::Other, None));
            let editing_id = match ui.get_editing_tx_id() {
                id if id >= 0 => Some(id as u64),
                _ => None,
            };
            let input = NewTransactionInput {
                title: ui.get_form_title().to_string(),
                amount_raw: ui.get_form_amount().to_string(),
                kind,
                category: cat,
                date: ui.get_form_date().to_string(),
                note: ui.get_form_note().to_string(),
                recurrence: Recurrence::from_index(ui.get_form_recurrence()),
            };

            match c.submit_entry_with_custom(editing_id, input, custom_name) {
                Ok(()) => {
                    ui.set_editing_tx_id(-1);
                    ui.set_form_error(SharedString::from(""));
                    ui.set_show_add_modal(false);
                    sync_ui(&ui, &c);
                }
                Err(msg) => {
                    ui.set_form_error(SharedString::from(msg));
                }
            }
        });
    }

    // Category budget editor
    {
        let ctrl = Rc::clone(&controller);
        let ui_weak = ui.as_weak();
        ui.on_select_budget_category(move |idx| {
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_selected_budget_category(idx.max(0));
                ui.set_budget_feedback(SharedString::from(""));
                let c = ctrl.borrow();
                sync_budget_editor(&ui, &c);
            }
        });
    }
    {
        let ctrl = Rc::clone(&controller);
        let ui_weak = ui.as_weak();
        ui.on_save_category_budget(move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let raw = ui.get_budget_limit_input().to_string();
            let mut c = ctrl.borrow_mut();
            let opts = all_category_options(&c.ledger);
            let idx = ui.get_selected_budget_category().max(0) as usize;
            let opt = opts.get(idx);
            let label = opt
                .map(|o| o.label.clone())
                .unwrap_or_else(|| Category::Food.label().to_string());
            let save_res = match opt.and_then(|o| o.custom_name.clone()) {
                Some(custom_name) => c.ledger.set_custom_category_budget(&custom_name, &raw),
                None => c
                    .ledger
                    .set_category_budget(opt.map(|o| o.builtin).unwrap_or(Category::Food), &raw),
            };
            match save_res {
                Ok(()) => {
                    let _ = c.persist();
                    ui.set_budget_feedback_error(false);
                    ui.set_budget_feedback(SharedString::from(format!("Saved {label} limit.")));
                    sync_ui(&ui, &c);
                }
                Err(err) => {
                    ui.set_budget_feedback_error(true);
                    ui.set_budget_feedback(SharedString::from(err));
                }
            }
        });
    }

    // User profile management callbacks
    {
        let ctrl = Rc::clone(&controller);
        let ui_weak = ui.as_weak();
        ui.on_select_profile(move |id| {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            if id < 0 {
                return;
            }
            let mut c = ctrl.borrow_mut();
            match c.switch_profile(id as u64) {
                Ok(()) => {
                    ui.set_search_query(SharedString::from(""));
                    ui.set_kind_filter(0);
                    ui.set_unlock_pin_input(SharedString::from(""));
                    ui.set_unlock_error(SharedString::from(""));
                    ui.set_settings_feedback_error(false);
                    ui.set_settings_feedback(SharedString::from(format!(
                        "Switched to profile '{}'.",
                        c.profiles.active_profile().name
                    )));
                    sync_ui(&ui, &c);
                    sync_budget_editor(&ui, &c);
                }
                Err(err) => {
                    ui.set_settings_feedback_error(true);
                    ui.set_settings_feedback(SharedString::from(err));
                }
            }
        });
    }
    {
        let ctrl = Rc::clone(&controller);
        let ui_weak = ui.as_weak();
        ui.on_rename_active_profile(move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let new_name = ui.get_rename_profile_input().to_string();
            let mut c = ctrl.borrow_mut();
            match c.rename_active_profile(&new_name) {
                Ok(()) => {
                    ui.set_settings_feedback_error(false);
                    ui.set_settings_feedback(SharedString::from(format!(
                        "Renamed profile to '{}'.",
                        c.profiles.active_profile().name
                    )));
                    sync_ui(&ui, &c);
                }
                Err(err) => {
                    ui.set_settings_feedback_error(true);
                    ui.set_settings_feedback(SharedString::from(err));
                }
            }
        });
    }
    {
        let ctrl = Rc::clone(&controller);
        let ui_weak = ui.as_weak();
        ui.on_set_profile_pin(move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let pin = ui.get_pin_input().to_string();
            let mut c = ctrl.borrow_mut();
            match c.set_active_pin(&pin) {
                Ok(()) => {
                    ui.set_pin_input(SharedString::from(""));
                    ui.set_settings_feedback_error(false);
                    ui.set_settings_feedback(SharedString::from(format!(
                        "PIN lock enabled for '{}'.",
                        c.profiles.active_profile().name
                    )));
                    sync_ui(&ui, &c);
                }
                Err(err) => {
                    ui.set_settings_feedback_error(true);
                    ui.set_settings_feedback(SharedString::from(err));
                }
            }
        });
    }
    {
        let ctrl = Rc::clone(&controller);
        let ui_weak = ui.as_weak();
        ui.on_clear_profile_pin(move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let mut c = ctrl.borrow_mut();
            match c.clear_active_pin() {
                Ok(()) => {
                    ui.set_pin_input(SharedString::from(""));
                    ui.set_settings_feedback_error(false);
                    ui.set_settings_feedback(SharedString::from("Removed PIN lock."));
                    sync_ui(&ui, &c);
                }
                Err(err) => {
                    ui.set_settings_feedback_error(true);
                    ui.set_settings_feedback(SharedString::from(err));
                }
            }
        });
    }
    {
        let ctrl = Rc::clone(&controller);
        let ui_weak = ui.as_weak();
        ui.on_toggle_profile_biometric(move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let mut c = ctrl.borrow_mut();
            match c.toggle_active_biometric() {
                Ok(enabled) => {
                    ui.set_settings_feedback_error(false);
                    let msg = if enabled {
                        "Enabled biometric unlock (Fingerprint / Face ID)."
                    } else {
                        "Disabled biometric unlock."
                    };
                    ui.set_settings_feedback(SharedString::from(msg));
                    sync_ui(&ui, &c);
                }
                Err(err) => {
                    ui.set_settings_feedback_error(true);
                    ui.set_settings_feedback(SharedString::from(err));
                }
            }
        });
    }
    {
        let ctrl = Rc::clone(&controller);
        let ui_weak = ui.as_weak();
        ui.on_lock_active_profile(move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let mut c = ctrl.borrow_mut();
            c.lock_active_profile();
            ui.set_unlock_pin_input(SharedString::from(""));
            ui.set_unlock_error(SharedString::from(""));
            ui.set_biometric_busy(false);
            sync_ui(&ui, &c);
        });
    }
    {
        let ctrl = Rc::clone(&controller);
        let ui_weak = ui.as_weak();
        ui.on_unlock_active_profile(move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let pin = ui.get_unlock_pin_input().to_string();
            let mut c = ctrl.borrow_mut();
            if c.unlock_active_profile(&pin) {
                ui.set_unlock_pin_input(SharedString::from(""));
                ui.set_unlock_error(SharedString::from(""));
                sync_ui(&ui, &c);
            } else {
                ui.set_unlock_error(SharedString::from("Incorrect PIN. Try again."));
            }
        });
    }
    {
        let ctrl = Rc::clone(&controller);
        let ui_weak = ui.as_weak();
        ui.on_biometric_unlock_requested(move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let c = ctrl.borrow();
            let profile_name = c.profiles.active_profile().name.clone();
            #[cfg(target_os = "android")]
            let android_app = c.android_app.clone();
            drop(c);

            ui.set_biometric_busy(true);
            ui.set_unlock_error(SharedString::from(""));

            let ui_for_thread = ui_weak.clone();
            std::thread::spawn(move || {
                #[cfg(target_os = "android")]
                let res = biometric::authenticate_blocking(android_app.as_ref(), &profile_name);
                #[cfg(not(target_os = "android"))]
                let res = biometric::authenticate_blocking(None, &profile_name);

                let (ok, err_msg) = match res {
                    Ok(()) => (true, String::new()),
                    Err(err) => (false, err),
                };
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = ui_for_thread.upgrade() {
                        ui.invoke_complete_biometric_unlock(ok, SharedString::from(err_msg));
                    }
                });
            });
        });
    }
    {
        let ctrl = Rc::clone(&controller);
        let ui_weak = ui.as_weak();
        ui.on_complete_biometric_unlock(move |ok, err_msg| {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            ui.set_biometric_busy(false);
            if ok {
                let mut c = ctrl.borrow_mut();
                c.unlock_active_by_biometric();
                ui.set_unlock_pin_input(SharedString::from(""));
                ui.set_unlock_error(SharedString::from(""));
                sync_ui(&ui, &c);
            } else {
                ui.set_unlock_error(err_msg);
            }
        });
    }
    {
        let ctrl = Rc::clone(&controller);
        let ui_weak = ui.as_weak();
        ui.on_create_profile(move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let name = ui.get_new_profile_input().to_string();
            let mut c = ctrl.borrow_mut();
            match c.create_profile(&name) {
                Ok(_) => {
                    ui.set_new_profile_input(SharedString::from(""));
                    ui.set_search_query(SharedString::from(""));
                    ui.set_kind_filter(0);
                    ui.set_settings_feedback_error(false);
                    ui.set_settings_feedback(SharedString::from(format!(
                        "Created profile '{}'.",
                        c.profiles.active_profile().name
                    )));
                    sync_ui(&ui, &c);
                    sync_budget_editor(&ui, &c);
                }
                Err(err) => {
                    ui.set_settings_feedback_error(true);
                    ui.set_settings_feedback(SharedString::from(err));
                }
            }
        });
    }
    {
        let ctrl = Rc::clone(&controller);
        let ui_weak = ui.as_weak();
        ui.on_delete_active_profile(move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let mut c = ctrl.borrow_mut();
            let removed_name = c.profiles.active_profile().name.clone();
            match c.delete_active_profile() {
                Ok(()) => {
                    ui.set_search_query(SharedString::from(""));
                    ui.set_kind_filter(0);
                    ui.set_settings_feedback_error(false);
                    ui.set_settings_feedback(SharedString::from(format!(
                        "Removed profile '{}'.",
                        removed_name
                    )));
                    sync_ui(&ui, &c);
                    sync_budget_editor(&ui, &c);
                }
                Err(err) => {
                    ui.set_settings_feedback_error(true);
                    ui.set_settings_feedback(SharedString::from(err));
                }
            }
        });
    }

    // Settings callbacks
    {
        let ctrl = Rc::clone(&controller);
        let ui_weak = ui.as_weak();
        ui.on_select_currency(move |idx| {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let mut c = ctrl.borrow_mut();
            c.ledger.currency = Currency::from_index(idx.max(0) as usize);
            let _ = c.persist();
            ui.set_settings_feedback_error(false);
            ui.set_settings_feedback(SharedString::from(format!(
                "Switched currency to {}.",
                c.ledger.currency
            )));
            sync_ui(&ui, &c);
            sync_budget_editor(&ui, &c);
        });
    }
    {
        let ctrl = Rc::clone(&controller);
        let ui_weak = ui.as_weak();
        ui.on_select_theme_mode(move |mode_idx| {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let mut c = ctrl.borrow_mut();
            c.theme_mode = ThemeMode::from_index(mode_idx);
            let _ = c.db.set_theme_mode(c.theme_mode);
            ui.set_settings_feedback_error(false);
            ui.set_settings_feedback(SharedString::from(format!(
                "Theme updated to {} mode.",
                c.theme_mode.label()
            )));
            sync_ui(&ui, &c);
        });
    }
    {
        let ctrl = Rc::clone(&controller);
        let ui_weak = ui.as_weak();
        ui.on_toggle_hide_balances(move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let mut c = ctrl.borrow_mut();
            c.hide_balances = !c.hide_balances;
            let _ = c.db.set_hide_balances(c.hide_balances);
            sync_ui(&ui, &c);
        });
    }
    {
        let ctrl = Rc::clone(&controller);
        let ui_weak = ui.as_weak();
        ui.on_toggle_compact_mode(move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let mut c = ctrl.borrow_mut();
            c.compact_mode = !c.compact_mode;
            let _ = c.db.set_compact_mode(c.compact_mode);
            ui.set_settings_feedback_error(false);
            ui.set_settings_feedback(SharedString::from(if c.compact_mode {
                "Row view set to Compact."
            } else {
                "Row view set to Comfortable."
            }));
            sync_ui(&ui, &c);
        });
    }
    {
        let ctrl = Rc::clone(&controller);
        let ui_weak = ui.as_weak();
        ui.on_toggle_overview_charts(move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let mut c = ctrl.borrow_mut();
            c.show_overview_charts = !c.show_overview_charts;
            let _ = c.db.set_show_overview_charts(c.show_overview_charts);
            ui.set_settings_feedback_error(false);
            ui.set_settings_feedback(SharedString::from(if c.show_overview_charts {
                "Overview charts shown."
            } else {
                "Overview charts hidden."
            }));
            sync_ui(&ui, &c);
        });
    }
    {
        let ctrl = Rc::clone(&controller);
        let ui_weak = ui.as_weak();
        ui.on_select_activity_sort(move |sort_idx| {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let mut c = ctrl.borrow_mut();
            c.activity_sort = ActivitySort::from_index(sort_idx);
            let _ = c.db.set_activity_sort(c.activity_sort);
            ui.set_settings_feedback_error(false);
            ui.set_settings_feedback(SharedString::from(format!(
                "Activity sorted by {}.",
                c.activity_sort.label()
            )));
            sync_ui(&ui, &c);
        });
    }
    {
        let ctrl = Rc::clone(&controller);
        let ui_weak = ui.as_weak();
        ui.on_save_overall_budget(move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let raw = ui.get_overall_budget_input().to_string();
            let mut c = ctrl.borrow_mut();
            match c.ledger.set_overall_budget(&raw) {
                Ok(()) => {
                    let _ = c.persist();
                    ui.set_settings_feedback_error(false);
                    ui.set_settings_feedback(SharedString::from("Updated overall monthly budget."));
                    sync_ui(&ui, &c);
                }
                Err(err) => {
                    ui.set_settings_feedback_error(true);
                    ui.set_settings_feedback(SharedString::from(err));
                }
            }
        });
    }
    {
        let ctrl = Rc::clone(&controller);
        let ui_weak = ui.as_weak();
        ui.on_export_csv(move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let c = ctrl.borrow();
            match export_csv(&c.export_path, &c.ledger) {
                Ok(rows) => {
                    let csv_text = std::fs::read_to_string(&c.export_path).unwrap_or_default();
                    let msg = share_exported_payload(
                        &c,
                        &c.export_path,
                        "pocketledger_export.csv",
                        "text/csv",
                        &csv_text,
                        &format!("Exported {rows} rows"),
                    );
                    ui.set_settings_feedback_error(false);
                    ui.set_settings_feedback(SharedString::from(msg));
                }
                Err(err) => {
                    ui.set_settings_feedback_error(true);
                    ui.set_settings_feedback(SharedString::from(format!("Export failed: {err}")));
                }
            }
        });
    }
    {
        let ctrl = Rc::clone(&controller);
        let ui_weak = ui.as_weak();
        ui.on_export_backup_json(move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let c = ctrl.borrow();
            let backup_path = c.data_dir.join("pocketledger_backup.json");
            match backup_json_string(&c.ledger).and_then(|json| {
                std::fs::write(&backup_path, &json)?;
                Ok(json)
            }) {
                Ok(json) => {
                    let msg = share_exported_payload(
                        &c,
                        &backup_path,
                        "pocketledger_backup.json",
                        "application/json",
                        &json,
                        "Saved JSON backup",
                    );
                    ui.set_settings_feedback_error(false);
                    ui.set_settings_feedback(SharedString::from(msg));
                }
                Err(err) => {
                    ui.set_settings_feedback_error(true);
                    ui.set_settings_feedback(SharedString::from(format!("Backup failed: {err}")));
                }
            }
        });
    }
    {
        let ctrl = Rc::clone(&controller);
        let ui_weak = ui.as_weak();
        ui.on_restore_backup_json(move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let mut c = ctrl.borrow_mut();
            let backup_path = c.data_dir.join("pocketledger_backup.json");
            let result = std::fs::read_to_string(&backup_path)
                .map_err(|e| format!("Could not read {}: {e}", backup_path.display()))
                .and_then(|json| restore_snapshot_json(&json));
            match result {
                Ok(restored) => {
                    let tx_count = restored.transactions.len();
                    let goal_count = restored.savings_goals.len();
                    c.ledger = restored;
                    let _ = c.persist();
                    c.rebuild_periods(None);
                    ui.set_settings_feedback_error(false);
                    ui.set_settings_feedback(SharedString::from(format!(
                        "Restored {tx_count} entries and {goal_count} goals."
                    )));
                    sync_ui(&ui, &c);
                    sync_budget_editor(&ui, &c);
                }
                Err(err) => {
                    ui.set_settings_feedback_error(true);
                    ui.set_settings_feedback(SharedString::from(err));
                }
            }
        });
    }
    {
        let ctrl = Rc::clone(&controller);
        let ui_weak = ui.as_weak();
        ui.on_import_csv(move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let mut c = ctrl.borrow_mut();
            let import_path = c.data_dir.join("pocketledger_import.csv");
            let csv_path = if import_path.exists() {
                import_path
            } else {
                c.export_path.clone()
            };
            let result = std::fs::read_to_string(&csv_path)
                .map_err(|e| format!("Could not read {}: {e}", csv_path.display()))
                .and_then(|csv_text| import_csv_into_snapshot(&mut c.ledger, &csv_text));
            match result {
                Ok(added) => {
                    let _ = c.persist();
                    c.rebuild_periods(None);
                    ui.set_settings_feedback_error(false);
                    ui.set_settings_feedback(SharedString::from(format!(
                        "Imported {added} transactions from {}.",
                        csv_path.file_name().and_then(|n| n.to_str()).unwrap_or("CSV")
                    )));
                    sync_ui(&ui, &c);
                }
                Err(err) => {
                    ui.set_settings_feedback_error(true);
                    ui.set_settings_feedback(SharedString::from(err));
                }
            }
        });
    }
    // Savings goals callbacks
    {
        let ctrl = Rc::clone(&controller);
        let ui_weak = ui.as_weak();
        ui.on_add_savings_goal(move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let name = ui.get_goal_name_input().to_string();
            let target = ui.get_goal_target_input().to_string();
            let saved = ui.get_goal_saved_input().to_string();
            let date = ui.get_goal_date_input().to_string();
            let mut c = ctrl.borrow_mut();
            match c.ledger.add_savings_goal(&name, &target, &saved, &date) {
                Ok(_) => {
                    let _ = c.persist();
                    ui.set_goal_name_input(SharedString::from(""));
                    ui.set_goal_target_input(SharedString::from(""));
                    ui.set_goal_saved_input(SharedString::from(""));
                    ui.set_goal_date_input(SharedString::from(""));
                    ui.set_goal_feedback_error(false);
                    ui.set_goal_feedback(SharedString::from("Added savings goal."));
                    sync_ui(&ui, &c);
                }
                Err(err) => {
                    ui.set_goal_feedback_error(true);
                    ui.set_goal_feedback(SharedString::from(err));
                }
            }
        });
    }
    {
        let ctrl = Rc::clone(&controller);
        let ui_weak = ui.as_weak();
        ui.on_deposit_savings_goal(move |id| {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            if id < 0 {
                return;
            }
            let mut c = ctrl.borrow_mut();
            let step = goal_deposit_step_minor(c.ledger.currency);
            if c.ledger.contribute_to_goal(id as u64, step).is_ok() {
                let _ = c.persist();
                ui.set_goal_feedback_error(false);
                ui.set_goal_feedback(SharedString::from(format!(
                    "Added {} toward goal.",
                    c.ledger.currency.format_minor(step)
                )));
                sync_ui(&ui, &c);
            }
        });
    }
    {
        let ctrl = Rc::clone(&controller);
        let ui_weak = ui.as_weak();
        ui.on_delete_savings_goal(move |id| {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            if id < 0 {
                return;
            }
            let mut c = ctrl.borrow_mut();
            if c.ledger.delete_savings_goal(id as u64) {
                let _ = c.persist();
                ui.set_goal_feedback_error(false);
                ui.set_goal_feedback(SharedString::from("Removed savings goal."));
                sync_ui(&ui, &c);
            }
        });
    }
    // Custom categories callbacks
    {
        let ui_weak = ui.as_weak();
        ui.on_select_custom_cat_color(move |idx| {
            if let Some(ui) = ui_weak.upgrade() {
                let safe_idx = idx.max(0) as usize % CATEGORY_COLOR_PALETTE.len();
                ui.set_custom_category_color(safe_idx as i32);
                ui.set_category_color_swatches(build_color_swatches(safe_idx));
            }
        });
    }
    {
        let ctrl = Rc::clone(&controller);
        let ui_weak = ui.as_weak();
        ui.on_start_edit_custom_category(move |id| {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            if id < 0 {
                return;
            }
            let c = ctrl.borrow();
            if let Some(cc) = c.ledger.custom_categories.iter().find(|cc| cc.id == id as u64) {
                ui.set_editing_custom_cat_id(id);
                ui.set_custom_category_input(SharedString::from(cc.name.as_str()));
            }
        });
    }
    {
        let ctrl = Rc::clone(&controller);
        let ui_weak = ui.as_weak();
        ui.on_add_or_rename_custom_category(move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let raw_name = ui.get_custom_category_input().to_string();
            let editing_id = ui.get_editing_custom_cat_id();
            let color_idx = ui.get_custom_category_color().max(0) as usize;
            let is_income = ui.get_custom_category_is_income();
            let mut c = ctrl.borrow_mut();

            let res = if editing_id >= 0 {
                c.ledger
                    .rename_custom_category(editing_id as u64, &raw_name)
                    .map(|()| "Renamed custom category.".to_string())
            } else {
                c.ledger
                    .add_custom_category(&raw_name, color_idx, is_income)
                    .map(|_| format!("Added category '{}'.", raw_name.trim()))
            };

            match res {
                Ok(msg) => {
                    let _ = c.persist();
                    ui.set_editing_custom_cat_id(-1);
                    ui.set_custom_category_input(SharedString::from(""));
                    ui.set_settings_feedback_error(false);
                    ui.set_settings_feedback(SharedString::from(msg));
                    sync_ui(&ui, &c);
                    sync_budget_editor(&ui, &c);
                }
                Err(err) => {
                    ui.set_settings_feedback_error(true);
                    ui.set_settings_feedback(SharedString::from(err));
                }
            }
        });
    }
    {
        let ctrl = Rc::clone(&controller);
        let ui_weak = ui.as_weak();
        ui.on_delete_custom_category(move |id| {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            if id < 0 {
                return;
            }
            let mut c = ctrl.borrow_mut();
            if c.ledger.delete_custom_category(id as u64) {
                let _ = c.persist();
                c.category_filter = CategoryFilter::All;
                if ui.get_editing_custom_cat_id() == id {
                    ui.set_editing_custom_cat_id(-1);
                    ui.set_custom_category_input(SharedString::from(""));
                }
                ui.set_settings_feedback_error(false);
                ui.set_settings_feedback(SharedString::from("Removed custom category."));
                sync_ui(&ui, &c);
                sync_budget_editor(&ui, &c);
            }
        });
    }
    {
        let ctrl = Rc::clone(&controller);
        let ui_weak = ui.as_weak();
        ui.on_reset_demo_data(move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let mut c = ctrl.borrow_mut();
            c.ledger = seed_demo_snapshot();
            let _ = c.persist();
            c.rebuild_periods(None);
            ui.set_settings_feedback_error(false);
            ui.set_settings_feedback(SharedString::from("Demo transactions restored."));
            sync_ui(&ui, &c);
            sync_budget_editor(&ui, &c);
        });
    }
    {
        let ctrl = Rc::clone(&controller);
        let ui_weak = ui.as_weak();
        ui.on_clear_all_data(move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let mut c = ctrl.borrow_mut();
            c.ledger.transactions.clear();
            let _ = c.persist();
            c.rebuild_periods(None);
            ui.set_settings_feedback_error(false);
            ui.set_settings_feedback(SharedString::from("Cleared all transactions."));
            sync_ui(&ui, &c);
        });
    }

    Ok(ui)
}

pub fn run_with_data_dir(data_dir: PathBuf) -> Result<(), String> {
    let ui = build_ui(data_dir)?;
    ui.run().map_err(|e| e.to_string())
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "C" fn android_main(app: slint::android::AndroidApp) {
    let data_dir = app
        .internal_data_path()
        .unwrap_or_else(default_data_dir);
    slint::android::init(app.clone()).expect("Failed to initialize Slint Android backend");
    let ui = build_ui_with_android_app(data_dir, Some(app.clone()))
        .expect("Failed to build PocketLedger UI on Android");
    let ui_weak = ui.as_weak();
    let _theme_timer = slint::Timer::default();
    _theme_timer.start(
        slint::TimerMode::Repeated,
        std::time::Duration::from_secs(2),
        move || {
            if let Some(ui) = ui_weak.upgrade() {
                if let Ok(is_dark) = android_bridge::is_system_dark_mode(&app) {
                    let palette = ui.global::<Palette>();
                    if palette.get_native_dark() != is_dark {
                        palette.set_has_native_dark(true);
                        palette.set_native_dark(is_dark);
                    }
                }
            }
        },
    );
    ui.run().expect("Failed to run PocketLedger on Android");
}

#[cfg(target_os = "ios")]
#[no_mangle]
pub extern "C" fn pocketledger_ios_main() -> i32 {
    match run_with_data_dir(default_data_dir()) {
        Ok(()) => 0,
        Err(err) => {
            eprintln!("PocketLedger iOS error: {err}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_data_dir(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("pocketledger_app_test_{name}_{nanos}"))
    }

    #[test]
    fn controller_adds_edits_filters_and_persists_entries() {
        let dir = temp_data_dir("crud");
        let mut ctrl = AppController::new(dir.clone()).unwrap();
        let initial_count = ctrl.ledger.transactions.len();
        assert!(initial_count > 0);
        assert_eq!(ctrl.current_period(), Some("2026-12"));

        // Add entry in a new month and verify active period switches to it
        ctrl.submit_entry_with_custom(
            None,
            NewTransactionInput {
                title: "Flight Ticket".to_string(),
                amount_raw: "320.50".to_string(),
                kind: TransactionKind::Expense,
                category: Category::Transport,
                date: "2027-01-15".to_string(),
                note: "Conference".to_string(),
                recurrence: Recurrence::None,
            },
            None,
        )
        .unwrap();
        assert_eq!(ctrl.current_period(), Some("2027-01"));
        assert_eq!(ctrl.ledger.transactions.len(), initial_count + 1);

        let added_id = ctrl.ledger.transactions[0].id;
        // Edit the added entry
        ctrl.submit_entry_with_custom(
            Some(added_id),
            NewTransactionInput {
                title: "Train Ticket".to_string(),
                amount_raw: "95.00".to_string(),
                kind: TransactionKind::Expense,
                category: Category::Transport,
                date: "2027-01-15".to_string(),
                note: "Switched to rail".to_string(),
                recurrence: Recurrence::None,
            },
            None,
        )
        .unwrap();

        let edited = ctrl.ledger.get_transaction(added_id).unwrap();
        assert_eq!(edited.title, "Train Ticket");
        assert_eq!(edited.amount_minor, 9_500);

        // Reload controller from disk to verify persistence
        let reloaded = AppController::new(dir.clone()).unwrap();
        assert_eq!(
            reloaded.ledger.get_transaction(added_id).unwrap().title,
            "Train Ticket"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn controller_period_list_always_ends_with_all_time() {
        let dir = temp_data_dir("periods");
        let ctrl = AppController::new(dir.clone()).unwrap();
        assert!(ctrl.periods.last().unwrap().is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn controller_supports_multi_profile_and_undo_delete() {
        let dir = temp_data_dir("profiles_undo");
        let mut ctrl = AppController::new(dir.clone()).unwrap();
        assert_eq!(ctrl.profiles.active_profile().name, "Personal");

        let first_id = ctrl.ledger.transactions[0].id;
        let first_title = ctrl.ledger.transactions[0].title.clone();
        assert_eq!(ctrl.delete_with_undo(first_id).unwrap(), first_title);
        assert!(ctrl.ledger.get_transaction(first_id).is_none());
        assert!(ctrl.undo_last_delete());
        assert_eq!(ctrl.ledger.get_transaction(first_id).unwrap().title, first_title);

        let biz_id = ctrl.create_profile("Business").unwrap();
        assert_eq!(ctrl.profiles.active_profile().id, biz_id);
        assert!(ctrl.storage_path.ends_with("pocketledger.db"));

        ctrl.switch_profile(1).unwrap();
        assert_eq!(ctrl.profiles.active_profile().name, "Personal");

        ctrl.switch_profile(biz_id).unwrap();
        ctrl.delete_active_profile().unwrap();
        assert_eq!(ctrl.profiles.active_profile().id, 1);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn controller_profile_rename_and_pin_lock_flow() {
        let dir = temp_data_dir("pin_lock");
        let mut ctrl = AppController::new(dir.clone()).unwrap();
        assert!(!ctrl.is_locked());

        ctrl.rename_active_profile("Daily Wallet").unwrap();
        assert_eq!(ctrl.profiles.active_profile().name, "Daily Wallet");

        ctrl.set_active_pin("4321").unwrap();
        assert!(!ctrl.is_locked()); // setting PIN leaves current session unlocked
        assert!(ctrl.toggle_active_biometric().unwrap());
        ctrl.lock_active_profile();
        assert!(ctrl.is_locked());
        ctrl.unlock_active_by_biometric();
        assert!(!ctrl.is_locked());

        // Reloading from disk requires unlock
        let mut reloaded = AppController::new(dir.clone()).unwrap();
        assert!(reloaded.is_locked());
        assert!(!reloaded.unlock_active_profile("0000"));
        assert!(reloaded.is_locked());
        assert!(reloaded.unlock_active_profile("4321"));
        assert!(!reloaded.is_locked());

        reloaded.clear_active_pin().unwrap();
        let reloaded_unlocked = AppController::new(dir.clone()).unwrap();
        assert!(!reloaded_unlocked.is_locked());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn controller_saves_goals_and_restores_backup_json() {
        let dir = temp_data_dir("goals_backup");
        let mut ctrl = AppController::new(dir.clone()).unwrap();
        let goal_id = ctrl
            .ledger
            .add_savings_goal("Laptop", "1500.00", "300.00", "2027-03-01")
            .unwrap();
        ctrl.ledger.contribute_to_goal(goal_id, 5_000).unwrap();
        let json = backup_json_string(&ctrl.ledger).unwrap();
        let backup_path = dir.join("pocketledger_backup.json");
        std::fs::write(&backup_path, &json).unwrap();

        ctrl.ledger.transactions.clear();
        ctrl.ledger.savings_goals.clear();
        let restored =
            restore_snapshot_json(&std::fs::read_to_string(&backup_path).unwrap()).unwrap();
        assert!(!restored.transactions.is_empty());
        assert!(restored.savings_goals.iter().any(|g| g.name == "Laptop" && g.saved_minor == 35_000));
        ctrl.ledger = restored;
        ctrl.rebuild_periods(None);

        // Verify category filter & stopping a recurring rule
        ctrl.category_filter = CategoryFilter::Builtin(Category::Housing);
        let housing_rows = filtered_transactions_with_filter(
            &ctrl.ledger,
            ctrl.current_period(),
            ctrl.kind_filter,
            &ctrl.category_filter,
            &ctrl.search_query,
        );
        assert!(housing_rows.iter().all(|tx| tx.category == Category::Housing));
        let active_rec_id = ctrl.ledger.active_recurring()[0].id;
        ctrl.ledger.stop_recurrence(active_rec_id).unwrap();
        assert!(ctrl.ledger.active_recurring().iter().all(|tx| tx.id != active_rec_id));

        // Verify custom category creation & persistence in SQLite through AppController
        ctrl.ledger.add_custom_category("Subscriptions", 3, false).unwrap();
        ctrl.submit_entry_with_custom(
            None,
            NewTransactionInput {
                title: "Music Plan".to_string(),
                amount_raw: "9.99".to_string(),
                kind: TransactionKind::Expense,
                category: Category::Other,
                date: "2026-12-12".to_string(),
                note: String::new(),
                recurrence: Recurrence::None,
            },
            Some("Subscriptions".to_string()),
        )
        .unwrap();
        let reloaded = AppController::new(dir.clone()).unwrap();
        assert!(reloaded
            .ledger
            .custom_categories
            .iter()
            .any(|c| c.name == "Subscriptions"));
        assert!(reloaded
            .ledger
            .transactions
            .iter()
            .any(|t| t.title == "Music Plan" && t.custom_category.as_deref() == Some("Subscriptions")));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn controller_persists_theme_mode_and_hide_balances() {
        let dir = temp_data_dir("theme_prefs");
        let mut ctrl = AppController::new(dir.clone()).unwrap();
        assert_eq!(ctrl.theme_mode, ThemeMode::System);
        assert!(!ctrl.hide_balances);
        assert!(!ctrl.compact_mode);
        assert!(ctrl.show_overview_charts);
        assert_eq!(ctrl.activity_sort, ActivitySort::Newest);

        ctrl.theme_mode = ThemeMode::Light;
        ctrl.db.set_theme_mode(ctrl.theme_mode).unwrap();
        ctrl.hide_balances = true;
        ctrl.db.set_hide_balances(ctrl.hide_balances).unwrap();
        ctrl.compact_mode = true;
        ctrl.db.set_compact_mode(ctrl.compact_mode).unwrap();
        ctrl.show_overview_charts = false;
        ctrl.db
            .set_show_overview_charts(ctrl.show_overview_charts)
            .unwrap();
        ctrl.activity_sort = ActivitySort::Highest;
        ctrl.db.set_activity_sort(ctrl.activity_sort).unwrap();

        let reloaded = AppController::new(dir.clone()).unwrap();
        assert_eq!(reloaded.theme_mode, ThemeMode::Light);
        assert!(reloaded.hide_balances);
        assert!(reloaded.compact_mode);
        assert!(!reloaded.show_overview_charts);
        assert_eq!(reloaded.activity_sort, ActivitySort::Highest);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
