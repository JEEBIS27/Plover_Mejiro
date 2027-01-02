//! Project a grammatical rewrite onto a host's editable lexical segments.
//! All offsets here are UTF-8 byte offsets relative to the replacement text.
use super::{
    Connection, Head, Pending, Replacement,
    ime::{AdjectiveEnding, Analysis, VerbInfo},
};
use crate::lexical::Paradigm;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rewrite {
    Inflect {
        form: u8,
    },
    ReplaceEnding {
        stem_bytes: usize,
    },
    Connect {
        connection: Connection,
        split: usize,
    },
    Particle,
}

/// Ranges for independent conversion and for stroke-wise deletion can differ.
/// In 続けて/いる the entire expression belongs to the first lexical verb.
#[derive(Clone, Copy, Debug)]
pub struct Projection {
    pub verb: Option<VerbInfo>,
    pub stroke_split: usize,
    pub lexical_split: Option<usize>,
    /// Start and end of the convertible stem in お…になる.
    pub honorific_stem: Option<(usize, usize)>,
}

impl Pending {
    /// Discard preceding immutable material once the host has positioned its
    /// cursor. This also makes partial commitment of a compound safe.
    pub fn active(mut self) -> Self {
        if self.active_start != 0 {
            self.text = super::word(&[&self.text()[self.active_start..]])
                .expect("a suffix fits in the original word buffer");
            self.active_start = 0;
        }
        self
    }

    pub fn holds_commit(&self) -> bool {
        !matches!(self.head, Head::PhoneticVerb(_))
    }
}

impl Replacement {
    pub fn text(&self) -> &str {
        self.text.as_str()
    }

    /// Compute the new lexical constraint, including a changed conjugation
    /// class for stem reuse (話す → 放つ). Recheck the actual emitted base:
    /// 読んだ + ます retains んだ even though ます selects a continuative.
    pub fn project(&self, previous: Option<VerbInfo>, incoming: Option<VerbInfo>) -> Projection {
        let mut p = Projection {
            verb: previous,
            stroke_split: self.common_bytes,
            lexical_split: None,
            honorific_stem: None,
        };
        let mut reading = self.text();
        let preferred = match self.rewrite {
            Rewrite::Inflect { form } => form,
            Rewrite::ReplaceEnding { stem_bytes } => {
                p.verb = incoming.map(|v| VerbInfo {
                    stem_bytes: Some(stem_bytes),
                    ..v
                });
                p.stroke_split = stem_bytes;
                return p;
            }
            Rewrite::Particle => return p,
            Rewrite::Connect { connection, split } => {
                p.stroke_split = split;
                if connection != Connection::TeAuxiliary {
                    p.lexical_split = Some(split);
                }
                reading = &reading[..split];
                if connection == Connection::Honorific {
                    let start = "お".len();
                    let end = split - "に".len();
                    p.honorific_stem = Some((start, end));
                    reading = &reading[start..end];
                }
                if matches!(connection, Connection::Renyou | Connection::Honorific) {
                    4
                } else {
                    6
                }
            }
        };
        if let Some(info) = previous {
            p.verb = [preferred, info.form]
                .into_iter()
                .chain(0..=10)
                .map(|form| VerbInfo { form, ..info })
                .find(|&v| Paradigm::from_emitted(v, reading).is_some())
                .or(previous);
        }
        p
    }
}

/// The exceptional stem of いい changes only for an isolated い before
/// an explicit adjective ending, never the last sound of かわいい.
pub fn adjective_stem(
    isolated_sound: &str,
    raw: &str,
    analysis: &Analysis,
    previous: Option<&Pending>,
    rewrite: Option<&Replacement>,
) -> Option<&'static str> {
    if isolated_sound != "い" {
        return None;
    }
    let direct = raw.starts_with("-SKIU")
        && analysis
            .adjective_ending(0)
            .is_some_and(|a| a != AdjectiveEnding::Plain);
    let inflected = previous
        .is_some_and(|p| p.text() == "い" && matches!(p.head, Head::Adjective(_)))
        && rewrite.is_some_and(|r| {
            matches!(r.rewrite, Rewrite::Inflect { .. }) && !r.text().starts_with('い')
        });
    (direct || inflected).then_some("よ")
}

#[cfg(test)]
mod tests {
    use crate::{RuleStore, State, ime, postfix};

    #[test]
    fn lexical_boundaries_are_independent_of_the_erase_delta() {
        let state = State::default();
        let rules = RuleStore::new();
        for (first, second, text, left, split, active) in [
            (
                "TU-TNU*",
                "-I*",
                "つづけている",
                "つづけて",
                None,
                "つづけている",
            ),
            (
                "TKA-NA*",
                "TU-TNU*",
                "はなしつづける",
                "はなし",
                Some(9),
                "つづける",
            ),
            (
                "TKIntk-KNU*",
                "TNIA-*",
                "ひきつぎできる",
                "ひきつぎ",
                Some("ひきつぎ".len()),
                "できる",
            ),
            (
                "NIAntk-*",
                "-k*",
                "ねがいします",
                "ねがい",
                Some("ねがい".len()),
                "します",
            ),
            (
                "-SI",
                "-k*",
                "しくします",
                "しく",
                Some("しく".len()),
                "します",
            ),
            ("TKA-NA*", "-T", "はなつ", "はな", None, "はなつ"),
            (
                "TKA-NA*",
                "NA-ST",
                "おはなしになる",
                "おはなしに",
                Some(15),
                "なる",
            ),
        ] {
            let a = ime::analyze(first, state, true, &rules).unwrap();
            let prior = postfix::advance_analyzed(first, state, &a, None)
                .unwrap()
                .pending
                .unwrap();
            let next = a.translation.next;
            let b = ime::analyze(second, next, prior.uses_commands(second), &rules).unwrap();
            let update = postfix::advance_analyzed(second, next, &b, Some(&prior)).unwrap();
            let edit = update.replacement.unwrap();
            let plan = edit.project(a.segments()[0].verb, b.segments()[0].verb);
            assert_eq!(edit.text(), text);
            assert_eq!(&text[..plan.stroke_split], left);
            assert_eq!(plan.lexical_split, split);
            assert_eq!(update.pending.unwrap().active().text(), active);
        }
    }
}
