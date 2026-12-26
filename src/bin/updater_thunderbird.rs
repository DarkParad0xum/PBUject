#![windows_subsystem = "windows"]

fn main() {
    std::process::exit(pbuject::ui::run(Some(&pbuject::apps::THUNDERBIRD)));
}
