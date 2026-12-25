use std::path::PathBuf;
use std::process::Command;

fn compile_shader(shader_dir: &PathBuf, out_dir: &PathBuf, file: &str) {
    let src = shader_dir.join(file);
    let dst = out_dir.join(format!("{}.spv", file));
    println!("cargo:rerun-if-changed={}", src.display());
    let status = Command::new("glslangValidator")
        .arg("-V")
        .arg("--target-env")
        .arg("vulkan1.2")
        .arg(format!("-I{}", shader_dir.display()))
        .arg("-o")
        .arg(&dst)
        .arg(&src)
        .status()
        .unwrap_or_else(|e| panic!("impossible de lancer glslangValidator : {e}"));
    if !status.success() {
        panic!("échec de compilation du shader {}", file);
    }
}

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let shader_dir = manifest.join("shaders");
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed=shaders/rt_common.glsl");
    let shaders = [
        "rt.rgen",
        "miss_sky.rmiss",
        "miss_shadow.rmiss",
        "hit.rchit",
        "bloom.comp",
        "post.comp",
        "fullscreen.vert",
        "fxaa.frag",
        "ui.vert",
        "ui.frag",
        "cracktro.frag",
    ];
    for file in shaders {
        compile_shader(&shader_dir, &out_dir, file);
    }

    // Ressource Windows : icône de l'exécutable (uniquement en cross-compilation Windows).
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let ico = manifest.join("assets").join("icon.ico");
        let rc = out_dir.join("neon_chomp_rt.rc");
        let res = out_dir.join("neon_chomp_rt.res");
        std::fs::write(&rc, format!("1 ICON \"{}\"\n", ico.display())).expect("écriture .rc");
        let status = Command::new("llvm-rc")
            .arg("/fo")
            .arg(&res)
            .arg(&rc)
            .status()
            .unwrap_or_else(|e| panic!("impossible de lancer llvm-rc : {e}"));
        if !status.success() {
            panic!("échec de compilation de la ressource Windows");
        }
        println!("cargo:rustc-link-arg-bins={}", res.display());
    }
}
