// Ссылки на системные libvpx (VP9, BSD-3-Clause) и libopus (Opus, BSD-3-Clause) через pkg-config.
// Ставятся на CI через brew; локально ничего не собирается (правило владельца).
use std::process::Command;

fn main() {
    for lib in ["vpx", "opus"] {
        let out = Command::new("pkg-config")
            .args(["--libs", lib])
            .output()
            .expect("pkg-config не найден");
        if !out.status.success() {
            panic!("нет pkg-config-описания для {lib}: поставьте через brew");
        }
        for tok in String::from_utf8_lossy(&out.stdout).split_whitespace() {
            if let Some(p) = tok.strip_prefix("-L") {
                println!("cargo:rustc-link-search=native={p}");
            } else if let Some(l) = tok.strip_prefix("-l") {
                println!("cargo:rustc-link-lib={l}");
            }
        }
    }
    println!("cargo:rerun-if-changed=build.rs");
}
