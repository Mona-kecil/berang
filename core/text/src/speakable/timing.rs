const FRAME_SECONDS: f64 = 0.01;
const SILENCE_RATIO: f32 = 0.06;
/// Seconds per unit, fitted by least squares to forced-aligned word lengths in bench/timing. Only the
/// ratios matter here, since the expected lengths are scaled to fill the speech.
const WEIGHT_BASE: f64 = 0.0142;
const WEIGHT_LETTER: f64 = 0.0447;
const WEIGHT_SYLLABLE: f64 = 0.0284;
const WEIGHT_COMMA: f64 = 0.3255;
const LENGTH_SPREAD: f64 = 0.3;
const PAUSE_RATIO: f32 = 0.02;
const MIN_PAUSE: f64 = 0.1;
const QUIET_WEIGHT: f64 = 0.5;
const QUIET_SCALE: f64 = 6.0;
/// Starts are moved this much later, which halves the median error while keeping the highlight a little early.
const LEAD: f64 = 0.03;

/// When each space-separated word of `text` starts in `samples`, the voice's audio for it, in seconds.
///
/// The voice gives no timings, so they are estimated. Against forced alignment on text the fit never saw, the
/// median error is about 100 ms. See bench/timing.
pub fn word_starts(text: &str, samples: &[f32], sample_rate: f64) -> Vec<f64> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let n = words.len();
    if n == 0 {
        return Vec::new();
    }
    let hop = ((sample_rate * FRAME_SECONDS) as usize).max(1);
    let loudness: Vec<f32> = (0..samples.len())
        .step_by(hop)
        .map(|start| {
            let end = (start + hop).min(samples.len());
            let energy = samples[start..end].iter().fold(0f32, |sum, x| sum + x * x);
            (energy / (end - start) as f32).sqrt()
        })
        .collect();
    let peak = loudness.iter().copied().fold(0f32, f32::max);
    let loud = |l: &f32| *l > peak * SILENCE_RATIO;
    let (Some(on), Some(last)) = (
        loudness.iter().position(loud),
        loudness.iter().rposition(loud),
    ) else {
        return vec![0.0; n];
    };
    let frames = last + 1 - on;

    let mut expected: Vec<f64> = words
        .iter()
        .enumerate()
        .map(|(i, w)| {
            WEIGHT_BASE
                + WEIGHT_LETTER * w.chars().filter(|c| c.is_alphabetic()).count() as f64
                + WEIGHT_SYLLABLE * syllables(w)
                + if i < n - 1 && ends_clause(w) {
                    WEIGHT_COMMA
                } else {
                    0.0
                }
        })
        .collect();
    let total: f64 = expected.iter().sum();
    for e in &mut expected {
        *e = *e / total * frames as f64;
    }
    let time = |frame: usize| (on + frame) as f64 * FRAME_SECONDS + LEAD;
    if n == 1 || frames < n {
        let mut t = 0.0;
        return expected
            .iter()
            .map(|e| {
                let at = time(t as usize);
                t += e;
                at
            })
            .collect();
    }

    let top = (peak as f64 + 1e-5).ln();
    let quiet: Vec<f64> = (0..=frames)
        .map(|f| {
            (top - (loudness[(on + f).min(loudness.len() - 1)] as f64 + 1e-5).ln()) / QUIET_SCALE
        })
        .collect();

    let mut best = vec![vec![f64::NEG_INFINITY; frames + 1]; n + 1];
    let mut from = vec![vec![0usize; frames + 1]; n + 1];
    best[0][0] = 0.0;
    for i in 1..=n {
        let mean = expected[i - 1];
        let spread = (LENGTH_SPREAD * mean).max(2.0);
        let window = (3.0 * mean) as usize + 10;
        for t in (if i == n { frames } else { 1 })..=frames {
            let mut top = f64::NEG_INFINITY;
            let mut arg = 0;
            for length in 1..=t.min(window) {
                let before = best[i - 1][t - length];
                if before > f64::NEG_INFINITY {
                    let z = (length as f64 - mean) / spread;
                    let score = before - 0.5 * z * z;
                    if score > top {
                        top = score;
                        arg = t - length;
                    }
                }
            }
            best[i][t] = top + if i < n { QUIET_WEIGHT * quiet[t] } else { 0.0 };
            from[i][t] = arg;
        }
    }
    let mut starts = vec![0usize; n];
    let mut t = frames;
    for i in (1..=n).rev() {
        t = from[i][t];
        starts[i - 1] = t;
    }
    let silent = |f: usize| loudness[on + f] <= peak * PAUSE_RATIO;
    for i in 1..n {
        if !silent(starts[i]) {
            continue;
        }
        let mut end = starts[i];
        while end < frames - 1 && silent(end) {
            end += 1;
        }
        let mut begin = starts[i];
        while begin > 0 && silent(begin - 1) {
            begin -= 1;
        }
        if (end - begin) as f64 * FRAME_SECONDS >= MIN_PAUSE {
            starts[i] = end.min(if i < n - 1 { starts[i + 1] } else { end });
        }
    }
    starts.into_iter().map(time).collect()
}

fn ends_clause(word: &str) -> bool {
    word.chars()
        .rfind(|c| !"\"')]}”’".contains(*c))
        .is_some_and(|c| ",;:—–".contains(c))
}

fn syllables(word: &str) -> f64 {
    let letters: String = word
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphabetic())
        .collect();
    let mut groups = 0;
    let mut in_vowel = false;
    for c in letters.chars() {
        let vowel = "aeiouy".contains(c);
        if vowel && !in_vowel {
            groups += 1;
        }
        in_vowel = vowel;
    }
    if letters.ends_with('e') && !letters.ends_with("le") && groups > 1 {
        groups -= 1;
    }
    f64::from(groups.max(1))
}
