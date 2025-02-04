#![feature(mpmc_channel)]
mod bones_app;

fn main() {
    colored::control::set_override(true);
    env_logger::init();
    bones_app::run();
}
