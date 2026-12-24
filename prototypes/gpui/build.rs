//! Puts Khipu's own icon and its name on the prototype's executable.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let mut res = winresource::WindowsResource::new();
    res.set_icon("../../assets/khipu/app/Khipu.ico");
    res.set("ProductName", "Khipu Dev GPUI");
    res.set("FileDescription", "Khipu Dev GPUI");
    res.set("CompanyName", "Alex Palacios");
    if let Err(e) = res.compile() {
        println!("cargo:warning=no icon or version on the exe ({e})");
    }
}
