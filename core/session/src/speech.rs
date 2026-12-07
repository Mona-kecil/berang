//! Voice preparation and reading effects from model/Player.tla. The worker owns each inference call.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use anyhow::{Result, ensure};
use berang_text::speakable::{Chunk, SourceSpan, UrlStyle, prepare, word_starts};
use berang_voice::audio::{Gate, Session, VOICE_RATE};
use berang_voice::{install, kitten, ocr, phonon::InstalledPhonon, pocket};

use crate::{Engine, Page, Voice};

#[derive(Clone, Debug)]
pub struct VoicePaths {
    pub phonon: PathBuf,
    pub kitten: PathBuf,
    pub pocket: PathBuf,
    pub runtime: Option<PathBuf>,
    pub ocr: Option<PathBuf>,
}

impl VoicePaths {
    pub(crate) fn installed(&self, engine: Engine) -> bool {
        match engine {
            Engine::Phonon => !InstalledPhonon::voices(&self.phonon).is_empty(),
            Engine::Kitten => kitten::is_installed(&self.kitten),
            Engine::Pocket => pocket::is_installed(&self.pocket),
        }
    }

    pub fn download_size(&self, engine: Engine) -> u64 {
        Self::voice_bytes(engine) + self.ocr_bytes()
    }

    fn voice_bytes(engine: Engine) -> u64 {
        match engine {
            Engine::Phonon => install::download_size(),
            Engine::Kitten => kitten::download_size(),
            Engine::Pocket => pocket::download_size(),
        }
    }

    fn ocr_bytes(&self) -> u64 {
        self.ocr.as_deref().map_or(0, ocr::remaining_bytes)
    }

    pub(crate) fn install(
        &self,
        engine: Engine,
        mut progress: impl FnMut(f64) -> bool,
    ) -> Result<()> {
        let ocr_bytes = self.ocr_bytes();
        let share = ocr_bytes as f64 / (Self::voice_bytes(engine) + ocr_bytes) as f64;
        if let Some(root) = &self.ocr
            && ocr_bytes != 0
        {
            ocr::install(root, |fraction| progress(fraction * share))?;
        }
        let progress = |fraction| progress(share + (1.0 - share) * fraction);
        match engine {
            Engine::Phonon => install::install(&self.phonon, progress),
            Engine::Kitten => kitten::install(&self.kitten, progress),
            Engine::Pocket => pocket::install(&self.pocket, progress),
        }
    }

    fn voices(&self, engine: Engine) -> Vec<String> {
        match engine {
            Engine::Phonon => InstalledPhonon::voices(&self.phonon),
            Engine::Kitten => kitten::voices(&self.kitten).unwrap_or_default(),
            Engine::Pocket => pocket::voices(&self.pocket),
        }
    }

    pub(crate) fn load(&self, mut voice: Voice) -> Result<(Voice, Model)> {
        let names = self.voices(voice.engine);
        if !names.contains(&voice.name) {
            let default = match voice.engine {
                Engine::Phonon => "default",
                Engine::Kitten => "eleanor",
                Engine::Pocket => "alba",
            };
            if let Some(name) = names
                .iter()
                .find(|name| *name == default)
                .or_else(|| names.first())
            {
                voice.name.clone_from(name);
            }
        }
        let mut model = Model::load(voice.engine, self)?;
        model.set_voice(&voice.name)?;
        Ok((voice, model))
    }
}

pub(crate) enum Model {
    Phonon(InstalledPhonon),
    Kitten(Box<kitten::Kitten>),
    Pocket(Box<pocket::Pocket>),
}

impl Model {
    fn load(engine: Engine, paths: &VoicePaths) -> Result<Self> {
        let runtime = paths.runtime.as_deref().filter(|path| Path::is_file(path));
        Ok(match engine {
            Engine::Phonon => {
                let phonon = InstalledPhonon::load(&paths.phonon)?;
                ensure!(
                    phonon.sample_rate() == VOICE_RATE,
                    "Phonon must produce 24 kHz audio."
                );
                Self::Phonon(phonon)
            }
            Engine::Kitten => Self::Kitten(Box::new(kitten::Kitten::load(&paths.kitten, runtime)?)),
            Engine::Pocket => Self::Pocket(Box::new(pocket::Pocket::load(&paths.pocket, runtime)?)),
        })
    }

    fn set_voice(&mut self, name: &str) -> Result<()> {
        match self {
            Self::Phonon(model) => model.set_voice(name),
            Self::Kitten(model) => model.set_voice(name),
            Self::Pocket(model) => model.set_voice(name),
        }
    }

    fn speak(&mut self, text: &str, mut push: impl FnMut(&[f32]) -> bool) -> Result<()> {
        match self {
            Self::Phonon(model) => model.speak(text, push),
            Self::Kitten(model) => model.speak(text, |pcm| push(&pcm)),
            Self::Pocket(model) => model.speak(text, |pcm| push(&pcm)),
        }
    }
}

/// The state machine's PageEnds and FollowsWhatYouHear use the output device's source-sample clock (Player.tla).
pub(crate) struct Playback {
    pub gate: Gate,
    pub audio: Session,
    pub voice: Mutex<String>,
    timeline: Mutex<VecDeque<TimedChunk>>,
}

