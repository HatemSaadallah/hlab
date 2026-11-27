//! On Windows, embed the rlab icon in rlab-studio.exe so Explorer and the taskbar show it.

fn main() {
    println!("cargo:rerun-if-changed=../../assets/brand/rlab.ico");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("../../assets/brand/rlab.ico");
        resource
            .compile()
            .expect("embed the Windows icon in rlab-studio.exe");
    }
}
