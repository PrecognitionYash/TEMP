fn main() {
    // JS never invokes this plugin directly; Rust calls it via `RawAudioExt`.
    tauri_plugin::Builder::new(&[])
        .android_path("android")
        .build();
}
