#![feature(mpmc_channel)]
mod bones_app;

fn main() {
    // colored::control::set_override(true);
    bones_app::run();
}
