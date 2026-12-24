fn main() {
    println!("cargo::rustc-check-cfg=cfg(ytdlp_standalone)");
    tauri_build::build()
}
