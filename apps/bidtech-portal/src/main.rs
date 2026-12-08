fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    log::error!("bidtech-portal: not ready yet");
    std::process::exit(1);
}
