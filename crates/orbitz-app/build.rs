fn main() {
    #[cfg(target_os = "windows")]
    {
        let icon_path = std::path::Path::new("../../assets/orbitz.ico");
        println!("cargo:rerun-if-changed=../../assets/orbitz.ico");

        let mut res = winresource::WindowsResource::new();
        if icon_path.exists() {
            res.set_icon(icon_path.to_str().unwrap_or("../../assets/orbitz.ico"));
        }
        res.set("ProductName", "Orbitz");
        res.set("FileDescription", "Orbitz — Anime-Tactical Radial Quick-Menu");
        // Embed native PerMonitorV2 DPI awareness manifest so BOTH the wheel overlay
        // and Orbitz Studio render at true 1:1 physical HiDPI pixels (never DWM-blurred!).
        res.set_manifest(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    </windowsSettings>
  </application>
</assembly>"#,
        );
        if let Err(err) = res.compile() {
            println!("cargo:warning=Failed to embed Windows resource/manifest: {err}");
        }
    }
}
