use std::collections::BTreeMap;

const TIPS: &[(&str, &str)] = &[
    ("type", "Type or paste text, then choose Read Aloud."),
    ("file", "Drop a file in Berang to open it."),
    ("voice", "Press Play in Voices to hear a preview."),
    ("keep", "Keep a voice ready longer in Settings."),
];

pub fn next(shown: &mut BTreeMap<String, u8>) -> Option<&'static str> {
    let (id, tip) = TIPS
        .iter()
        .find(|(id, _)| shown.get(*id).copied().unwrap_or_default() < 3)?;
    *shown.entry((*id).into()).or_default() += 1;
    Some(tip)
}
