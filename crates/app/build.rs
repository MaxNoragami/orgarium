//! Embed the app icon in Windows builds. GPUI loads icon resource 1 for its windows.
use std::path::PathBuf;

fn main() {
    let dir = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap())
        .join("../../packaging/windows");
    for file in ["orgarium.rc", "orgarium.ico"] {
        println!("cargo:rerun-if-changed={}", dir.join(file).display());
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile(
            dir.join("orgarium.rc"),
            embed_resource::ParamsIncludeDirs([&dir]),
        )
        .manifest_optional()
        .unwrap();
    }
}
