// Ressources Windows : icône, informations de version et manifeste.
// En release, l'application demande les droits administrateur (comme la version Electron) ;
// en debug elle reste en mode standard pour faciliter le développement.

fn main() {
    println!("cargo:rerun-if-changed=build/icon.ico");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let release = std::env::var("PROFILE").as_deref() == Ok("release");
    let level = if release { "requireAdministrator" } else { "asInvoker" };
    let manifest = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity type="win32" name="RGA.Tools" version="{v}.0" processorArchitecture="*"/>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security><requestedPrivileges><requestedExecutionLevel level="{level}" uiAccess="false"/></requestedPrivileges></security>
  </trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application><supportedOS Id="{{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}}"/></application>
  </compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
      <longPathAware xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">true</longPathAware>
    </windowsSettings>
  </application>
  <dependency><dependentAssembly><assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/></dependentAssembly></dependency>
</assembly>
"#,
        v = env!("CARGO_PKG_VERSION"),
    );
    let mut res = winresource::WindowsResource::new();
    res.set_icon("build/icon.ico")
        .set("ProductName", "RGA Tools")
        .set("FileDescription", "RGA Tools — boîte à outils technicien")
        .set("CompanyName", "RGA Informatique")
        .set("LegalCopyright", "© RGA Informatique")
        .set("OriginalFilename", "RGA Tools.exe")
        .set_manifest(&manifest);
    if let Err(e) = res.compile() {
        println!("cargo:warning=Ressources Windows non intégrées : {e}");
    }
}
