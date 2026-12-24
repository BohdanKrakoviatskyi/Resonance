fn main() {
    // gpui's Windows backend loads the window icon from resource ID 1 of the executable.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile("assets/windows/resonance.rc", embed_resource::NONE)
            .manifest_optional()
            .unwrap();
    }
}
