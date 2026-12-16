fn main() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::args().nth(1).as_deref() == Some("--pick-source") {
        return lushell::source_picker::run();
    }
    if std::env::args().nth(1).as_deref() == Some("--polkit") {
        return lushell::run_polkit();
    }
    lushell::run()
}
