// Shared by the build scripts of both programs: embeds the manifest, version and icon.

fn embed(description: &str) {
    println!("cargo:rerun-if-changed=../../assets");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return;
    }
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu") {
        shadow_default_manifest();
    }
    let mut resource = winresource::WindowsResource::new();
    resource
        .set_manifest_file("../../assets/app.manifest")
        .set("FileDescription", description)
        .set("ProductName", "Rusted BG");
    let icon = "../../assets/logo/rusted-bg.ico";
    if std::path::Path::new(icon).exists() {
        resource.set_icon(icon);
    }
    resource.compile().expect("cannot embed the Windows resources");
}

/// Some MinGW distributions link a `default-manifest.o` that wins over the program's own
/// manifest. GCC searches `-B` directories first, so an object without a manifest hides it.
fn shadow_default_manifest() {
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("no-manifest");
    std::fs::create_dir_all(&out).unwrap();
    let script = out.join("empty.rc");
    std::fs::write(&script, "1000 RCDATA { 0 }\n").unwrap();
    let done = std::process::Command::new("windres")
        .arg(&script)
        .arg(out.join("default-manifest.o"))
        .status()
        .is_ok_and(|s| s.success());
    assert!(done, "windres from MinGW-w64 is needed to build with the GNU toolchain");
    println!("cargo:rustc-link-arg=-B{}", out.display().to_string().replace('\\', "/"));
}
