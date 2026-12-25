fn main() {
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=assets/app.rc");
        println!("cargo:rerun-if-changed=assets/icon.ico");
        let _ = embed_resource::compile("assets/app.rc", embed_resource::NONE);
    }
}
