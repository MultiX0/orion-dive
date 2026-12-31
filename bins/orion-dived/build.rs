//! The name and the picture under which Windows lists this program, in the task manager and among the programs that start with it.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") { return; }
    let icon = "../../app/windows/runner/resources/app_icon.ico";
    println!("cargo:rerun-if-changed={icon}");
    winresource::WindowsResource::new().set_icon(icon).set("ProductName", "Orion Dive").set("FileDescription", "Orion Dive").set("CompanyName", "MultiX0")
        .set("LegalCopyright", "Copyright (c) 2026 MultiX0, MIT License").set("OriginalFilename", "orion-dived.exe").compile().expect("the icon cannot be put into the program");
}
