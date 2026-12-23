/// The main window may call every app command, so its capability is the list of commands the
/// app declares. Declaring them makes Tauri deny, per window, whatever is not granted.
/// `scripts/guards/check-capabilities.ts` fails when a registered command is missing there.
const MAIN_CAPABILITY: &str = include_str!("capabilities/main.json");

fn main() {
    let commands: Vec<&'static str> = MAIN_CAPABILITY
        .split('"')
        .filter_map(|entry| entry.strip_prefix("allow-"))
        .map(|name| &*name.replace('-', "_").leak())
        .collect();
    let attributes = tauri_build::Attributes::new()
        .app_manifest(tauri_build::AppManifest::new().commands(commands.leak()));
    if let Err(error) = tauri_build::try_build(attributes) {
        eprintln!("{error:#}");
        std::process::exit(1);
    }
}
