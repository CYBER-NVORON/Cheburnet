use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=assets/cheburnet.ico");
    let target = std::env::var("TARGET").unwrap_or_default();
    if target.contains("windows") {
        let out_dir = std::env::var("OUT_DIR").unwrap();
        let res_path = format!("{}/app.res", out_dir);
        let status = Command::new("x86_64-w64-mingw32-windres")
            .args(["app.rc", "-O", "coff", "-o", &res_path])
            .status();

        match status {
            Ok(st) if st.success() => println!("cargo:rustc-link-arg-bin=cheburnet={}", res_path),
            other => panic!("Failed to compile Windows icon and manifest: {:?}", other),
        }
    }
}
