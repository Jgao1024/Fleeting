fn main() {
    // 仅在 Windows 主机上为 exe 嵌入图标与版本信息。
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") && cfg!(windows) {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("ProductName", "Fleeting 流年");
        res.set("FileDescription", "Fleeting 流年");
        res.set("CompanyName", "Jgao");
        if let Err(e) = res.compile() {
            println!("cargo:warning=嵌入 Windows 资源失败：{e}");
        }
    }
}
