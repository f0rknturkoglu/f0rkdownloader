fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");

    // exe'ye uygulama ikonunu ve sürüm bilgisini göm. İkon kaynak kimliği 1 olmalı:
    // GPUI pencere sınıfı ikonunu `LoadImageW(module, 1)` ile buradan yükler.
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon_with_id("assets/icon.ico", "1");
        res.set("FileDescription", "ForkDownloader");
        res.set("ProductName", "ForkDownloader");
        res.set("OriginalFilename", "forkdownloader.exe");
        if let Err(err) = res.compile() {
            println!("cargo:warning=Windows kaynakları gömülemedi: {err}");
        }
    }
}
