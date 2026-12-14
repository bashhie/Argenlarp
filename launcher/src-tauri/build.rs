fn main() {
    println!("cargo:rerun-if-env-changed=ARGENLARP_VODKA_SHA256");
    println!("cargo:rerun-if-env-changed=ARGENLARP_VODKA_MANIFEST_SHA256");
    println!("cargo:rerun-if-env-changed=ARGENLARP_RUNTIME_SOURCE_COMMIT");
    println!("cargo:rerun-if-env-changed=ARGENLARP_RUNTIME_SOURCE_TREE");
    println!("cargo:rerun-if-env-changed=ARGENLARP_UPDATE_ED25519_PUBLIC_KEY");
    println!("cargo:rerun-if-changed=icons/icon.ico");
    tauri_build::build();
}
