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

/// Names the ONNX Runtime build and the CPU an optimized graph is made for. Level 3 optimization picks fused kernels
/// and layouts by what the CPU can do, so a graph saved for one build or CPU must not be reopened on another. Call it
/// after `environment`, which loads the library.
pub(crate) fn graph_cache_key() -> String {
    cache_key(&[
        ort::info(),
        std::env::consts::OS,
        std::env::consts::ARCH,
        &cpu_features(),
    ])
}

fn cache_key(parts: &[&str]) -> String {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    for part in parts {
        hash.update((part.len() as u64).to_le_bytes());
        hash.update(part.as_bytes());
    }
    hex::encode(hash.finalize())[..16].to_owned()
}

fn cpu_features() -> String {
    #[allow(unused_mut)]
    let mut names: Vec<&str> = Vec::new();
    #[allow(unused_macros)]
    macro_rules! detect {
        ($detect:ident: $($name:tt),+) => {
            $(if std::arch::$detect!($name) {
                names.push($name);
            })+
        };
    }
    #[cfg(target_arch = "aarch64")]
    detect!(is_aarch64_feature_detected: "neon", "dotprod", "i8mm", "bf16", "fp16", "sve", "sve2");
    #[cfg(target_arch = "x86_64")]
    detect!(
        is_x86_feature_detected: "sse4.2", "avx", "avx2", "fma", "avx512f", "avx512bw", "avx512vl", "avx512vnni",
        "avxvnni"
    );
    names.join(",")
}

pub(crate) fn open(environment: &Environment, path: &Path, threads: usize) -> ort::Result<Session> {
    Session::builder(environment)?
        .with_intra_threads(threads)?
        .with_intra_op_spinning(false)?
        .with_inter_threads(1)?
        .commit_from_file(path)
}

/// Opens a pre-optimized model with minimal startup cost by skipping the graph passes it already went through.
/// Weight prepacking stays on: without it, `MatMulNBits` falls back to an FP32 path and the audio no longer matches
/// what ONNX Runtime produces from the original model.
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
        .commit_from_memory(model_bytes)
}

#[cfg(test)]
mod tests {
    use super::cache_key;

    #[test]
    fn the_graph_cache_key_follows_the_runtime_build_and_the_cpu() {
        let key = cache_key(&["rel-1.32.0", "macos", "aarch64", "neon,dotprod"]);
        assert_eq!(
            key,
            cache_key(&["rel-1.32.0", "macos", "aarch64", "neon,dotprod"])
        );
        assert_ne!(
            key,
            cache_key(&["rel-1.33.0", "macos", "aarch64", "neon,dotprod"])
        );
        assert_ne!(
            key,
            cache_key(&["rel-1.32.0", "macos", "aarch64", "neon,dotprod,i8mm"])
        );
        assert_ne!(
            key,
            cache_key(&["rel-1.32.0macos", "", "aarch64", "neon,dotprod"])
        );
    }
}
