use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

use anyhow::{Context, Result};
use ort::environment::Environment;
use ort::session::Session;
use ort::session::builder::GraphOptimizationLevel;

static ENVIRONMENTS: LazyLock<Mutex<HashMap<PathBuf, Environment>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn runtime_path(runtime: Option<&Path>) -> PathBuf {
    let override_path = std::env::var_os("ORT_DYLIB_PATH").filter(|path| !path.is_empty());
    let library_name = format!(
        "{}onnxruntime{}",
        std::env::consts::DLL_PREFIX,
        std::env::consts::DLL_SUFFIX
    );
    runtime
        .or(override_path.as_deref().map(Path::new))
        .unwrap_or(Path::new(&library_name))
        .to_path_buf()
}

/// Loads ONNX Runtime once per resolved library path and reuses the environment across voice reloads.
pub(crate) fn environment(runtime: Option<&Path>, engine: &str) -> Result<Environment> {
    let path = runtime_path(runtime);
    if let Some(cached) = ENVIRONMENTS.lock().unwrap().get(&path) {
        return Ok(cached.clone());
    }
    let env = ort::init_from(&path)
        .with_context(|| format!("{engine} couldn't load ONNX Runtime at {}.", path.display()))?
        .build()?;
    let mut cache = ENVIRONMENTS.lock().unwrap();
    Ok(cache.entry(path).or_insert(env).clone())
}

pub(crate) fn open(environment: &Environment, path: &Path, threads: usize) -> ort::Result<Session> {
    Session::builder(environment)?
        .with_intra_threads(threads)?
        .with_intra_op_spinning(false)?
        .with_inter_threads(1)?
        .commit_from_file(path)
}

/// Opens a pre-optimized model with minimal startup cost: skips redundant graph passes and eager weight prepacking.
pub(crate) fn open_preoptimized(
    environment: &Environment,
    path: &Path,
    threads: usize,
) -> ort::Result<Session> {
    Session::builder(environment)?
        .with_intra_threads(threads)?
        .with_intra_op_spinning(false)?
        .with_inter_threads(1)?
        .with_optimization_level(GraphOptimizationLevel::Disable)?
        .with_prepacking(false)?
        .commit_from_file(path)
}

/// Optimizes `model_bytes` with Level3 and writes the resulting graph to `optimized_path`.
pub(crate) fn optimize_from_memory(
    environment: &Environment,
    model_bytes: &[u8],
    optimized_path: &Path,
    threads: usize,
) -> ort::Result<Session> {
    Session::builder(environment)?
        .with_intra_threads(threads)?
        .with_intra_op_spinning(false)?
        .with_inter_threads(1)?
        .with_optimization_level(GraphOptimizationLevel::Level3)?
        .with_optimized_model_path(optimized_path)?
        .with_prepacking(false)?
        .commit_from_memory(model_bytes)
}
