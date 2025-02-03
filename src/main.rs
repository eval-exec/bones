#![feature(mpmc_channel)]
mod bones_app;

fn main() {
    env_logger::init();
    bones_app::run();
}
