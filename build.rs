// The kinds of system this is built for, by name.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    cfg_aliases::cfg_aliases! {
        web: { target_arch = "wasm32" },
        ios: { target_os = "ios" },
        android: { target_os = "android" },
        phone: { any(ios, android) },
        desktop: { not(any(web, phone)) },
    }
}
