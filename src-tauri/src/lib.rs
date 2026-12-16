mod commands;
mod db;
mod error;
mod fahrenheit;
mod guess;
mod import;
mod payee;
mod posting;
mod reports;
mod sync;

use commands::*;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let conn = db::open(&dir.join("fahrenhyper.db"))?;
            app.manage(AppState(std::sync::Mutex::new(conn)));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_settings, save_settings, test_connection,
            list_profiles, save_profile, delete_profile,
            inspect_csv, import_csv, list_imports, undo_import, coverage,
            list_txns, update_txn, approve, set_status, reguess, post_ready,
            sync_now, list_accounts, list_classes, create_account,
            list_rules, save_rule, delete_rule,
            month_totals, balances, ledger_lines, ledger_range, recurring, forecast,
            list_budgets, set_budget, list_plans, save_plan, delete_plan,
            get_pref, set_pref,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Fahrenhyper");
}
