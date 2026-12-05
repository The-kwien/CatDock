//! Windows 资源编译：把 `src/data/app.ico` 嵌入可执行文件，并写入版本信息。
//!
//! 只有 Windows 目标需要资源；找不到资源编译器时给出警告而不是让构建失败，
//! 这样在没有 Windows SDK 的环境里仍然可以正常 `cargo build`。

fn main() {
    println!("cargo:rerun-if-changed=src/data/app.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut resource = winres::WindowsResource::new();
    resource.set_icon("src/data/app.ico");
    resource.set("FileDescription", "Cat Dock");
    resource.set("ProductName", "Cat Dock");
    resource.set("FileVersion", env!("CARGO_PKG_VERSION"));
    resource.set("ProductVersion", env!("CARGO_PKG_VERSION"));
    resource.set("OriginalFilename", "CatDock.exe");
    if let Err(err) = resource.compile() {
        println!("cargo:warning=编译 Windows 资源失败（图标/版本信息未嵌入）: {err}");
    }
}


