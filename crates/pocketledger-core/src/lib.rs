pub mod analytics;
pub mod db;
pub mod model;
pub mod profiles;
pub mod storage;

pub use analytics::{
    available_months, compute_category_breakdown, compute_monthly_trend, compute_summary,
    filtered_transactions, filtered_transactions_with_category,
    filtered_transactions_with_filter, CategoryBreakdownItem, CategoryFilter, KindFilter,
    LedgerSummary, MonthlyTrendPoint,
};
pub use db::{AccountRecord, ActivitySort, GoogleAuthConfig, PocketDb, ThemeMode};
pub use model::{
    build_month_calendar, default_category_budgets, parse_non_negative_minor, parse_positive_minor,
    shift_iso_date_days, step_year_month, today_iso_date, validate_iso_date, BudgetRule,
    CalendarCell, Category, Currency, CustomCategory, LedgerSnapshot, MonthCalendar,
    NewTransactionInput, Recurrence, SavingsGoal, Transaction, TransactionKind,
    CATEGORY_COLOR_PALETTE,
};
pub use profiles::{ProfileRegistry, UserProfile};
pub use storage::{
    backup_json_string, export_csv, export_csv_string, import_csv_into_snapshot, load_or_seed,
    restore_snapshot_json, save_atomic, save_json_atomic, seed_demo_snapshot,
};

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_dir(label: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("pocketledger_test_{label}_{nanos}"))
    }

    #[test]
    fn formats_and_parses_currencies_accurately() {
        assert_eq!(Currency::Usd.format_minor(123_456), "$1,234.56");
        assert_eq!(Currency::Usd.format_minor(-4_250), "-$42.50");
        assert_eq!(Currency::Jpy.format_minor(15_800), "¥15,800");
        assert_eq!(Currency::Inr.format_signed_minor(9_900, TransactionKind::Expense), "-₹99.00");
        assert_eq!(Currency::Eur.format_signed_minor(50_000, TransactionKind::Income), "+€500.00");

        assert_eq!(parse_positive_minor("$1,234.50", Currency::Usd).unwrap(), 123_450);
        assert_eq!(parse_positive_minor("42.5", Currency::Usd).unwrap(), 4_250);
        assert_eq!(parse_positive_minor("¥1500", Currency::Jpy).unwrap(), 1_500);

        assert!(parse_positive_minor("0", Currency::Usd).is_err());
        assert!(parse_positive_minor("-10.00", Currency::Usd).is_err());
        assert!(parse_positive_minor("12.345", Currency::Usd).is_err());
        assert!(parse_positive_minor("12.50", Currency::Jpy).is_err());
    }

    #[test]
    fn validates_iso_dates_including_leap_years() {
        assert_eq!(validate_iso_date("2024-02-29").unwrap(), "2024-02-29");
        assert!(validate_iso_date("2025-02-29").is_err());
        assert!(validate_iso_date("2026-13-01").is_err());
        assert!(validate_iso_date("2026/12/09").is_err());
    }

    #[test]
    fn add_delete_filter_and_budget_summary_work() {
        let mut ledger = LedgerSnapshot::default();
        let income_id = ledger
            .add_transaction(NewTransactionInput {
                title: "Paycheck".to_string(),
                amount_raw: "3000".to_string(),
                kind: TransactionKind::Income,
                category: Category::Salary,
                date: "2026-12-01".to_string(),
                note: "Direct deposit".to_string(),
                recurrence: Recurrence::None,
            })
            .unwrap();

        let expense_id = ledger
            .add_transaction(NewTransactionInput {
                title: "Dinner".to_string(),
                amount_raw: "65.40".to_string(),
                kind: TransactionKind::Expense,
                category: Category::Food,
                date: "2026-12-09".to_string(),
                note: "Thai food".to_string(),
                recurrence: Recurrence::None,
            })
            .unwrap();

        assert_ne!(income_id, expense_id);
        let summary = compute_summary(&ledger, Some("2026-12"));
        assert_eq!(summary.total_income_minor, 300_000);
        assert_eq!(summary.total_expense_minor, 6_540);
        assert_eq!(summary.net_balance_minor, 293_460);
        assert!(!summary.over_budget);

        let search_hits = filtered_transactions(&ledger, Some("2026-12"), KindFilter::Expense, "thai");
        assert_eq!(search_hits.len(), 1);
        assert_eq!(search_hits[0].title, "Dinner");

        assert!(ledger.delete_transaction(expense_id));
        assert!(!ledger.delete_transaction(expense_id));
        let updated = compute_summary(&ledger, Some("2026-12"));
        assert_eq!(updated.total_expense_minor, 0);
    }

    #[test]
    fn category_budget_breakdown_flags_over_budget() {
        let mut ledger = LedgerSnapshot::default();
        ledger.set_category_budget(Category::Food, "100.00").unwrap();
        ledger
            .add_transaction(NewTransactionInput {
                title: "Groceries".to_string(),
                amount_raw: "125.00".to_string(),
                kind: TransactionKind::Expense,
                category: Category::Food,
                date: "2026-12-05".to_string(),
                note: String::new(),
                recurrence: Recurrence::None,
            })
            .unwrap();

        let breakdown = compute_category_breakdown(&ledger, Some("2026-12"));
        let food = breakdown.iter().find(|b| b.category == Category::Food).unwrap();
        assert_eq!(food.spent_minor, 12_500);
        assert_eq!(food.limit_minor, 10_000);
        assert!(food.over_budget);
    }

    #[test]
    fn atomic_json_roundtrip_and_csv_export() {
        let dir = unique_temp_dir("roundtrip");
        let db_path = dir.join("ledger.json");
        let csv_path = dir.join("export.csv");

        let seeded = load_or_seed(&db_path).unwrap();
        assert!(!seeded.transactions.is_empty());

        let reloaded = load_or_seed(&db_path).unwrap();
        assert_eq!(seeded, reloaded);

        let exported_rows = export_csv(&csv_path, &reloaded).unwrap();
        assert_eq!(exported_rows, reloaded.transactions.len());

        let csv_text = std::fs::read_to_string(&csv_path).unwrap();
        assert!(csv_text.starts_with("id,date,kind,category,title,amount,currency,note\n"));
        assert!(csv_text.contains("Trader Joe's Groceries"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn update_transaction_validates_and_preserves_on_error() {
        let mut ledger = LedgerSnapshot::default();
        let id = ledger
            .add_transaction(NewTransactionInput {
                title: "Coffee".to_string(),
                amount_raw: "4.50".to_string(),
                kind: TransactionKind::Expense,
                category: Category::Food,
                date: "2026-12-08".to_string(),
                note: "Latte".to_string(),
                recurrence: Recurrence::None,
            })
            .unwrap();

        let err = ledger
            .update_transaction(
                id,
                NewTransactionInput {
                    title: "".to_string(),
                    amount_raw: "10.00".to_string(),
                    kind: TransactionKind::Expense,
                    category: Category::Food,
                    date: "2026-12-09".to_string(),
                    note: String::new(),
                    recurrence: Recurrence::None,
                },
            )
            .unwrap_err();
        assert!(err.contains("empty"));
        assert_eq!(ledger.get_transaction(id).unwrap().title, "Coffee");

        ledger
            .update_transaction(
                id,
                NewTransactionInput {
                    title: "Brunch".to_string(),
                    amount_raw: "22.75".to_string(),
                    kind: TransactionKind::Expense,
                    category: Category::Food,
                    date: "2026-12-09".to_string(),
                    note: "With friends".to_string(),
                    recurrence: Recurrence::None,
                },
            )
            .unwrap();
        let updated = ledger.get_transaction(id).unwrap();
        assert_eq!(updated.title, "Brunch");
        assert_eq!(updated.amount_minor, 2_275);
        assert_eq!(updated.date, "2026-12-09");
        assert!(ledger.update_transaction(999, NewTransactionInput {
            title: "Ghost".to_string(),
            amount_raw: "1.00".to_string(),
            kind: TransactionKind::Expense,
            category: Category::Other,
            date: "2026-12-09".to_string(),
            note: String::new(),
            recurrence: Recurrence::None,
        }).is_err());
    }

    #[test]
    fn today_iso_date_is_valid() {
        let today = today_iso_date();
        assert_eq!(validate_iso_date(&today).unwrap(), today);
    }

    #[test]
    fn take_and_restore_transaction_preserves_entry() {
        let mut ledger = LedgerSnapshot::default();
        let id = ledger
            .add_transaction(NewTransactionInput {
                title: "Book".to_string(),
                amount_raw: "19.99".to_string(),
                kind: TransactionKind::Expense,
                category: Category::Shopping,
                date: "2026-12-09".to_string(),
                note: "Rust book".to_string(),
                recurrence: Recurrence::None,
            })
            .unwrap();
        let removed = ledger.take_transaction(id).unwrap();
        assert!(ledger.get_transaction(id).is_none());
        ledger.restore_transaction(removed);
        assert_eq!(ledger.get_transaction(id).unwrap().title, "Book");
    }

    #[test]
    fn profile_registry_crud_and_isolation_work() {
        let dir = unique_temp_dir("profiles");
        let mut reg = ProfileRegistry::load_or_init(&dir).unwrap();
        assert_eq!(reg.active_profile().name, "Personal");
        assert_eq!(
            reg.active_ledger_path(&dir),
            dir.join("ledger.json")
        );

        assert!(reg.add_profile("   ").is_err());
        assert!(reg.add_profile("personal").is_err());

        let biz_id = reg.add_profile("Business").unwrap();
        assert_eq!(reg.active_profile().id, biz_id);
        assert_eq!(
            reg.active_ledger_path(&dir),
            dir.join(format!("ledger_profile_{biz_id}.json"))
        );

        reg.rename_active_profile("Consulting").unwrap();
        assert_eq!(reg.active_profile().name, "Consulting");

        reg.save(&dir).unwrap();
        let reloaded = ProfileRegistry::load_or_init(&dir).unwrap();
        assert_eq!(reloaded, reg);

        reg.delete_profile(&dir, biz_id).unwrap();
        assert_eq!(reg.active_profile().id, 1);
        assert!(reg.delete_profile(&dir, 1).is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn recurring_transactions_materialize_without_duplication() {
        let mut ledger = LedgerSnapshot::default();
        ledger
            .add_transaction(NewTransactionInput {
                title: "Gym Membership".to_string(),
                amount_raw: "40.00".to_string(),
                kind: TransactionKind::Expense,
                category: Category::Health,
                date: "2026-10-15".to_string(),
                note: String::new(),
                recurrence: Recurrence::Monthly,
            })
            .unwrap();

        let created = ledger.materialize_recurring("2026-12-20");
        assert_eq!(created, 2); // 2026-11-15 and 2026-12-15
        assert_eq!(ledger.transactions.len(), 3);
        // Running again on the same date creates 0 duplicates
        assert_eq!(ledger.materialize_recurring("2026-12-20"), 0);
    }

    #[test]
    fn calendar_grid_and_date_shifts_are_accurate() {
        let cal = build_month_calendar(2026, 12);
        assert_eq!(cal.title, "December 2026");
        assert_eq!(cal.cells.len(), 42);
        // 2026-12-01 is Tuesday -> Monday is padding (0), Tuesday is day 1
        assert_eq!(cal.cells[0].day, 0);
        assert_eq!(cal.cells[1].day, 1);
        assert_eq!(cal.cells[1].date_iso, "2026-12-01");
        assert_eq!(cal.cells[31].day, 31);
        assert_eq!(cal.cells[31].date_iso, "2026-12-31");

        assert_eq!(shift_iso_date_days("2026-12-09", 1), "2026-12-10");
        assert_eq!(shift_iso_date_days("2026-12-01", -1), "2026-11-30");
        assert_eq!(step_year_month(2026, 12, 1), (2027, 1));
        assert_eq!(step_year_month(2026, 1, -1), (2025, 12));
    }

    #[test]
    fn profile_pin_hashing_and_verification_work() {
        let dir = unique_temp_dir("pins");
        let mut reg = ProfileRegistry::load_or_init(&dir).unwrap();
        assert!(!reg.profile_has_pin(1));
        assert!(reg.verify_profile_pin(1, ""));

        assert!(reg.set_active_profile_biometric(true).is_err());

        assert!(reg.set_active_profile_pin("12").is_err());
        assert!(reg.set_active_profile_pin("abcd").is_err());
        reg.set_active_profile_pin("2580").unwrap();
        assert!(reg.profile_has_pin(1));
        assert!(reg.verify_profile_pin(1, "2580"));
        assert!(!reg.verify_profile_pin(1, "0000"));

        reg.set_active_profile_biometric(true).unwrap();
        assert!(reg.profile_biometric_enabled(1));

        reg.clear_active_profile_pin();
        assert!(!reg.profile_has_pin(1));
        assert!(!reg.profile_biometric_enabled(1));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn savings_goals_crud_and_contributions_work() {
        let mut ledger = LedgerSnapshot::default();
        let goal_id = ledger
            .add_savings_goal("Emergency Fund", "1000.00", "250.00", "2027-06-30")
            .unwrap();
        assert_eq!(ledger.savings_goals.len(), 1);
        assert_eq!(ledger.savings_goals[0].target_minor, 100_000);
        assert_eq!(ledger.savings_goals[0].saved_minor, 25_000);

        ledger.contribute_to_goal(goal_id, 15_000).unwrap();
        assert_eq!(ledger.savings_goals[0].saved_minor, 40_000);
        assert!((ledger.savings_goals[0].progress_ratio() - 0.4).abs() < 0.001);

        assert!(ledger.add_savings_goal("", "100.00", "", "").is_err());
        assert!(ledger.delete_savings_goal(goal_id));
        assert!(ledger.savings_goals.is_empty());
    }

    #[test]
    fn backup_json_roundtrip_and_csv_import_work() {
        let original = seed_demo_snapshot();
        let backup = backup_json_string(&original).unwrap();
        let restored = restore_snapshot_json(&backup).unwrap();
        assert_eq!(restored.transactions.len(), original.transactions.len());
        assert_eq!(restored.savings_goals.len(), original.savings_goals.len());

        let csv_payload = export_csv_string(&original);
        let mut target = LedgerSnapshot::default();
        let imported = import_csv_into_snapshot(&mut target, &csv_payload).unwrap();
        assert_eq!(imported, original.transactions.len());
        assert_eq!(target.transactions.len(), original.transactions.len());

        // Mismatched currency should fail safely without partial writes
        target.currency = Currency::Jpy;
        assert!(import_csv_into_snapshot(&mut target, &csv_payload).is_err());
    }

    #[test]
    fn monthly_trend_computes_ratios_chronologically() {
        let ledger = seed_demo_snapshot();
        let points = compute_monthly_trend(&ledger, Some("2026-12"), 4);
        assert_eq!(points.len(), 4);
        assert_eq!(points[0].month_key, "2026-09");
        assert_eq!(points[2].month_key, "2026-11");
        assert_eq!(points[3].month_key, "2026-12");
        assert!(points[3].income_minor > 0);
        assert!(points[3].expense_minor > 0);
        assert!(points[3].income_ratio <= 1.0 && points[3].expense_ratio <= 1.0);
    }

    #[test]
    fn category_filter_and_recurring_stop_work() {
        let mut ledger = seed_demo_snapshot();
        let housing_only = filtered_transactions_with_category(
            &ledger,
            Some("2026-12"),
            KindFilter::All,
            Some(Category::Housing),
            "",
        );
        assert_eq!(housing_only.len(), 1);
        assert_eq!(housing_only[0].title, "Apartment Rent");

        let active = ledger.active_recurring();
        assert_eq!(active.len(), 2);
        let first_id = active[0].id;
        ledger.stop_recurrence(first_id).unwrap();
        assert_eq!(ledger.active_recurring().len(), 1);
    }

    #[test]
    fn sqlite_database_auth_and_json_migration_work() {
        let dir = unique_temp_dir("sqlite_auth");
        // Seed legacy JSON first to verify automatic one-time migration into SQLite
        let mut legacy_reg = ProfileRegistry::load_or_init(&dir).unwrap();
        let biz = legacy_reg.add_profile("Business").unwrap();
        legacy_reg.save(&dir).unwrap();
        let mut biz_ledger = seed_demo_snapshot();
        biz_ledger.currency = Currency::Inr;
        save_atomic(&ProfileRegistry::ledger_path_for(&dir, biz), &biz_ledger).unwrap();

        let mut db = PocketDb::open_or_migrate(&dir).unwrap();
        let loaded_reg = db.load_profiles().unwrap();
        assert_eq!(loaded_reg.profiles.len(), 2);
        assert_eq!(db.load_ledger(biz).unwrap().currency, Currency::Inr);

        // Email sign-up, duplicate prevention, sign-out & sign-in
        assert!(db.sign_up_email("Yashraj", "bad-email", "secret12").is_err());
        assert!(db.sign_up_email("Yashraj", "yash@example.com", "123").is_err());
        let acc = db
            .sign_up_email("Yashraj", "Yash@Example.com", "strongpass")
            .unwrap();
        assert_eq!(acc.email, "yash@example.com");
        assert!(db.sign_up_email("Yashraj", "yash@example.com", "otherpass").is_err());
        assert_eq!(db.active_account().unwrap().unwrap().id, acc.id);

        db.sign_out().unwrap();
        assert!(db.active_account().unwrap().is_none());
        assert!(db.sign_in_email("yash@example.com", "wrong").is_err());
        let signed_in = db.sign_in_email("yash@example.com", "strongpass").unwrap();
        assert_eq!(signed_in.id, acc.id);

        // Google profile upsert hook
        let g = db
            .sign_in_google_profile("Yash Google", "google_user@gmail.com", "sub_12345")
            .unwrap();
        assert_eq!(g.provider, "google");
        assert_eq!(db.active_account().unwrap().unwrap().email, "google_user@gmail.com");

        let (accounts_n, txs_n) = db.stats_summary().unwrap();
        assert_eq!(accounts_n, 2);
        assert!(txs_n >= 20);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn custom_categories_crud_rename_budget_and_sqlite_roundtrip_work() {
        let dir = unique_temp_dir("custom_cats");
        let mut db = PocketDb::open_or_migrate(&dir).unwrap();
        let mut ledger = db.load_ledger(1).unwrap();

        assert!(ledger.add_custom_category("Housing", 0, false).is_err()); // collides with built-in
        let cid = ledger.add_custom_category("Subscriptions", 3, false).unwrap();
        assert_eq!(ledger.custom_categories[0].short_tag, "SU");

        let tx_id = ledger
            .add_transaction(NewTransactionInput {
                title: "Cloud Storage".to_string(),
                amount_raw: "15.00".to_string(),
                kind: TransactionKind::Expense,
                category: Category::Other,
                date: "2026-12-10".to_string(),
                note: String::new(),
                recurrence: Recurrence::None,
            })
            .unwrap();
        ledger.set_transaction_custom_category(tx_id, Some("Subscriptions".to_string()));
        ledger
            .set_custom_category_budget("Subscriptions", "40.00")
            .unwrap();

        let filtered = filtered_transactions_with_filter(
            &ledger,
            Some("2026-12"),
            KindFilter::All,
            &CategoryFilter::Custom("Subscriptions".to_string()),
            "",
        );
        assert_eq!(filtered.len(), 1);

        ledger.rename_custom_category(cid, "SaaS Tools").unwrap();
        assert_eq!(
            ledger.get_transaction(tx_id).unwrap().custom_category.as_deref(),
            Some("SaaS Tools")
        );

        let breakdown = compute_category_breakdown(&ledger, Some("2026-12"));
        let saas = breakdown
            .iter()
            .find(|b| b.custom_name.as_deref() == Some("SaaS Tools"))
            .unwrap();
        assert_eq!(saas.spent_minor, 1_500);
        assert_eq!(saas.limit_minor, 4_000);

        db.save_ledger(1, &ledger).unwrap();
        let mut reopened = PocketDb::open_or_migrate(&dir).unwrap();
        let reloaded = reopened.load_ledger(1).unwrap();
        assert_eq!(reloaded.custom_categories.len(), 1);
        assert_eq!(reloaded.custom_categories[0].name, "SaaS Tools");

        assert!(ledger.delete_custom_category(cid));
        assert!(ledger.get_transaction(tx_id).unwrap().custom_category.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn theme_and_privacy_preferences_persist_in_sqlite() {
        let dir = unique_temp_dir("prefs");
        let db = PocketDb::open_or_migrate(&dir).unwrap();
        assert_eq!(db.theme_mode().unwrap(), ThemeMode::System);
        assert!(!db.hide_balances().unwrap());
        assert!(!db.compact_mode().unwrap());
        assert!(db.show_overview_charts().unwrap());
        assert_eq!(db.activity_sort().unwrap(), ActivitySort::Newest);

        db.set_theme_mode(ThemeMode::Light).unwrap();
        db.set_hide_balances(true).unwrap();
        db.set_compact_mode(true).unwrap();
        db.set_show_overview_charts(false).unwrap();
        db.set_activity_sort(ActivitySort::Highest).unwrap();

        let reopened = PocketDb::open_or_migrate(&dir).unwrap();
        assert_eq!(reopened.theme_mode().unwrap(), ThemeMode::Light);
        assert!(reopened.hide_balances().unwrap());
        assert!(reopened.compact_mode().unwrap());
        assert!(!reopened.show_overview_charts().unwrap());
        assert_eq!(reopened.activity_sort().unwrap(), ActivitySort::Highest);

        reopened.set_theme_mode(ThemeMode::Dark).unwrap();
        assert_eq!(reopened.theme_mode().unwrap(), ThemeMode::Dark);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
