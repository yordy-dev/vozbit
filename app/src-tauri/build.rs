fn main() {
    let mut attributes=tauri_build::Attributes::new();
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        // tauri-build 2.7.3 links its manifest only into binaries, not lib tests.
        // Generate the same Common Controls v6 dependency for every target,
        // and omit the duplicate resource manifest from Tauri's binary resource.
        attributes=attributes.windows_attributes(tauri_build::WindowsAttributes::new_without_app_manifest());
        println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg=/MANIFESTDEPENDENCY:type='win32' name='Microsoft.Windows.Common-Controls' version='6.0.0.0' processorArchitecture='*' publicKeyToken='6595b64144ccf1df' language='*'");
    }
    tauri_build::try_build(attributes).expect("No se pudieron generar los recursos de Windows")
}
