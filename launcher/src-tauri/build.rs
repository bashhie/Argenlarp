fn main() {
    println!("cargo:rerun-if-env-changed=ARGENLARP_VODKA_SHA256");
    println!("cargo:rerun-if-env-changed=ARGENLARP_VODKA_MANIFEST_SHA256");
    println!("cargo:rerun-if-changed=icons/icon.ico");
    tauri_build::build();
}
