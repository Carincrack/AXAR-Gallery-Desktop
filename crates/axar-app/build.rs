fn main() {
    // Icono y versión del .exe (recurso de Windows). Solo en Windows.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=axar.rc");
        println!("cargo:rerun-if-changed=../../recursos/icono/axar.ico");
        embed_resource::compile("axar.rc", embed_resource::NONE)
            .manifest_optional()
            .unwrap();
    }
}
