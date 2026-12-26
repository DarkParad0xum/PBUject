//! Bettet Symbol, Manifest und Versionsinformation in jede Binary ein.

fn main() {
    // Jedes Programm in src/bin hat eine gleichnamige .rc
    let mut bins: Vec<String> = std::fs::read_dir("src/bin").unwrap().filter_map(|e| Some(e.ok()?.path().file_stem()?.to_str()?.to_string())).collect();
    bins.sort();
    println!("cargo:rerun-if-changed=src/bin");
    // Versionsressource aus Cargo.toml, damit sie nie von der Paketversion abweicht
    let major = env!("CARGO_PKG_VERSION_MAJOR");
    let minor = env!("CARGO_PKG_VERSION_MINOR");
    let patch = env!("CARGO_PKG_VERSION_PATCH");
    let macros = [
        format!("PU_VER_MAJOR={major}"),
        format!("PU_VER_MINOR={minor}"),
        format!("PU_VER_PATCH={patch}"),
        format!("PU_VER_STR=\"{major}.{minor}.{patch}.0\""),
    ];
    for bin in bins {
        println!("cargo:rerun-if-changed=res/{bin}.rc");
        embed_resource::compile_for(format!("res/{bin}.rc"), [bin.as_str()], &macros)
            .manifest_required()
            .unwrap();
    }
    println!("cargo:rerun-if-changed=res/common.rc");
    println!("cargo:rerun-if-changed=res/app.manifest");
    println!("cargo:rerun-if-changed=icons");
}
