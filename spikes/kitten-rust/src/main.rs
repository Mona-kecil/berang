//! Kitten TTS 2 nano from Rust: phonemes for text, the `bench/sounds` score, and the `bench/corpus.json` timing.

use anyhow::{bail, Context, Result};
use kitten_rust::g2p::{default_g2p_dir, Phonemizer};
use kitten_rust::{bench, sounds};
use std::collections::BTreeMap;
use std::io::BufRead;
use std::path::PathBuf;

const USAGE: &str = "usage:
  kitten-rust phonemes [options] <text | ->           phonemes for the text; '-' reads one text per line from stdin
  kitten-rust phonemes-of [options] <prepared.json>   phonemes for each text of a prepared.json, as JSON
  kitten-rust sounds [options] <cases.tsv>            scores the file as `berang-say sounds` does
  kitten-rust bench [options] <corpus.json> <out-dir> times the voice as bench/adapters/common.py does
options:
  --g2p <dir>            Misaki's lexicons and BART (default: where Berang installs them)
  --embedded-lexicons    use the lexicons misaki-rs carries instead
  --prepared <file>      cleaned chunks per text, from scripts/prepared.sh (sounds)
  --model <dir>          the Kitten model folder (bench; default: $KITTEN_MODEL)
  --voice <name>         default eleanor
  --threads <n>          default 4
  --passages <a,b>       only these passages (bench)";

struct Options {
    g2p: PathBuf,
    embedded: bool,
    prepared: Option<PathBuf>,
    model: Option<PathBuf>,
    voice: String,
    threads: usize,
    passages: Option<String>,
    rest: Vec<String>,
}

fn options(args: impl Iterator<Item = String>) -> Result<Options> {
    let mut o = Options {
        g2p: default_g2p_dir(),
        embedded: false,
        prepared: None,
        model: std::env::var_os("KITTEN_MODEL").map(PathBuf::from),
        voice: "eleanor".into(),
        threads: 4,
        passages: None,
        rest: Vec::new(),
    };
    let mut args = args.peekable();
    while let Some(a) = args.next() {
        let mut value = |name: &str| args.next().with_context(|| format!("{name} needs a value"));
        match a.as_str() {
            "--g2p" => o.g2p = value("--g2p")?.into(),
            "--embedded-lexicons" => o.embedded = true,
            "--prepared" => o.prepared = Some(value("--prepared")?.into()),
            "--model" => o.model = Some(value("--model")?.into()),
            "--voice" => o.voice = value("--voice")?,
            "--threads" => o.threads = value("--threads")?.parse()?,
            "--passages" => o.passages = Some(value("--passages")?),
            _ => o.rest.push(a),
        }
    }
    Ok(o)
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let Some(command) = args.next() else { bail!("{USAGE}") };
    let o = options(args)?;
    match command.as_str() {
        "phonemes" => {
            let phonemizer = Phonemizer::load(&o.g2p, o.embedded)?;
            match o.rest.as_slice() {
                [dash] if dash == "-" => {
                    for line in std::io::stdin().lock().lines() {
                        println!("{}", phonemizer.phonemes(&line?)?);
                    }
                }
                [] => bail!("{USAGE}"),
                text => println!("{}", phonemizer.phonemes(&text.join(" "))?),
            }
        }
        "phonemes-of" => {
            let [file] = o.rest.as_slice() else { bail!("{USAGE}") };
            let phonemizer = Phonemizer::load(&o.g2p, o.embedded)?;
            let prepared = sounds::read_prepared(file.as_ref())?;
            let said: BTreeMap<&String, String> = prepared.keys().map(|t| Ok((t, sounds::said(&phonemizer, &prepared, t)?))).collect::<Result<_>>()?;
            println!("{}", serde_json::to_string_pretty(&said)?);
        }
        "sounds" => {
            let [tsv] = o.rest.as_slice() else { bail!("{USAGE}") };
            let phonemizer = Phonemizer::load(&o.g2p, o.embedded)?;
            let prepared = o.prepared.as_deref().map(sounds::read_prepared).transpose()?.unwrap_or_default();
            sounds::run(&phonemizer, &prepared, tsv.as_ref())?;
        }
        "bench" => {
            let [corpus, out] = o.rest.as_slice() else { bail!("{USAGE}") };
            let model = o.model.context("--model or KITTEN_MODEL names the Kitten folder")?;
            bench::run(corpus.as_ref(), out.as_ref(), &model, &o.g2p, &o.voice, o.threads, o.passages.as_deref(), o.embedded)?;
        }
        _ => bail!("{USAGE}"),
    }
    Ok(())
}
