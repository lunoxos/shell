fn main() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::args().nth(1).as_deref() == Some("--pick-source") {
        return lushell::source_picker::run();
    }
    lushell::run()
}
