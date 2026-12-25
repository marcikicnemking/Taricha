fn main() {
    // Without this the program keeps the icon it was first built with.
    println!("cargo:rerun-if-changed=icons");
    tauri_build::build();
}
