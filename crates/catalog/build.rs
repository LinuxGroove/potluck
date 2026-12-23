//! Lists the covers of Potluck's own mini games (assets/covers/ID.jpg) for
//! covers.rs to build in.

fn main() {
    let dir = std::path::Path::new("../../assets/covers");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={}", if dir.exists() { "../../assets/covers" } else { "../../assets" });
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .map(|d| d.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "jpg")).collect())
        .unwrap_or_default();
    files.sort();
    let mut out = String::from("pub const COVERS: &[(&str, &[u8])] = &[\n");
    for p in files {
        let id = p.file_stem().unwrap().to_string_lossy().to_string();
        let abs = std::fs::canonicalize(&p).unwrap();
        out += &format!("    ({id:?}, include_bytes!({:?})),\n", abs.to_string_lossy());
    }
    out += "];\n";
    std::fs::write(std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("covers.rs"), out).unwrap();
}
