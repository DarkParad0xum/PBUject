#![windows_subsystem = "windows"]

fn main() {
    std::process::exit(portaject::launch::launcher_main(&portaject::apps::THUNDERBIRD_DAILY));
}
