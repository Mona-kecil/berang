use std::fmt::Write as _;
use std::{env, fs, path::PathBuf};

fn main() {
    let root =
        PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("../mac/App/Previews");
    println!("cargo:rerun-if-changed={}", root.display());
    let mut catalog = String::from("&[\n");
    for (folder, engine) in [
        ("phonon", "Phonon"),
        ("kitten", "Kitten"),
        ("pocket", "Pocket"),
    ] {
        let mut paths: Vec<_> = fs::read_dir(root.join(folder))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "m4a"))
            .collect();
        paths.sort();
        for path in paths {
            let name = path.file_stem().unwrap().to_str().unwrap();
            writeln!(
                catalog,
                "    (Engine::{engine}, {name:?}, include_bytes!({:?})),",
                path.to_str().unwrap()
            )
            .unwrap();
        }
    }
    catalog.push_str("]\n");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("previews.rs"), catalog).unwrap();
}
