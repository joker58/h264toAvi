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
        // rfd's MessageDialog uses TaskDialogIndirect, which only exists in
        // Common Controls 6. Without this manifest the loader resolves
        // comctl32 5.82 and the process exits with 0xC0000139 before main().
        resource.set_manifest(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity version="1.0.0.0" processorArchitecture="*" name="H264toAVI" type="win32"/>
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
      <longPathAware xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">true</longPathAware>
    </windowsSettings>
  </application>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
    </application>
  </compatibility>
</assembly>"#,
        );

        resource
            .compile()
            .expect("failed to compile Windows icon/version resources");
    }
}
