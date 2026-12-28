//! The register, polarity and tense of だ / です belong to the predicate.
//! A following ね or か stays outside that predicate during inflection.
use super::{Word, word};
use crate::conjugation::Features;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Copula {
    Plain,
    PlainPast,
    Negative,
    NegativePast,
    NegativeContinuative,
    Polite,
    PolitePast,
    PoliteNegative,
    PoliteNegativePast,
}

impl Copula {
    pub(super) fn from_ending(ending: &str) -> Option<Self> {
        use Copula::*;
        Some(match ending {
            "だ" => Plain,
            "だった" => PlainPast,
            "じゃない" => Negative,
            "じゃなかった" => NegativePast,
            "じゃなく" => NegativeContinuative,
            "です" => Polite,
            "でした" => PolitePast,
            "ではありません" => PoliteNegative,
            "ではありませんでした" => PoliteNegativePast,
            _ => return None,
        })
    }

    fn features(self) -> Features {
        use Copula::*;
        Features {
            polite: matches!(
                self,
                Polite | PolitePast | PoliteNegative | PoliteNegativePast
            ),
            negative: matches!(
                self,
                Negative
                    | NegativePast
                    | NegativeContinuative
                    | PoliteNegative
                    | PoliteNegativePast
            ),
            past: matches!(
                self,
                PlainPast | NegativePast | PolitePast | PoliteNegativePast
            ),
        }
    }

    pub(super) fn inflect(self, form: usize, suffix: &str) -> Option<&'static str> {
        let current = self.features();
        let Some(add) = Features::from_parts(form, suffix) else {
            return connective(current, form, suffix);
        };
        if add.polite {
            if self == Self::NegativeContinuative
                || (add.negative && self != Self::Polite)
                || (add.past && !add.negative)
            {
                return None;
            }
        } else if current.polite && current.past && add.negative && add.past {
            return None;
        }
        let next = current.merge(add);
        // Repeated negation is handled by the adjective grammar. An unchanged
        // finite form likewise leaves the caller free to apply an outer rule.
        (next != current && !(current.negative && add.negative)).then(|| finite(next))
    }
}

fn finite(f: Features) -> &'static str {
    match (f.polite, f.negative, f.past) {
        (false, false, false) => "だ",
        (false, false, true) => "だった",
        (false, true, false) => "じゃない",
        (false, true, true) => "じゃなかった",
        (true, false, false) => "です",
        (true, false, true) => "でした",
        (true, true, false) => "ではありません",
        (true, true, true) => "ではありませんでした",
    }
}

// copula_tail returns a borrowed static ending. Spell the lexical paradigms
// here so that callers do not need an allocation or a temporary buffer.
fn connective(f: Features, form: usize, suffix: &str) -> Option<&'static str> {
    let (te, tara, tari) = match (f.polite, f.negative) {
        (false, false) => ("で", "だったら", Some("だったり")),
        (false, true) => ("じゃなくて", "じゃなかったら", Some("じゃなかったり")),
        (true, false) => ("でして", "でしたら", Some("でしたり")),
        (true, true) => ("ではありませんで", "ではありませんでしたら", None),
    };
    match (form, suffix) {
        (6, "たら") => Some(tara),
        (6, "たり") => tari,
        _ if f.past => None,
        (6, "て") => Some(te),
        (7, "") if !f.negative => Some(if f.polite {
            "でしょう"
        } else {
            "だろう"
        }),
        _ if f.polite => None,
        (4, "") => Some(if f.negative { "じゃなく" } else { "で" }),
        (8, "ば") => Some(if f.negative {
            "じゃなければ"
        } else {
            "なら"
        }),
        _ if f.negative => None,
        (0, "なくて") => Some("じゃなくて"),
        (0, "ないで") => Some("じゃないで"),
        (0, "なく") => Some("じゃなく"),
        (0, "なければ") => Some("じゃなければ"),
        (0, "なきゃ") => Some("じゃなきゃ"),
        _ => None,
    }
}

pub(super) fn confirmation(before: &str, negative: bool) -> Option<Word> {
    if before == "だっけ？" {
        // Recollection requires the past stem even for the negative.
        let past = finite(Features {
            negative,
            past: true,
            polite: false,
        });
        return word(&[past, "っけ？"]);
    }
    let particle = if before.ends_with('ね') {
        "ね"
    } else {
        "か?"
    };
    let copula = Copula::from_ending(before.strip_suffix(particle)?)?;
    if !copula.features().polite {
        return None;
    }
    let (form, suffix) = if negative { (0, "ない") } else { (6, "た") };
    word(&[copula.inflect(form, suffix)?, particle])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn polarity_tense_and_register_commute() {
        for order in [
            [0, 1, 2],
            [0, 2, 1],
            [1, 0, 2],
            [1, 2, 0],
            [2, 0, 1],
            [2, 1, 0],
        ] {
            let mut ending = "だ";
            for i in order {
                let (form, suffix) = [(0, "ない"), (6, "た"), (4, "ます")][i];
                ending = Copula::from_ending(ending)
                    .unwrap()
                    .inflect(form, suffix)
                    .unwrap();
            }
            assert_eq!(ending, "ではありませんでした");
        }
    }

    #[test]
    fn confirmation_only_changes_its_copula() {
        for (start, expected) in [
            ("ですね", "ではありませんでしたね"),
            ("ですか?", "ではありませんでしたか?"),
        ] {
            for negative in [true, false] {
                let first = confirmation(start, negative).unwrap();
                let second = confirmation(first.as_str(), !negative).unwrap();
                assert_eq!(second.as_str(), expected);
            }
        }
        assert_eq!(
            confirmation("だっけ？", true).unwrap().as_str(),
            "じゃなかったっけ？"
        );
        assert!(confirmation("じゃね？", false).is_none());
        assert!(confirmation("しませんか?", true).is_none());
    }
}
