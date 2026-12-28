//! Sentence-final meanings have a scope of their own. Change the predicate
//! inside the sentence or combine compatible meanings, then close it again.
use super::super::{Copula, Pending, copula};
use super::{Edit, Head, Verb, VerbClass, adjective_tail, as_verb, conjugate, result, word};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::postfix) enum Directive {
    Command,
    Please,
    Familiar,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::postfix) enum Inner {
    Copula,
    Verb(Verb),
    Adjective,
    Past,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::postfix) enum Frame {
    Guess,
    PoliteGuess,
    Question,
    Agreement,
    Recall,
    Casual,
}

impl Frame {
    pub(in crate::postfix) fn parse(s: &str) -> Option<Self> {
        use Frame::*;
        Some(match s {
            "だろう" => Guess,
            "でしょう" => PoliteGuess,
            "ですか?" => Question,
            "ですね" => Agreement,
            "だっけ？" => Recall,
            "じゃね？" => Casual,
            _ => return None,
        })
    }

    pub(in crate::postfix) fn inner(self, pending: &Pending) -> Option<Inner> {
        let prediction = matches!(self, Self::Guess | Self::PoliteGuess);
        match pending.head {
            Head::Verb(v) | Head::Passive { derived: v, .. } if prediction => Some(Inner::Verb(v)),
            Head::Adjective(_)
            | Head::Negative(_)
            | Head::Modal(..)
            | Head::Copula(Copula::Negative)
                if pending.text().ends_with('い')
                    && (prediction || matches!(self, Self::Question | Self::Agreement)) =>
            {
                Some(Inner::Adjective)
            }
            Head::Past(..) if prediction => Some(Inner::Past),
            _ => None,
        }
    }

    pub(super) fn attach(
        self,
        inner: Inner,
        before: &str,
        form: usize,
        suffix: &str,
    ) -> Option<Edit> {
        use Frame::*;
        let unchanged = || Some(result(word(&[before])?, Head::Frame(self, inner)));
        if self == Guess && (form, suffix) == (4, "ます") {
            return Some(result(
                word(&[before.strip_suffix("だろう")?, "でしょう"])?,
                Head::Frame(PoliteGuess, inner),
            ));
        }
        if !matches!((form, suffix), (6, "た") | (0, "ない")) {
            return unchanged();
        }
        let ending = match self {
            Guess => "だろう",
            PoliteGuess => "でしょう",
            _ if matches!(inner, Inner::Copula) => {
                if let Some(text) = copula::confirmation(before, form == 0) {
                    return Some(result(text, Head::Frame(self, inner)));
                }
                return unchanged();
            }
            Question => "ですか?",
            Agreement => "ですね",
            _ => return unchanged(),
        };
        let body = match inner {
            Inner::Copula => word(&[Copula::Plain.inflect(form, suffix)?])?,
            Inner::Verb(v) => v.inflect(form, suffix)?,
            Inner::Adjective => adjective_tail(before.strip_suffix(ending)?, form, suffix)?,
            Inner::Past => return unchanged(),
        };
        let next = if form == 0 {
            Inner::Adjective
        } else {
            Inner::Past
        };
        Some(result(
            word(&[body.as_str(), ending])?,
            Head::Frame(self, next),
        ))
    }
}

// ませんか contributes a question to a proposal. Its negative spelling
// does not negate the intended action. A request with くれる is distinct.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::postfix) struct Proposal {
    volition: bool,
    question: bool,
    polite: bool,
}

impl Proposal {
    pub(in crate::postfix) fn parse(form: usize, suffix: &str) -> Option<Self> {
        match (form, suffix) {
            (7, "") | (4, "ましょう" | "ませんか?") => Some(Self {
                volition: suffix != "ませんか?",
                question: suffix == "ませんか?",
                polite: form == 4,
            }),
            _ => None,
        }
    }

    pub(super) fn attach(self, v: Verb, before: &str, form: usize, suffix: &str) -> Option<Edit> {
        let other = Self::parse(form, suffix);
        let next = Self {
            volition: self.volition || other.is_some_and(|p| p.volition),
            question: self.question || other.is_some_and(|p| p.question),
            polite: self.polite || other.is_some_and(|p| p.polite) || (form, suffix) == (4, "ます"),
        };
        if self == next {
            return Some(result(word(&[before])?, Head::Proposal(v, self)));
        }
        let mut text = v.inflect(4, "ましょう")?;
        if next.question {
            text.push("か?").ok()?;
        }
        Some(result(text, Head::Proposal(v, next)))
    }
}

impl Directive {
    pub(in crate::postfix) fn request(verb: Option<Verb>, tail: &str) -> Head {
        let kind = if tail.ends_with("くれ") {
            Self::Familiar
        } else {
            Self::Please
        };
        Head::Directive(verb, kind)
    }

    pub(super) fn attach(
        self,
        action: Option<Verb>,
        before: &str,
        form: usize,
        suffix: &str,
    ) -> Option<Edit> {
        use Directive::*;
        let unchanged = || Some(result(word(&[before])?, Head::Directive(action, self)));
        if self == Familiar {
            // くれ can itself be the continuative of くれる.
            return match (form, suffix) {
                (6, "てください") => Some(result(
                    word(&[before.strip_suffix("くれ")?, "ください"])?,
                    Head::Directive(action, Please),
                )),
                (2 | 3 | 7 | 9, _)
                | (4, "" | "なさい" | "やすい" | "にくい" | "たい" | "ましょう" | "ながら")
                | (6, "てくれ")
                | (0, "ないでください") => unchanged(),
                _ => conjugate(
                    as_verb(word(&[before, "る"])?.as_str(), VerbClass::Kureru)?,
                    form,
                    suffix,
                ),
            };
        }
        if self == Please && (form, suffix) == (4, "ませんか?") {
            return Some(result(word(&[before, suffix])?, Head::Closed));
        }
        let Some(v) = action else {
            return unchanged();
        };
        if (form, suffix) == (0, "ない") {
            return if self == Command {
                Some(result(word(&[v.lemma.as_str(), "な"])?, Head::Closed))
            } else {
                Some(result(
                    v.inflect(0, "ないでください")?,
                    Head::Directive(None, Please),
                ))
            };
        }
        if self == Command && (form, suffix) == (6, "てください") {
            return conjugate(v, form, suffix);
        }
        unchanged()
    }
}
