fn main() {
    slint_build::compile("ui/app.slint").expect("Slint build failed");

    // Embed icon.ico into the exe when present; build must succeed without it.
    #[cfg(windows)]
    {
        if std::path::Path::new("icon.ico").exists() {
            let mut res = winres::WindowsResource::new();
            res.set_icon("icon.ico");
            if let Err(e) = res.compile() {
                println!("cargo:warning=winres failed: {e}");
            }
        }
    }
}
