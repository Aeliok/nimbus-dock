// no C runtime at all inside Explorer: Windows calls DllMain directly
fn main() {
    println!("cargo:rustc-cdylib-link-arg=/ENTRY:DllMain");
    println!("cargo:rustc-cdylib-link-arg=/NODEFAULTLIB");
}
