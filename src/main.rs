mod bones_app;

fn main() {
    if let Err(err) = bones_app::run() {
        eprintln!("bones: {err:#}");
        std::process::exit(1);
    }
}
