fn main() {
    let data_dir = pocketledger_app::default_data_dir();
    if let Err(err) = pocketledger_app::run_with_data_dir(data_dir) {
        eprintln!("PocketLedger failed to start: {err}");
        std::process::exit(1);
    }
}
