//! Berang's text rules, shared by every app: what a voice should say for a page of text.

pub mod epub;
pub mod files;
pub mod heteronyms;
pub mod keys;
pub mod page;
pub mod pdf;
pub mod positions;
pub mod speakable;

/// What a voice says when chosen, and in its preview clip.
pub const VOICE_SAMPLE_TEXT: &str = "Here is how I sound, reading the page in front of you.";
