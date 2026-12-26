#![windows_subsystem = "windows"]

fn main() {
    std::process::exit(pbuject::launch::launcher_main(&pbuject::apps::FIREFOX_DEVEDITION));
}
