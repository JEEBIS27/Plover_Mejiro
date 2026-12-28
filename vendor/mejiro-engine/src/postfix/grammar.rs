//! A stroke can select both a derivation and an ending. Decode that one
//! stroke here. Composition works on these parts, never on stroke numbers.
use super::{Head, Layer, Progression, Verb, Word, word};
use crate::{conjugation::Features, ime::VerbClass};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Ending {
    Finite(Features),
    Te,
}

impl Ending {
    fn parse(s: &str) -> Option<Self> {
        if s == "て" {
            return Some(Self::Te);
        }
        Features::parse(s).map(Self::Finite)
    }

    pub fn parts(self) -> (usize, &'static str) {
        match self {
            Self::Te => (6, "て"),
            Self::Finite(f) => f.parts(),
        }
    }

    pub fn head(self, verb: Option<Verb>, original: Option<Verb>) -> Option<Head> {
        let aspect = verb.and_then(Verb::progression);
        Some(match self {
            Self::Te => match (aspect, verb) {
                (Some(kind), _) => Head::ProgressiveTe(kind),
                (_, Some(v)) => Head::VerbTe(v),
                _ => Head::Te,
            },
            Self::Finite(f) if f.polite => Head::Polite(f.polite_form(), verb),
            Self::Finite(f) if f.past => Head::Past(if f.negative { None } else { verb }, aspect),
            Self::Finite(f) if f.negative => verb.map_or(Head::Adjective(None), Head::Negative),
            Self::Finite(_) => match (original, verb?) {
                (Some(original), derived) if matches!(derived.layer, Layer::Passive(_)) => {
                    Head::Passive { original, derived }
                }
                (_, v) => Head::Verb(v),
            },
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Style {
    Full,
    Short,
}

impl Style {
    pub fn opposite(self) -> Self {
        match self {
            Self::Short => Self::Full,
            Self::Full => Self::Short,
        }
    }
    pub fn allowed(self, kind: Progression) -> Self {
        if kind == Progression::Full {
            Self::Full
        } else {
            self
        }
    }
    pub fn progressive(self, te: &str, kind: Progression) -> Option<Verb> {
        let (tail, class) = match self.allowed(kind) {
            Self::Full => ("いる", VerbClass::IchidanUpper),
            Self::Short => ("る", VerbClass::IchidanLower),
        };
        Some(Verb {
            lemma: word(&[te, tail])?,
            layer: Layer::Progressive(kind),
            class,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Auxiliary {
    Base,
    Causative,
    Passive,
    Potential,
    Progressive(Style),
    Completion(Style),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Predicate {
    pub aux: Auxiliary,
    pub ending: Ending,
}

impl Predicate {
    pub fn parse(form: usize, suffix: &str) -> Option<Self> {
        use Auxiliary::*;
        use Style::*;
        // Strip the inflecting auxiliary's stem. A shared ending works
        // for all five derived verbs, including the two spellings of いる.
        let (aux, raw) = match (form, suffix) {
            (2, s) => (Causative, s.strip_prefix('せ')?),
            (3, s) => (Passive, s.strip_prefix('れ')?),
            (9, s) => (Potential, s),
            (6, s) if s.starts_with("てしま") || s.starts_with("ちゃ") => {
                let (style, tail) = if let Some(tail) = s.strip_prefix("ちゃ") {
                    (Short, tail)
                } else {
                    (Full, s.strip_prefix("てしま")?)
                };
                (
                    Completion(style),
                    match tail {
                        "う" => "る",
                        _ => tail.strip_prefix(['っ', 'い'])?,
                    },
                )
            }
            (6, s) if s != "て" && s.starts_with('て') => {
                let tail = s.strip_prefix('て')?;
                if let Some(rest) = tail.strip_prefix('い') {
                    (Progressive(Full), rest)
                } else {
                    (Progressive(Short), tail)
                }
            }
            _ => (Base, suffix),
        };
        let ending = Ending::parse(raw)?;
        if aux == Base && ending.parts() != (form, suffix) {
            return None;
        }
        Some(Self { aux, ending })
    }

    pub fn progressive(self) -> Option<(Style, Ending)> {
        match self.aux {
            Auxiliary::Progressive(style) => Some((style, self.ending)),
            _ => None,
        }
    }

    // Direct strokes already include the sound changes. Restore only the
    // auxiliary that supplied the terminal, not a guessed lexical stem.
    pub fn emitted_head(self, source: Option<Verb>, text: &str) -> Option<Head> {
        use Auxiliary::*;
        let aux = self.aux;
        if aux == Base {
            return self.ending.head(source, None);
        }
        let verb = if self.ending == Ending::Finite(Features::default()) {
            aux.verb(word(&[text])?, source)?
        } else {
            let (_, tail) = self.ending.parts();
            let stem = text.strip_suffix(tail)?;
            let lemma = if matches!(aux, Completion(_)) {
                word(&[stem.strip_suffix(['い', 'っ'])?, "う"])?
            } else {
                word(&[stem, "る"])?
            };
            aux.verb(lemma, source)?
        };
        self.ending.head(Some(verb), source)
    }
}

impl Auxiliary {
    // The stem is selected once using the lexical conjugation class. All
    // subsequent tense, polarity and register changes apply to this verb.
    pub fn derive(self, base: Verb) -> Option<Verb> {
        use Auxiliary::*;
        let (form, suffix) = match self {
            Base => return Some(base),
            Causative => (2, "せる"),
            Passive => (3, "れる"),
            Potential => (9, "る"),
            Progressive(Style::Full) => (6, "ている"),
            Progressive(Style::Short) => (6, "てる"),
            Completion(Style::Full) => (6, "てしまう"),
            Completion(Style::Short) => (6, "ちゃう"),
        };
        self.verb(base.inflect(form, suffix)?, Some(base))
    }

    fn verb(self, lemma: Word, base: Option<Verb>) -> Option<Verb> {
        use Auxiliary::*;
        use VerbClass::*;
        let (layer, class) = match self {
            Base => return base,
            Causative => (Layer::Causative, IchidanLower),
            Passive => (Layer::Passive(base?.class), IchidanLower),
            Potential => (
                Layer::Potential,
                if crate::conjugation::Conjugation::for_lemma(IchidanUpper, lemma.as_str())
                    .is_some()
                {
                    IchidanUpper
                } else {
                    IchidanLower
                },
            ),
            Progressive(style) => {
                let kind = base.map_or(Progression::Full, |v| {
                    v.progression().unwrap_or(Progression::Contractible)
                });
                (
                    Layer::Progressive(kind),
                    if style == Style::Full {
                        IchidanUpper
                    } else {
                        IchidanLower
                    },
                )
            }
            Completion(_) => (Layer::Completion, GodanW),
        };
        Some(Verb {
            lemma,
            class,
            layer,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tables::{AUXILIARIES, HASH_AUXILIARIES};

    #[test]
    fn both_layouts_decode_to_the_same_terminals_for_every_regular_row() {
        use Auxiliary::*;
        assert_eq!(AUXILIARIES, HASH_AUXILIARIES);
        for (aux, row) in [
            (Base, 0),
            (Progressive(Style::Full), 1),
            (Passive, 3),
            (Potential, 4),
        ] {
            let layout = AUXILIARIES;
            for (column, &(form, suffix)) in layout[row * 8..row * 8 + 8].iter().enumerate() {
                let (f, s) = AUXILIARIES[column];
                let expected = Predicate::parse(f, s).unwrap().ending;
                assert_eq!(
                    Predicate::parse(form, suffix),
                    Some(Predicate {
                        aux,
                        ending: expected
                    })
                );
            }
        }
    }
}
