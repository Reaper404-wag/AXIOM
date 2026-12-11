fn main() {
    if let Err(e) = axiom::cli::run() {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
