use std::ops::Range;

use fancy_regex::Captures;

use super::UrlStyle;
use super::rules::{Match, Rule, rules};

/// A span of source text and what to say for it. Plain text (`verbatim`) is said as written.
pub struct Segment {
    pub source: Range<usize>,
    pub verbatim: bool,
    pub spoken: String,
}

fn first<'t>(rule: &Rule, src: &'t str, from: usize) -> Option<Captures<'t>> {
    rule.regex.captures_from_pos(src, from).ok().flatten()
}

fn start(caps: &Option<Captures>, default: usize) -> usize {
    caps.as_ref()
        .and_then(|c| c.get(0))
        .map_or(default, |m| m.start())
}

/// Splits the source at rule matches, scanning left to right. At each point the earliest match of any rule
/// wins, and a tie goes to the earlier rule. Each rule searches on its own, so the regex engine can skip
/// ahead to where it could match, and a rule searches again only once the text passes its last match.
pub fn segments(src: &str, urls: UrlStyle) -> Vec<Segment> {
    let rules = rules();
    let len = src.len();
    let mut next: Vec<Option<Captures>> = rules.iter().map(|r| first(r, src, 0)).collect();
    let mut out = Vec::new();
    let mut pos = 0;
    loop {
        for (i, rule) in rules.iter().enumerate() {
            if start(&next[i], len) < pos {
                next[i] = first(rule, src, pos);
            }
        }
        let Some(i) = (0..rules.len())
            .filter(|&i| next[i].is_some())
            .min_by_key(|&i| start(&next[i], len))
        else {
            break;
        };
        let Some(caps) = next[i].take() else { break };
        let Some(whole) = caps.get(0) else { break };
        let (from, to) = (whole.start(), whole.end());
        if from > pos {
            out.push(Segment {
                source: pos..from,
                verbatim: true,
                spoken: src[pos..from].to_string(),
            });
        }
        let spoken = (rules[i].say)(&Match::new(src, caps, urls));
        out.push(Segment {
            source: from..to,
            verbatim: false,
            spoken,
        });
        pos = to.max(from + 1);
        next[i] = first(&rules[i], src, pos);
    }
    if pos < len {
        out.push(Segment {
            source: pos..len,
            verbatim: true,
            spoken: src[pos..].to_string(),
        });
    }
    out
}
