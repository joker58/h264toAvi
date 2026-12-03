//! Windows executable resources: application icon and VERSIONINFO.
//!
//! The window icon is also generated at runtime by `main.rs`; this build
//! resource provides the shell icon shown in Explorer, the taskbar shortcut and
//! the file-properties dialog.

fn main() {
    println!("cargo:rerun-if-changed=assets/app.ico");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=CARGO_PKG_VERSION");

    #[cfg(windows)]
    {
        let version = std::env::var("CARGO_PKG_VERSION").expect("CARGO_PKG_VERSION");
        let numeric_version = format!("{version}.0");

        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("assets/app.ico");
        resource.set("FileDescription", "H.264 to AVI Converter for Windows");
        resource.set("ProductName", "H.264 to AVI Converter");
        resource.set("CompanyName", "joker58");
        resource.set("LegalCopyright", "Copyright (c) 2026 joker58");
        resource.set("FileVersion", &numeric_version);
        resource.set("ProductVersion", &numeric_version);
        resource.set("OriginalFilename", "H264toAVI.exe");
        resource.set("InternalName", "H264toAVI");
        resource.set(
            "Comments",
            "Convert H.264 video from MP4/MKV/MOV/TS to AVI and repair DVR seeking.",
        );

        resource
            .compile()
            .expect("failed to compile Windows icon/version resources");
    }
}