struct TimedChunk {
    block: u32,
    chunk: Chunk,
    start: u64,
    words: Vec<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Heard {
    pub block: u32,
    pub sentence: SourceSpan,
    pub word: Option<SourceSpan>,
}

const LOOKAHEAD: u64 = 5 * VOICE_RATE as u64;
const BUFFER_POLL: Duration = Duration::from_millis(10);

impl Playback {
    pub fn new(rate: f32, voice: String) -> Result<Self> {
        let gate = Gate::default();
        let audio = Session::start(gate.clone(), rate)?;
        Ok(Self {
            gate,
            audio,
            voice: Mutex::new(voice),
            timeline: Mutex::default(),
        })
    }

    pub fn heard(&self) -> Option<Heard> {
        let sample = u64::try_from(self.audio.position()).ok()?;
        heard_at(&mut self.timeline.lock().unwrap(), sample)
    }

    pub fn speak(
        &self,
        model: &Mutex<Box<Model>>,
        page: &Arc<Page>,
        first: u32,
        reading: bool,
        mut measure: impl FnMut(&str, usize, usize),
    ) -> Result<()> {
        let mut model = model.lock().unwrap();
        let mut conditioned = String::new();
        for (i, block) in page.blocks.iter().enumerate().skip(first as usize) {
            if self.gate.stopped() {
                return Ok(());
            }
            for chunk in prepare(block, UrlStyle::Domain) {
                while !self.gate.stopped() && self.audio.queued()? > LOOKAHEAD {
                    thread::sleep(BUFFER_POLL);
                }
                if self.gate.stopped() {
                    return Ok(());
                }
                let chosen = self.voice.lock().unwrap().clone();
                if conditioned != chosen {
                    model.set_voice(&chosen)?;
                    conditioned = chosen;
                }
                let mut samples = Vec::new();
                let mut start = None;
                let mut output = Ok(());
                let result = model.speak(&chunk.text, |pcm| {
                    if pcm.is_empty() {
                        return !self.gate.stopped();
                    }
                    if self.gate.stopped() {
                        return false;
                    }
                    match self.audio.enqueue(pcm.iter().copied()) {
                        Ok(at) => {
                            if reading {
                                start.get_or_insert_with(|| {
                                    self.timeline.lock().unwrap().push_back(TimedChunk {
                                        block: i as u32,
                                        start: at,
                                        chunk: chunk.clone(),
                                        words: Vec::new(),
                                    });
                                    at
                                });
                                samples.extend_from_slice(pcm);
                            }
                            true
                        }
                        Err(error) => {
                            output = Err(error);
                            false
                        }
                    }
                });
                if self.gate.stopped() {
                    return Ok(());
                }
                output?;
                result?;
                if let Some(start) = start {
                    let starts = word_starts(&chunk.text, &samples, f64::from(VOICE_RATE));
                    if starts.len() == chunk.words.len() {
                        let mut timeline = self.timeline.lock().unwrap();
                        if let Some(last) = timeline.back_mut() {
                            last.words = starts
                                .into_iter()
                                .map(|s| start + (s * f64::from(VOICE_RATE)) as u64)
                                .collect();
                        }
                    }
                    measure(
                        &conditioned,
                        chunk.text.split_whitespace().count(),
                        samples.len(),
                    );
                }
            }
        }
        self.audio.seal();
        while !self.gate.stopped() && !self.audio.drained()? {
            thread::sleep(BUFFER_POLL);
        }
        Ok(())
    }
}

fn heard_at(timeline: &mut VecDeque<TimedChunk>, sample: u64) -> Option<Heard> {
    let ended = timeline
        .partition_point(|entry| entry.start <= sample)
        .checked_sub(1)?;
    timeline.drain(..ended);
    let entry = &timeline[0];
    let word = entry
        .words
        .partition_point(|&start| start <= sample)
        .checked_sub(1)
        .map(|i| entry.chunk.words[i]);
    Some(Heard {
        block: entry.block,
        sentence: entry.chunk.source,
        word,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_chunks_and_words_on_the_source_sample_clock() {
        let chunks = prepare("One two three. Four five six.", UrlStyle::Domain);
        let samples: Vec<f32> = (0..43_200)
            .map(|i| {
                let seconds = f64::from(i) / f64::from(VOICE_RATE);
                let active = [0.2, 0.7, 1.2]
                    .iter()
                    .any(|&start| (start..start + 0.35).contains(&seconds));
                if active {
                    (std::f64::consts::TAU * 220.0 * seconds).sin() as f32 * 0.5
                } else {
                    0.0
                }
            })
            .collect();
        let starts = word_starts(&chunks[0].text, &samples, f64::from(VOICE_RATE));
        let mut timeline = VecDeque::from([
            TimedChunk {
                block: 0,
                chunk: chunks[0].clone(),
                start: 1000,
                words: starts
                    .into_iter()
                    .map(|s| 1000 + (s * f64::from(VOICE_RATE)) as u64)
                    .collect(),
            },
            TimedChunk {
                block: 1,
                chunk: chunks[1].clone(),
                start: 44_200,
                words: vec![],
            },
        ]);

        assert_eq!(heard_at(&mut timeline, 999), None);
        assert_eq!(heard_at(&mut timeline, 1000).unwrap().word, None);
        for (i, at) in [8200, 20_200, 32_200].into_iter().enumerate() {
            let heard = heard_at(&mut timeline, at).unwrap();
            assert_eq!(heard.block, 0);
            assert_eq!(heard.word, Some(chunks[0].words[i]));
        }
        assert_eq!(
            heard_at(&mut timeline, 44_200),
            Some(Heard {
                block: 1,
                sentence: chunks[1].source,
                word: None,
            })
        );
        assert_eq!(timeline.len(), 1);
    }
}
