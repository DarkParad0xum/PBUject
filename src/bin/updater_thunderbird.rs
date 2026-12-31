#![windows_subsystem = "windows"]

fn main() {
    std::process::exit(portaject::ui::run(Some(&portaject::apps::THUNDERBIRD)));
}
