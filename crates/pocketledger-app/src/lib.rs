use directories::{ProjectDirs, UserDirs};
use pocketledger_core::{
    available_months, compute_category_breakdown, compute_summary, export_csv,
    filtered_transactions, load_or_seed, save_atomic, seed_demo_snapshot, today_iso_date,
    Category, Currency, KindFilter, LedgerSnapshot, NewTransactionInput, ProfileRegistry,
    Transaction, TransactionKind,
};
use slint::{Color, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

slint::include_modules!();

struct AppController {
    data_dir: PathBuf,
    profiles: ProfileRegistry,
    ledger: LedgerSnapshot,
    storage_path: PathBuf,
    export_path: PathBuf,
    periods: Vec<Option<String>>,
    period_idx: usize,
    search_query: String,
    kind_filter: KindFilter,
    last_deleted: Option<Transaction>,
}

impl AppController {
    fn new(data_dir: PathBuf) -> Result<Self, String> {
        let profiles = ProfileRegistry::load_or_init(&data_dir).map_err(|e| e.to_string())?;
        let storage_path = profiles.active_ledger_path(&data_dir);
        let export_path = default_export_path(&data_dir);
        let ledger = load_or_seed(&storage_path).map_err(|e| e.to_string())?;
        let mut controller = Self {
            data_dir,
            profiles,
            ledger,
            storage_path,
            export_path,
            periods: Vec::new(),
            period_idx: 0,
            search_query: String::new(),
            kind_filter: KindFilter::All,
            last_deleted: None,
        };
        controller.rebuild_periods(None);
        Ok(controller)
    }

    fn reload_active_profile(&mut self) -> Result<(), String> {
        self.storage_path = self.profiles.active_ledger_path(&self.data_dir);
        self.ledger = load_or_seed(&self.storage_path).map_err(|e| e.to_string())?;
        self.last_deleted = None;
        self.search_query.clear();
        self.kind_filter = KindFilter::All;
        self.rebuild_periods(None);
        Ok(())
    }

    fn switch_profile(&mut self, id: u64) -> Result<(), String> {
        self.profiles.switch_profile(id)?;
        self.profiles.save(&self.data_dir).map_err(|e| e.to_string())?;
        self.reload_active_profile()
    }

    fn create_profile(&mut self, name: &str) -> Result<u64, String> {
        let id = self.profiles.add_profile(name)?;
        self.profiles.save(&self.data_dir).map_err(|e| e.to_string())?;
        self.reload_active_profile()?;
        Ok(id)
    }

    fn delete_active_profile(&mut self) -> Result<(), String> {
        let id = self.profiles.active_profile_id;
        self.profiles.delete_profile(&self.data_dir, id)?;
        self.profiles.save(&self.data_dir).map_err(|e| e.to_string())?;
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

    fn submit_entry(
        &mut self,
        editing_id: Option<u64>,
        input: NewTransactionInput,
    ) -> Result<(), String> {
        let target_month = input.date.trim().get(0..7).map(str::to_string);
        match editing_id {
            Some(id) => self.ledger.update_transaction(id, input)?,
            None => {
                self.ledger.add_transaction(input)?;
            }
        }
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

    fn persist(&self) -> Result<(), String> {
        save_atomic(&self.storage_path, &self.ledger).map_err(|e| e.to_string())
    }
}

fn color_from_rgb(rgb: (u8, u8, u8)) -> Color {
    Color::from_rgb_u8(rgb.0, rgb.1, rgb.2)
}

fn map_tx_item(tx: &Transaction, currency: Currency) -> TxItem {
    TxItem {
        id: tx.id as i32,
        title: SharedString::from(tx.title.as_str()),
        category_label: SharedString::from(tx.category.label()),
        category_tag: SharedString::from(tx.category.short_tag()),
        category_color: color_from_rgb(tx.category.color_rgb()),
        date: SharedString::from(tx.date.as_str()),
        amount_text: SharedString::from(currency.format_signed_minor(tx.amount_minor, tx.kind)),
        is_income: tx.kind == TransactionKind::Income,
        note: SharedString::from(tx.note.as_str()),
    }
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

fn build_category_chips(selected_idx: usize) -> ModelRc<OptionChip> {
    let chips: Vec<OptionChip> = Category::ALL
        .iter()
        .enumerate()
        .map(|(idx, &cat)| OptionChip {
            index: idx as i32,
            label: SharedString::from(cat.label()),
            selected: idx == selected_idx,
            accent: color_from_rgb(cat.color_rgb()),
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
    let cat = Category::from_index(ui.get_selected_budget_category().max(0) as usize);
    ui.set_selected_budget_category_label(SharedString::from(cat.label()));
    let limit = ctrl
        .ledger
        .category_budgets
        .iter()
        .find(|b| b.category == cat)
        .map(|b| b.monthly_limit_minor)
        .unwrap_or(0);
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
        .map(|tx| map_tx_item(tx, cur))
        .collect();
    ui.set_recent_transactions(ModelRc::new(VecModel::from(recent)));

    // Activity tab filtered transactions
    let filtered = filtered_transactions(
        &ctrl.ledger,
        period,
        ctrl.kind_filter,
        &ctrl.search_query,
    );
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
        .map(|tx| map_tx_item(tx, cur))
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
    let breakdown = compute_category_breakdown(&ctrl.ledger, period);
    let budget_items: Vec<CategoryBudgetItem> = breakdown
        .into_iter()
        .map(|b| CategoryBudgetItem {
            category_index: b.category.index() as i32,
            label: SharedString::from(b.category.label()),
            tag: SharedString::from(b.category.short_tag()),
            accent: color_from_rgb(b.category.color_rgb()),
            spent_text: SharedString::from(cur.format_minor(b.spent_minor)),
            limit_text: SharedString::from(cur.format_minor(b.limit_minor)),
            percent_text: SharedString::from(format!("{:.0}%", (b.ratio * 100.0).max(0.0))),
            ratio: b.ratio,
            over_budget: b.over_budget,
        })
        .collect();
    ui.set_category_budgets(ModelRc::new(VecModel::from(budget_items)));

    // Settings, profiles & chips
    ui.set_profile_chips(build_profile_chips(&ctrl.profiles));
    ui.set_can_delete_profile(ctrl.profiles.profiles.len() > 1);
    ui.set_currency_chips(build_currency_chips(cur));
    ui.set_overall_budget_input(SharedString::from(
        cur.format_editable_minor(ctrl.ledger.overall_monthly_budget_minor),
    ));
    ui.set_storage_path_text(SharedString::from(ctrl.storage_path.display().to_string()));
}

pub fn default_data_dir() -> PathBuf {
    if let Some(proj) = ProjectDirs::from("com", "pocketledger", "PocketLedger") {
        proj.data_local_dir().to_path_buf()
    } else {
        std::env::temp_dir().join("pocketledger")
    }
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

pub fn build_ui(data_dir: PathBuf) -> Result<MainWindow, String> {
    let controller = Rc::new(RefCell::new(AppController::new(data_dir)?));
    let ui = MainWindow::new().map_err(|e| e.to_string())?;

    if cfg!(target_os = "ios") {
        ui.set_safe_top(12.0);
        ui.set_safe_bottom(12.0);
    }

    ui.set_selected_budget_category(Category::Food.index() as i32);
    ui.set_form_category_index(Category::Food.index() as i32);
    ui.set_form_category_chips(build_category_chips(Category::Food.index()));

    {
        let ctrl = controller.borrow();
        sync_ui(&ui, &ctrl);
        sync_budget_editor(&ui, &ctrl);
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

    // Add / Edit Transaction modal
    {
        let ui_weak = ui.as_weak();
        ui.on_open_add_modal(move || {
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_editing_tx_id(-1);
                ui.set_form_is_income(false);
                ui.set_form_title(SharedString::from(""));
                ui.set_form_amount(SharedString::from(""));
                ui.set_form_date(SharedString::from(today_iso_date()));
                ui.set_form_note(SharedString::from(""));
                ui.set_form_error(SharedString::from(""));
                ui.set_form_category_index(Category::Food.index() as i32);
                ui.set_form_category_chips(build_category_chips(Category::Food.index()));
                ui.set_show_add_modal(true);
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
            let c = ctrl.borrow();
            let Some(tx) = c.ledger.get_transaction(id as u64) else {
                return;
            };
            let cat_idx = tx.category.index();
            ui.set_editing_tx_id(id);
            ui.set_form_is_income(tx.kind == TransactionKind::Income);
            ui.set_form_title(SharedString::from(tx.title.as_str()));
            ui.set_form_amount(SharedString::from(
                c.ledger.currency.format_editable_minor(tx.amount_minor),
            ));
            ui.set_form_date(SharedString::from(tx.date.as_str()));
            ui.set_form_note(SharedString::from(tx.note.as_str()));
            ui.set_form_error(SharedString::from(""));
            ui.set_form_category_index(cat_idx as i32);
            ui.set_form_category_chips(build_category_chips(cat_idx));
            ui.set_show_add_modal(true);
        });
    }
    {
        let ui_weak = ui.as_weak();
        ui.on_toggle_form_kind(move |is_income| {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            if ui.get_editing_tx_id() >= 0 {
                return;
            }
            let current = Category::from_index(ui.get_form_category_index().max(0) as usize);
            let next_cat = if is_income && !matches!(current, Category::Salary | Category::Freelance) {
                Some(Category::Salary)
            } else if !is_income && matches!(current, Category::Salary | Category::Freelance) {
                Some(Category::Food)
            } else {
                None
            };
            if let Some(cat) = next_cat {
                let idx = cat.index();
                ui.set_form_category_index(idx as i32);
                ui.set_form_category_chips(build_category_chips(idx));
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        ui.on_select_form_category(move |idx| {
            if let Some(ui) = ui_weak.upgrade() {
                let safe_idx = idx.max(0) as usize;
                ui.set_form_category_index(safe_idx as i32);
                ui.set_form_category_chips(build_category_chips(safe_idx));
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
            let cat = Category::from_index(ui.get_form_category_index().max(0) as usize);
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
            };

            let mut c = ctrl.borrow_mut();
            match c.submit_entry(editing_id, input) {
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
            let cat = Category::from_index(ui.get_selected_budget_category().max(0) as usize);
            let raw = ui.get_budget_limit_input().to_string();
            let mut c = ctrl.borrow_mut();
            match c.ledger.set_category_budget(cat, &raw) {
                Ok(()) => {
                    let _ = c.persist();
                    ui.set_budget_feedback_error(false);
                    ui.set_budget_feedback(SharedString::from(format!(
                        "Saved {} limit.",
                        cat.label()
                    )));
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
                    ui.set_settings_feedback_error(false);
                    ui.set_settings_feedback(SharedString::from(format!(
                        "Exported {rows} rows to {}",
                        c.export_path.display()
                    )));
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
    slint::android::init(app).expect("Failed to initialize Slint Android backend");
    run_with_data_dir(data_dir).expect("Failed to run PocketLedger on Android");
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
        ctrl.submit_entry(
            None,
            NewTransactionInput {
                title: "Flight Ticket".to_string(),
                amount_raw: "320.50".to_string(),
                kind: TransactionKind::Expense,
                category: Category::Transport,
                date: "2027-01-15".to_string(),
                note: "Conference".to_string(),
            },
        )
        .unwrap();
        assert_eq!(ctrl.current_period(), Some("2027-01"));
        assert_eq!(ctrl.ledger.transactions.len(), initial_count + 1);

        let added_id = ctrl.ledger.transactions[0].id;
        // Edit the added entry
        ctrl.submit_entry(
            Some(added_id),
            NewTransactionInput {
                title: "Train Ticket".to_string(),
                amount_raw: "95.00".to_string(),
                kind: TransactionKind::Expense,
                category: Category::Transport,
                date: "2027-01-15".to_string(),
                note: "Switched to rail".to_string(),
            },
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
        assert!(ctrl.storage_path.ends_with(format!("ledger_profile_{biz_id}.json")));

        ctrl.switch_profile(1).unwrap();
        assert_eq!(ctrl.profiles.active_profile().name, "Personal");

        ctrl.switch_profile(biz_id).unwrap();
        ctrl.delete_active_profile().unwrap();
        assert_eq!(ctrl.profiles.active_profile().id, 1);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
