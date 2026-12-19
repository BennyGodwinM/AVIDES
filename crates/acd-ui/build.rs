// Embed the AVIDES icon in acd-ui.exe so Explorer, shortcuts, the taskbar and Alt-Tab show it.
fn main() {
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../assets/icons/acd.ico");
        res.set("ProductName", "AVIDES");
        res.set("FileDescription", "AVIDES");
        if let Err(e) = res.compile() {
            println!("cargo:warning=could not embed the Windows icon: {e}");
        }
    }
    println!("cargo:rerun-if-changed=../../assets/icons/acd.ico");
}
