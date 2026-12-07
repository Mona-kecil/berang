use std::path::PathBuf;

use berang_voice::pocket::{Pocket, SAMPLE_RATE, voices};

fn model_root() -> PathBuf {
    std::env::var_os("BERANG_POCKET_ROOT")
        .map(PathBuf::from)
        .expect("set BERANG_POCKET_ROOT to a folder with Pocket installed")
}

#[test]
#[ignore = "requires the Pocket checkpoint and ONNX Runtime"]
fn pocket_streams_a_sentence_and_can_resume_after_cancellation() {
    let mut pocket = Pocket::load(&model_root(), None).unwrap();
    let mut chunks = 0;
    pocket
        .speak("This utterance is cancelled after its first chunk.", |_| {
            chunks += 1;
            false
        })
        .unwrap();
    assert_eq!(chunks, 1);

    let mut audio = Vec::new();
    pocket
        .speak(
            "The light of the lantern rippled across the dark water.",
            |chunk| {
                audio.extend(chunk);
                true
            },
        )
        .unwrap();
    assert!((SAMPLE_RATE..12 * SAMPLE_RATE).contains(&audio.len()));
    assert!(audio.iter().all(|sample| sample.is_finite()));
    assert!(audio.iter().any(|sample| sample.abs() > 0.01));
}

#[test]
#[ignore = "requires the Pocket checkpoint and ONNX Runtime"]
fn pocket_loads_all_eight_voice_embeddings() {
    let root = model_root();
    let mut pocket = Pocket::load(&root, None).unwrap();
    let names = voices(&root);
    assert_eq!(
        names,
        [
            "alba", "azelma", "cosette", "eponine", "fantine", "javert", "jean", "marius"
        ]
    );
    for name in names.iter().rev() {
        pocket.set_voice(name).unwrap();
    }
    assert!(pocket.set_voice("../alba").is_err());
}
