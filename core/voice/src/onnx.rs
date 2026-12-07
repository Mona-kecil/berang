use std::path::Path;

use anyhow::{Context, Result};
use ort::{environment::Environment, session::Session};

pub(crate) fn environment(runtime: Option<&Path>, engine: &str) -> Result<Environment> {
    let override_path = std::env::var_os("ORT_DYLIB_PATH").filter(|path| !path.is_empty());
    let library_name = format!(
        "{}onnxruntime{}",
        std::env::consts::DLL_PREFIX,
        std::env::consts::DLL_SUFFIX
    );
    let runtime = runtime
        .or(override_path.as_deref().map(Path::new))
        .unwrap_or(Path::new(&library_name));
    Ok(ort::init_from(runtime)
        .with_context(|| {
            format!(
                "{engine} couldn't load ONNX Runtime at {}.",
                runtime.display()
            )
        })?
        .build()?)
}

pub(crate) fn open(
    environment: &ort::environment::Environment,
    path: &Path,
    threads: usize,
) -> ort::Result<Session> {
    Session::builder(environment)?
        .with_intra_threads(threads)?
        .with_intra_op_spinning(false)?
        .with_inter_threads(1)?
        .commit_from_file(path)
}
