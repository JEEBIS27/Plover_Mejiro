//! Re-inflect the last grammatical unit. Only an explicitly recognized
//! modifier reaches this module. A new lexical verb uses Connection instead.
pub(super) mod sentence;
use super::grammar::{Auxiliary, Ending, Predicate, Style};
use super::{
    Copula, Directive, Frame, Head, Inner, Layer, Modal, Pending, Progression, Verb, Word,
    adjective_tail, head, negative_condition, past_inside_condition, voiced_suffix, word,
};
use crate::{
    conjugation::{Features, PoliteForm},
    ime::VerbClass,
};

pub(super) type Edit = (Word, Option<Head>, usize, bool);

fn result(text: Word, next: Head) -> Edit {
    (text, Some(next), 0, false)
}

fn as_verb(lemma: &str, class: VerbClass) -> Option<Verb> {
    Some(Verb {
        layer: Layer::Lexical,
        class,
        lemma: word(&[lemma])?,
    })
}

fn progressive(suffix: &str) -> Option<(Style, Ending)> {
    Predicate::parse(6, suffix)?.progressive()
}

// A derived verb is a verb again. The same terminal applies to a dictionary
// entry, a causative, a potential and an auxiliary such as いる or しまう.
fn finish(verb: Verb, ending: Ending, original: Option<Verb>) -> Option<Edit> {
    let (form, suffix) = ending.parts();
    let text = verb.inflect(form, suffix)?;
    Some(result(text, ending.head(Some(verb), original)?))
}

fn progress(te: &str, kind: Progression, style: Style, ending: Ending) -> Option<Edit> {
    finish(style.progressive(te, kind)?, ending, None)
}

// Switch only a grammatical completion, never a lexical しまう.
fn completion(mut v: Verb, style: Style) -> Option<Verb> {
    let lemma = v.lemma.as_str();
    for (full, contracted) in [("てしまう", "ちゃう"), ("でしまう", "じゃう")] {
        let (from, to) = if style == Style::Short {
            (full, contracted)
        } else {
            (contracted, full)
        };
        if let Some(stem) = lemma.strip_suffix(from) {
            v.lemma = word(&[stem, to])?;
            break;
        }
    }
    Some(v)
}

fn conjugate(verb: Verb, form: usize, suffix: &str) -> Option<Edit> {
    if let Some(predicate) = Predicate::parse(form, suffix) {
        return compose(verb, predicate);
    }
    let text = verb.inflect(form, suffix)?;
    Some((text, head(Some(verb), form, suffix, text), 0, false))
}

fn compose(verb: Verb, predicate: Predicate) -> Option<Edit> {
    use Auxiliary::*;
    let Predicate { aux, ending } = predicate;
    match (verb.layer, aux) {
        (Layer::Progressive(kind), Progressive(style)) => {
            let te = verb
                .lemma
                .as_str()
                .strip_suffix("いる")
                .or_else(|| verb.lemma.as_str().strip_suffix('る'))?;
            progress(te, kind, style, ending)
        }
        (Layer::Progressive(kind), Causative) if verb.class == VerbClass::IchidanLower => {
            let te = verb.lemma.as_str().strip_suffix('る')?;
            compose(Style::Full.progressive(te, kind)?, predicate)
        }
        (Layer::Passive(source), Causative) => {
            let (passive, causative) = match source {
                VerbClass::IchidanLower
                | VerbClass::IchidanUpper
                | VerbClass::Kuru
                | VerbClass::Kureru => ("られる", "させられる"),
                _ => ("れる", "せられる"),
            };
            let stem = verb.lemma.as_str().strip_suffix(passive)?;
            let v = Verb {
                lemma: word(&[stem, causative])?,
                class: VerbClass::IchidanLower,
                layer: Layer::Passive(VerbClass::IchidanLower),
            };
            finish(v, ending, None)
        }
        (Layer::Passive(_), Potential) | (Layer::Potential, Causative | Passive) => {
            let prefix = word(&[verb.lemma.as_str(), "ように"])?;
            let (text, next, offset, _) = compose(as_verb("する", VerbClass::Suru)?, predicate)?;
            Some((
                word(&[prefix.as_str(), text.as_str()])?,
                next,
                prefix.as_str().len() + offset,
                false,
            ))
        }
        (Layer::Causative, Causative)
        | (Layer::Passive(_), Passive)
        | (Layer::Potential, Potential)
        | (_, Base) => finish(verb, ending, None),
        (Layer::Causative | Layer::Progressive(_), Potential) => {
            finish(Passive.derive(verb)?, ending, Some(verb))
        }
        (Layer::Completion, Completion(style)) => {
            // The dedicated polite and connective strokes do not request
            // a change of register on an existing ちゃう.
            let v = match ending {
                Ending::Finite(f) if !f.polite => completion(verb, style)?,
                _ => verb,
            };
            finish(v, ending, None)
        }
        _ => finish(aux.derive(verb)?, ending, Some(verb)),
    }
}

// Keep the connective outside the inflected verb. This also preserves its
// prefix on the next update (e.g. 読んだり + している + した).
fn linked(prefix: &str, verb: Verb, form: usize, suffix: &str) -> Option<Edit> {
    let (text, next, offset, _) = conjugate(verb, form, suffix)?;
    Some((
        word(&[prefix, text.as_str()])?,
        next,
        prefix.len() + offset,
        false,
    ))
}
fn suru(prefix: &str, form: usize, suffix: &str) -> Option<Edit> {
    linked(prefix, as_verb("する", VerbClass::Suru)?, form, suffix)
}

// These endings attach to the actual past, even when it already carries ます.
fn extends_past(form: usize, suffix: &str) -> bool {
    matches!((form, suffix), (6, "たら" | "たり") | (8, "ば"))
}

pub(super) fn past_or_listing(
    before: &str,
    listing: bool,
    form: usize,
    suffix: &str,
) -> Option<Edit> {
    if !listing {
        match (form, suffix) {
            (6, "た") => return Some(result(word(&[before, "った"])?, Head::Past(None, None))),
            // A text-only caller cannot recover the ます stem from た/だ.
            // The typed predicate handles polite forms before reaching here.
            (4, "ます" | "ました") => return None,
            (6, "たら") => return Some(result(word(&[before, "ら"])?, Head::Tara(None))),
            (8, "ば") => return Some(result(word(&[before, "らば"])?, Head::Conditional(None))),
            (6, "たり") => return Some(result(word(&[before, "り"])?, Head::Listing)),
            _ => {}
        }
    }
    let negative = matches!(
        (form, suffix),
        (0, "ない" | "なかった") | (4, "ません" | "ませんか?")
    );
    let prefix = word(&[
        before,
        if listing {
            ""
        } else if negative {
            "りは"
        } else {
            "り"
        },
    ])?;
    suru(prefix.as_str(), form, suffix)
}

// Reuse the existing て/で. In particular 読んで + てる and 読んでいる
// + てる share the linker. A lexical る verb like 建てる never enters here.
fn from_te(before: &str, form: usize, suffix: &str, kind: Progression) -> Option<Edit> {
    let mut verb = as_verb(word(&[before, "る"])?.as_str(), VerbClass::IchidanLower)?;
    verb.layer = Layer::Progressive(kind);
    if form == 6 {
        if let Some(tail) = suffix.strip_prefix('て').filter(|tail| !tail.is_empty()) {
            let text = word(&[before, tail])?;
            return Some((text, head(Some(verb), form, suffix, text), 0, false));
        }
        if suffix.starts_with("ちゃ") {
            let text = if let Some(stem) = before.strip_suffix('で') {
                let (voiced, rest) = voiced_suffix(suffix)?;
                word(&[stem, voiced, rest])?
            } else {
                word(&[before.strip_suffix('て')?, suffix])?
            };
            return Some((text, head(Some(verb), form, suffix, text), 0, false));
        }
    }
    if (form, suffix) == (5, "") {
        return Some(result(
            verb.lemma,
            Head::Verb(Verb {
                layer: Layer::Progressive(kind),
                ..verb
            }),
        ));
    }
    if matches!(form, 2 | 9) {
        let v = as_verb(word(&[before, "いる"])?.as_str(), VerbClass::IchidanUpper)?;
        return conjugate(
            Verb {
                layer: Layer::Progressive(kind),
                ..v
            },
            form,
            suffix,
        );
    }
    conjugate(verb, form, suffix)
}

fn adjective(
    before: &str,
    polite: bool,
    form: usize,
    suffix: &str,
    aspect: Option<Progression>,
) -> Option<Edit> {
    let predicate = Predicate::parse(form, suffix);
    let progression = predicate.and_then(Predicate::progressive);
    let plain = before
        .strip_suffix("です")
        .or_else(|| before.strip_suffix('て'))
        .unwrap_or(before);
    let dictionary = if let Some(stem) = plain.strip_suffix('く') {
        word(&[stem, "い"])?
    } else {
        word(&[plain])?
    };
    let plain = dictionary.as_str();
    if let Some(Predicate {
        aux: Auxiliary::Base,
        ending: Ending::Finite(features),
    }) = predicate
        && (features.polite || polite)
    {
        let (f, s) = features.plain();
        let stem = if (f, s) == (5, "") {
            dictionary
        } else {
            adjective_tail(plain, f, s)?
        };
        let next = if features.past {
            Head::Past(None, None)
        } else {
            Head::PoliteAdjective(if s.is_empty() { aspect } else { None })
        };
        return Some(result(word(&[stem.as_str(), "です"])?, next));
    }
    if plain.ends_with("ない") && (form, suffix) == (0, "ないで") {
        return Some(result(word(&[plain, "で"])?, Head::Link));
    }
    if let Some(text) = adjective_tail(plain, form, suffix) {
        let next = match (form, suffix) {
            (6, "た") if aspect.is_some() => Head::Past(None, aspect),
            (4, "") => Head::Adjective(aspect),
            (0, "なく") => Head::Adjective(None),
            (6, "て") => Head::AdjectiveTe(aspect),
            (8, "ば") if aspect.is_some() => Head::NegativeIf(aspect?),
            _ => head(None, form, suffix, text)?,
        };
        return Some(result(text, next));
    }
    let ku: Word = adjective_tail(plain, 4, "")?;
    let stem = ku.as_str();
    if plain.ends_with("ない") && progression.is_none() {
        let outer_action = || suru(word(&[plain, "ように"])?.as_str(), form, suffix);
        match (form, suffix) {
            (6, "てください" | "てくれ" | "てほしい" | "ていい") => {
                let tail = suffix.strip_prefix('て')?;
                let text = word(&[plain, "で", tail])?;
                return Some(result(
                    text,
                    if matches!(tail, "ほしい" | "いい") {
                        Head::Adjective(None)
                    } else {
                        Directive::request(None, tail)
                    },
                ));
            }
            (0, "なくていい") => {
                return Some(result(word(&[stem, "ていい"])?, Head::Adjective(None)));
            }
            (1, "ず") => return Some(result(word(&[stem, "て"])?, Head::AdjectiveTe(aspect))),
            (4, "ながら") => return Some(result(word(&[stem, "ても"])?, Head::Link)),
            // Attach a new action outside the negative clause. This covers
            // the whole voice/completion paradigm, regardless of its tense.
            (5, "") | (4, "たい" | "なさい" | "やすい" | "にくい") | (0, "ないでください") =>
            {
                return outer_action();
            }
            _ if predicate.is_some_and(|p| !matches!(p.aux, Auxiliary::Base)) => {
                return outer_action();
            }
            _ => {}
        }
    }
    if (plain.ends_with("たい") || plain.ends_with("ほしい") || plain.ends_with("いい"))
        && !matches!(
            (form, suffix),
            (7, "") | (4, "ましょう" | "ませんか?") | (1, "ず") | (0, "ないで" | "なくていい")
        )
    {
        // Desideratives and permission have no independent verb to
        // inflect. Keep the current adjective and its register available.
        return Some(result(
            word(&[before])?,
            if before.ends_with('て') {
                Head::AdjectiveTe(None)
            } else if polite {
                Head::PoliteAdjective(None)
            } else {
                Head::Adjective(None)
            },
        ));
    }
    match (form, suffix) {
        (6, "ていい" | "てほしい") => {
            Some(result(word(&[stem, suffix])?, Head::Adjective(None)))
        }
        (0, "なくていい") => Some(result(word(&[stem, "なくていい"])?, Head::Adjective(None))),
        (6, "ちゃいけない") => Some(result(
            word(&[stem, "ちゃいけない"])?,
            Head::Adjective(None),
        )),
        (7, "") => Some(result(
            word(&[plain, "だろう"])?,
            Head::Frame(Frame::Guess, Inner::Adjective),
        )),
        (4, "ましょう") => Some(result(
            word(&[plain, "でしょう"])?,
            Head::Frame(Frame::PoliteGuess, Inner::Adjective),
        )),
        (4, "ませんか?") => Some(result(
            word(&[stem, "ないですか?"])?,
            Head::Frame(Frame::Question, Inner::Adjective),
        )),
        (1, "ず") => Some(result(word(&[stem, "なくて"])?, Head::AdjectiveTe(None))),
        (4, "ながら") => Some(result(word(&[plain, "ながら"])?, Head::Link)),
        (0, "ないでください") => suru(stem, form, suffix),
        (0, "ないで") => Some(result(word(&[stem, "なくて"])?, Head::AdjectiveTe(None))),
        (6, _) if plain.ends_with("ない") && progression.is_some() => {
            let (style, ending) = progression?;
            let Some(kind) = aspect else {
                let te = word(&[plain, "で"])?;
                return progress(te.as_str(), Progression::Full, style, ending);
            };
            let base = plain.strip_suffix("ない")?;
            let te = base.strip_suffix('い').unwrap_or(base);
            let v = style.progressive(te, kind)?;
            match ending {
                Ending::Te => Some(result(v.inflect(0, "なくて")?, Head::AdjectiveTe(aspect))),
                Ending::Finite(mut f) => {
                    f.negative = true;
                    // The negative adjective keeps its past in 〜なかった.
                    if f.past {
                        f.polite = false;
                    }
                    finish(v, Ending::Finite(f), None)
                }
            }
        }
        _ => suru(stem, form, suffix),
    }
}

// If the new ending has a polite counterpart, inflect the lexical verb
// inside ます first. Never treat the last syllable of ます as a new verb.
fn polite_past(past: &str, form: usize, suffix: &str) -> Option<Edit> {
    let (form, suffix) = match (form, suffix) {
        (0, "ない") => (4, "ません"),
        (6, "ている") => (6, "ています"),
        (6, "てる") => (6, "てます"),
        _ => (form, suffix),
    };
    past_or_listing(past, false, form, suffix)
}
// Only a finite, independently inflectable ending can carry ます.
// Negative pasts with no corresponding polite stroke retain their scope.
fn polite_ending(negative: bool, layer: Layer, predicate: Predicate) -> Option<Ending> {
    use Auxiliary::*;
    if negative && !matches!(predicate.aux, Progressive(_)) {
        return None;
    }
    let f = match predicate.ending {
        Ending::Te if negative => Features::default(),
        Ending::Te => return None,
        Ending::Finite(f) => f,
    };
    // The causative is expressed by させる alone. A following adjective
    // (させない) or closed past (させた) keeps its own inflection.
    if matches!(predicate.aux, Base | Causative) || (!negative && f.negative && f.past) {
        return None;
    }
    if predicate.aux == Completion(Style::Short) && f.past && layer != Layer::Completion {
        return None;
    }
    Some(Ending::Finite(f.merge(Features {
        polite: true,
        negative,
        past: false,
    })))
}

fn courteous(
    before: &str,
    p: PoliteForm,
    verb: Option<Verb>,
    form: usize,
    suffix: &str,
) -> Option<Edit> {
    use PoliteForm::*;
    if matches!(p, Past | NegativePast) {
        if extends_past(form, suffix) {
            return past_or_listing(before, false, form, suffix);
        }
        let v = verb?;
        let past = if p == Past {
            v.inflect(6, "た")?
        } else {
            v.inflect(0, "なかった")?
        };
        return polite_past(past.as_str(), form, suffix);
    }
    if p == Continuative {
        return courteous(
            word(&[before.strip_suffix("まし")?, "ます"])?.as_str(),
            Present,
            verb,
            form,
            suffix,
        );
    }
    if let Some((stem, end)) = p.attach(before, form, suffix) {
        let text = word(&[stem, end])?;
        let next = match end {
            "ましたら" | "ませんでしたら" => Head::Tara(None),
            "ましたり" | "ませんでしたり" => Head::Listing,
            "ましょう" => head(verb, 4, end, text)?,
            "まし" => Head::Polite(Continuative, verb),
            "ますれば" => Head::Conditional(verb),
            "まして" | "ませんで" => Head::PoliteLink(p, verb?),
            _ => Head::Polite(PoliteForm::from_suffix(end)?, verb),
        };
        return Some(result(text, next));
    }
    let stem = before.strip_suffix(p.ending())?;
    let negative = p == Negative;
    if let Some(f) = Features::from_parts(form, suffix)
        && f.polite
    {
        let polite = f
            .merge(Features {
                negative,
                ..Features::default()
            })
            .polite_form();
        return Some(result(
            word(&[stem, polite.ending()])?,
            Head::Polite(polite, verb),
        ));
    }
    if let Some(end) = match (form, suffix) {
        (4, "ませんか?") => Some("ませんか?"),
        (4, "ましょう") | (7, "") => Some("ましょう"),
        _ => None,
    } {
        let text = word(&[stem, end])?;
        return Some(result(text, head(verb, 4, end, text)?));
    }
    let verb = verb?;
    if let Some(predicate) = Predicate::parse(form, suffix)
        && let Some(ending) = polite_ending(negative, verb.layer, predicate)
    {
        if let (Layer::Completion, Auxiliary::Completion(style)) = (verb.layer, predicate.aux)
            && let Ending::Finite(f) = predicate.ending
            && !f.polite
        {
            return finish(completion(verb, style)?, ending, None);
        }
        return compose(
            verb,
            Predicate {
                ending,
                ..predicate
            },
        );
    }
    if negative && (form, suffix) == (0, "なくていい") {
        return conjugate(verb, form, suffix);
    }
    if negative {
        let plain = verb.inflect(0, "ない")?;
        return adjective(plain.as_str(), true, form, suffix, verb.progression());
    }
    let (f, s) = if (form, suffix) == (6, "てくれ") {
        (6, "てください")
    } else {
        (form, suffix)
    };
    let (text, next, offset, _) = conjugate(verb, f, s)?;
    let next = match next? {
        Head::Negative(v) => Head::Adjective(v.progression()),
        other => other,
    };
    match next {
        Head::Modal(v, modal) => Some((
            word(&[text.as_str(), "です"])?,
            Some(Head::Modal(v, modal)),
            offset,
            false,
        )),
        Head::Adjective(aspect) => {
            let (body, head, _, _) = adjective(&text.as_str()[offset..], false, 4, "ます", aspect)?;
            Some((
                word(&[&text.as_str()[..offset], body.as_str()])?,
                head,
                offset,
                false,
            ))
        }
        Head::Verb(v) => linked(&text.as_str()[..offset], v, 4, "ます"),
        other => Some((text, Some(other), offset, false)),
    }
}

fn copular(before: &str, copula: Copula, form: usize, suffix: &str) -> Option<Edit> {
    use Copula::*;
    if matches!(
        copula,
        PlainPast | NegativePast | PolitePast | PoliteNegativePast
    ) {
        if matches!(copula, PolitePast | PoliteNegativePast) && !extends_past(form, suffix) {
            return polite_past(
                if copula == PolitePast {
                    "だった"
                } else {
                    "ではなかった"
                },
                form,
                suffix,
            );
        }
        return past_or_listing(before, false, form, suffix);
    }
    if let Some(ending) = copula.inflect(form, suffix) {
        let text = word(&[ending])?;
        let next = match ending {
            "なら" => Head::Conditional(None),
            "じゃなくて" => Head::AdjectiveTe(None),
            "で" => Head::Copula(Plain),
            "でして" => Head::Copula(Polite),
            "ではありませんで" => Head::Copula(PoliteNegative),
            "だろう" | "でしょう" => Head::Frame(Frame::parse(ending)?, Inner::Copula),
            _ => Copula::from_ending(ending)
                .map(Head::Copula)
                .or_else(|| head(None, form, suffix, text))?,
        };
        return Some(result(text, next));
    }
    if matches!(copula, Negative | NegativeContinuative) {
        return adjective(before, false, form, suffix, None);
    }
    if copula == PoliteNegative {
        return adjective("ではない", true, form, suffix, None);
    }
    if let Some(ending) = match (form, suffix) {
        (0, "なければ") => Some("ではなければ"),
        (4, "ます") => Some("です"),
        (4, "ました") => Some("でした"),
        (4, "ません") => Some("ではありません"),
        (4, "ましょう") => Some("でしょう"),
        (4, "ませんか?") => Some("ではありませんか?"),
        (4, "") => Some("であり"),
        (8, "ば") => Some("であれば"),
        (1, "ず") => Some("ではなく"),
        (4, "ながら") => Some("でありながら"),
        (6, "ていい") => Some("でいい"),
        (0, "なくていい") => Some("じゃなくていい"),
        (6, "ちゃいけない") => Some("じゃいけない"),
        _ => None,
    } {
        let next = match ending {
            "でしょう" => Head::Frame(Frame::parse(ending)?, Inner::Copula),
            "ではありませんか?" => Head::Frame(Frame::Question, Inner::Copula),
            "であり" => Head::Copula(Polite),
            "でありながら" => Head::Link,
            "であれば" | "ではなければ" => Head::Conditional(None),
            _ => Copula::from_ending(ending)
                .map(Head::Copula)
                .unwrap_or(Head::Adjective(None)),
        };
        return Some(result(word(&[ending])?, next));
    }
    if let Some((style, ending)) = progressive(suffix) {
        return progress("で", Progression::Full, style, ending);
    }
    match (form, suffix) {
        (4, "たい")
        | (6, "てほしい" | "てください" | "てくれ")
        | (0, "ないで" | "ないでください") => linked(
            "で",
            Verb {
                layer: Layer::Progressive(Progression::Full),
                ..as_verb("いる", VerbClass::IchidanUpper)?
            },
            form,
            suffix,
        ),
        _ => suru("に", form, suffix),
    }
}

fn condition(
    before: &str,
    verb: Option<Verb>,
    form: usize,
    suffix: &str,
    aspect: Option<Progression>,
) -> Option<Edit> {
    if before == "であれば" && (form, suffix) == (0, "なければ") {
        return Some(result(word(&["ではなければ"])?, Head::Conditional(None)));
    }
    if matches!(before, "なら" | "であれば")
        && matches!((form, suffix), (6, "た") | (0, "なかった"))
    {
        let text = if suffix == "た" {
            "だったりすれば"
        } else {
            "じゃなかったりすれば"
        };
        return Some(result(word(&[text])?, Head::Conditional(None)));
    }
    if verb.is_none()
        && let Some(prefix) = before.strip_suffix("すれば")
    {
        let v = as_verb("する", VerbClass::Suru)?;
        let (text, next, offset, _) = condition("すれば", Some(v), form, suffix, None)?;
        return Some((
            word(&[prefix, text.as_str()])?,
            next,
            prefix.len() + offset,
            false,
        ));
    }
    let lemma = verb.as_ref().map(|v| (v.lemma.as_str(), v.class));
    if (form, suffix) == (0, "ない")
        && let Some(text) = negative_condition(before, lemma)
    {
        return Some(result(
            text,
            verb.and_then(Verb::progression)
                .map_or(Head::Conditional(None), Head::NegativeIf),
        ));
    }
    if (form, suffix) == (6, "た")
        && let Some(text) = past_inside_condition(before, lemma)
    {
        return Some(result(text, Head::Conditional(None)));
    }
    if (form, suffix) == (8, "ば") {
        return Some(result(
            word(&[before])?,
            aspect.map_or(Head::Conditional(verb), Head::NegativeIf),
        ));
    }
    // Keep the conditional outside the new inflection when it has a
    // conditional of its own (話せば + ている -> 話していれば).
    let inner = if let Some(v) = verb {
        conjugate(v, form, suffix)
    } else if let Some(stem) = before.strip_suffix("ければ") {
        adjective(word(&[stem, "い"])?.as_str(), false, form, suffix, aspect)
    } else if before == "なら" || before == "であれば" {
        copular("だ", Copula::Plain, form, suffix)
    } else {
        None
    };
    if let Some((text, Some(next), offset, _)) = inner {
        let tail = text.as_str();
        let base = match next {
            Head::Verb(v) | Head::Passive { derived: v, .. } => Some(v),
            _ => None,
        };
        if let Some(v) = base {
            return linked(&tail[..offset], v, 8, "ば");
        }
        let adjective = match next {
            Head::Negative(v) => Some(v.progression()),
            Head::Modal(..) => Some(None),
            Head::Adjective(kind) => Some(kind),
            Head::AdjectiveTe(kind @ Some(_)) if matches!(suffix, "ていて" | "てて") => {
                Some(kind)
            }
            _ => None,
        };
        if let Some(kind) = adjective {
            let plain = tail.strip_suffix('て').unwrap_or(tail);
            return Some(result(
                adjective_tail(plain, 8, "ば")?,
                kind.map_or(Head::Conditional(None), Head::NegativeIf),
            ));
        }
        if matches!(next, Head::Past(..)) {
            let plain = tail.strip_suffix("です").unwrap_or(tail);
            return Some(result(word(&[plain, "りすれば"])?, Head::Conditional(None)));
        }
        if matches!(next, Head::Conditional(_) | Head::NegativeIf(_)) {
            return Some(result(text, next));
        }
    }
    // There is no inflection after a closed conditional. Introduce the
    // following predicate with the conditional's own listing form.
    let base = if let Some(v) = verb {
        v.inflect(6, "たり")?
    } else if let Some(stem) = before.strip_suffix("ければ") {
        word(&[stem, "かったり"])?
    } else if matches!(before, "なら" | "であれば") {
        word(&["だったり"])?
    } else {
        word(&[before])?
    };
    suru(base.as_str(), form, suffix)
}

// Keep an outer wish or permission when the modifier describes its action.
// Negation and tense still inflect the adjective first (話したくない).
fn modal_edit(before: &str, v: Verb, modal: Modal, form: usize, suffix: &str) -> Option<Edit> {
    let polite = before.ends_with("です");
    if let Some(predicate) = Predicate::parse(form, suffix)
        && matches!(
            predicate.aux,
            Auxiliary::Causative | Auxiliary::Progressive(_)
        )
        && predicate.ending == Ending::Finite(Features::default())
    {
        let (derived, inner, offset, _) = compose(v, predicate)?;
        if let Some(Head::Verb(inner)) = inner {
            let (f, s) = modal.ending();
            let text = inner.inflect(f, s)?;
            let text = if polite {
                word(&[text.as_str(), "です"])?
            } else {
                text
            };
            return Some((
                word(&[&derived.as_str()[..offset], text.as_str()])?,
                Some(Head::Modal(inner, modal)),
                offset,
                false,
            ));
        }
    }
    let mut edit = adjective(before, polite, form, suffix, None)?;
    if edit.0.as_str() == before || (form, suffix) == (4, "ます") {
        edit.1 = Some(Head::Modal(v, modal));
    }
    Some(edit)
}

impl Pending {
    // A spelling switch can change a past without adding a second event.
    // The layer check excludes lexical verbs such as 建てた and しまう.
    // None means no switch. Some(None) is a selected rewrite that exceeded
    // capacity and must not fall through to a different grammatical rule.
    fn switch_past(self, before: &str, predicate: Predicate) -> Option<Option<Edit>> {
        let (verb, aspect, polite) = match self.head {
            Head::Past(v, kind) => (v, kind, false),
            Head::Polite(PoliteForm::Past, Some(v)) => (Some(v), v.progression(), true),
            _ => return None,
        };
        let Ending::Finite(f) = predicate.ending else {
            return None;
        };
        match predicate.aux {
            Auxiliary::Completion(style) if !f.polite => {
                let v = verb?;
                if v.layer != Layer::Completion
                    || v.lemma.as_str().ends_with("しまう") != (style == Style::Short)
                {
                    return None;
                }
                let ending = Ending::Finite(Features {
                    past: true,
                    polite,
                    negative: false,
                });
                Some(completion(v, style).and_then(|v| finish(v, ending, None)))
            }
            Auxiliary::Progressive(style)
                if f.past && aspect == Some(Progression::Contractible) =>
            {
                let stem = before.strip_suffix(predicate.ending.parts().1)?;
                let te = match style.opposite() {
                    Style::Full => stem.strip_suffix('い')?,
                    Style::Short => stem,
                };
                te.ends_with(['て', 'で'])
                    .then(|| progress(te, Progression::Contractible, style, predicate.ending))
            }
            _ => None,
        }
    }

    pub(super) fn attach_form(self, form: usize, suffix: &str) -> Option<Edit> {
        let before = &self.text()[self.active_start..];
        let unchanged = || Some((word(&[before])?, Some(self.head), 0, self.root));
        // A verbal た/だ already has exactly the sound change required
        // by てやる → たる / でやる → だる. Keep the resulting verb so
        // further strokes inflect it (読んだ → 読んだります → 読んだりました).
        // A past on an auxiliary still belongs to that auxiliary.
        if let Head::Past(Some(v), _) = self.head {
            if v.layer == Layer::ContractedYaru && (form, suffix) == (6, "た") {
                return unchanged();
            }
            if (v.layer == Layer::Lexical
                && matches!(
                    (form, suffix),
                    (5 | 7, "") | (4, "ます" | "ました" | "たい" | "ましょう")
                ))
                || (form, suffix) == (6, "た")
            {
                let contracted = Verb {
                    lemma: word(&[before, "る"])?,
                    class: VerbClass::GodanR,
                    layer: Layer::ContractedYaru,
                };
                return conjugate(contracted, form, suffix);
            }
        }
        if (form, suffix) == (5, "")
            && !matches!(
                self.head,
                Head::VerbTe(_)
                    | Head::Adjective(_)
                    | Head::Modal(..)
                    | Head::Negative(_)
                    | Head::Copula(
                        Copula::Plain
                            | Copula::Polite
                            | Copula::Negative
                            | Copula::NegativeContinuative
                    )
                    | Head::AdjectiveTe(_)
                    | Head::Listing
                    | Head::Link
                    | Head::Renyou(_)
                    | Head::Directive(..)
            )
        {
            return unchanged();
        }
        if matches!(
            self.head,
            Head::Past(..) | Head::Polite(PoliteForm::Past, _)
        ) && let Some(predicate) = Predicate::parse(form, suffix)
            && let Some(change) = self.switch_past(before, predicate)
        {
            return change;
        }
        match self.head {
            // Adjectives and negatives carry no base verb.
            Head::Past(None, _) if (form, suffix) == (6, "た") => unchanged(),
            Head::Past(Some(verb), _) if matches!((form, suffix), (4, "ます" | "ました")) => {
                conjugate(verb, 4, "ました")
            }
            Head::Past(None, _) if matches!((form, suffix), (4, "ます" | "ました")) => {
                // Adjectival pasts (including 〜なかった) take です.
                if before.ends_with("かった") {
                    return Some(result(word(&[before, "です"])?, self.head));
                }
                unchanged()
            }
            Head::Past(v, _) => {
                let past = before.strip_suffix("です").unwrap_or(before);
                if (form, suffix) == (6, "たら") {
                    return Some(result(word(&[past, "ら"])?, Head::Tara(v)));
                }
                past_or_listing(past, false, form, suffix)
            }
            Head::Listing => past_or_listing(before, true, form, suffix),
            Head::Tara(v) => {
                let base = before.strip_suffix('ら')?;
                match (form, suffix) {
                    (8, "ば") => Some(result(word(&[before, "ば"])?, Head::Conditional(None))),
                    (6, "たら") => unchanged(),
                    (6, "たり") => Some(result(word(&[base, "り"])?, Head::Listing)),
                    (0, "ない") => {
                        let text = if let Some(verb) = v {
                            verb.inflect(0, "なかったら")?
                        } else if let Some(stem) = base.strip_suffix("かった") {
                            word(&[stem, "くなかったら"])?
                        } else if let Some(stem) = base.strip_suffix("だった") {
                            word(&[stem, "じゃなかったら"])?
                        } else {
                            word(&[base, "りしなかったら"])?
                        };
                        Some(result(text, Head::Tara(None)))
                    }
                    _ => suru(word(&[base, "り"])?.as_str(), form, suffix),
                }
            }
            Head::Conditional(v) => condition(before, v, form, suffix, None),
            Head::NegativeIf(kind) => condition(before, None, form, suffix, Some(kind)),
            Head::VerbTe(v)
                if matches!((form, suffix), (6, "ていい" | "てほしい"))
                    && v.progression().is_none() =>
            {
                conjugate(v, form, suffix)
            }
            Head::VerbTe(v) if matches!((form, suffix), (6, "てください" | "てくれ")) => {
                Some(result(
                    word(&[before, suffix.strip_prefix('て')?])?,
                    Directive::request(Some(v), suffix),
                ))
            }
            Head::VerbTe(_) => from_te(before, form, suffix, Progression::Contractible),
            Head::Te | Head::Link if before.ends_with("ないで") || before.ends_with('ず') => {
                if matches!(suffix, "てください" | "てくれ" | "ていい" | "てほしい")
                {
                    let tail = suffix.strip_prefix('て')?;
                    let link = if before.ends_with('ず') { "に" } else { "" };
                    return Some(result(
                        word(&[before, link, tail])?,
                        if matches!(tail, "ほしい" | "いい") {
                            Head::Adjective(None)
                        } else {
                            Directive::request(None, tail)
                        },
                    ));
                }
                let prefix = if before.ends_with('ず') {
                    word(&[before, "に"])?
                } else {
                    word(&[before])?
                };
                let lemma = word(&[prefix.as_str(), "いる"])?;
                let mut v = as_verb(lemma.as_str(), VerbClass::IchidanUpper)?;
                v.layer = Layer::Progressive(Progression::Full);
                conjugate(v, form, suffix)
            }
            Head::Te | Head::Link => suru(before, form, suffix),
            Head::Negative(v) if (form, suffix) == (0, "なくていい") => {
                conjugate(v, form, suffix)
            }
            Head::Negative(v) => adjective(before, false, form, suffix, v.progression()),
            Head::Modal(v, modal) => modal_edit(before, v, modal, form, suffix),
            Head::AdjectiveTe(kind) | Head::Adjective(kind) | Head::PoliteAdjective(kind) => {
                let polite = matches!(self.head, Head::PoliteAdjective(_));
                let (text, next, offset, _) = adjective(before, polite, form, suffix, kind)?;
                // Preserve a lexical adjective through しい → しく,
                // including a return from しくて or しいです.
                let root = self.root && matches!((form, suffix), (4, "" | "ます") | (6, "て"));
                Some((text, next, offset, root))
            }
            Head::Polite(PoliteForm::Past | PoliteForm::NegativePast, _)
            | Head::Copula(Copula::PolitePast | Copula::PoliteNegativePast)
                if matches!((form, suffix), (6, "た") | (4, "ます" | "ました")) =>
            {
                unchanged()
            }
            Head::Copula(Copula::PlainPast | Copula::NegativePast)
                if (form, suffix) == (6, "た") =>
            {
                unchanged()
            }
            Head::Copula(c @ (Copula::PlainPast | Copula::NegativePast))
                if matches!((form, suffix), (4, "ます" | "ました")) =>
            {
                let polite = c.inflect(4, "ます")?;
                Some(result(
                    word(&[polite])?,
                    Head::Copula(Copula::from_ending(polite)?),
                ))
            }
            Head::Copula(c) => copular(before, c, form, suffix),
            Head::Polite(p, verb) => courteous(before, p, verb, form, suffix),
            Head::PoliteLink(p, verb) => {
                let base = verb.inflect(4, p.ending())?;
                courteous(base.as_str(), p, Some(verb), form, suffix)
            }
            Head::Frame(frame, inner) => frame.attach(inner, before, form, suffix),
            Head::Directive(action, kind) => kind.attach(action, before, form, suffix),
            Head::Proposal(v, proposal) => proposal.attach(v, before, form, suffix),
            Head::Closed => unchanged(),
            Head::ProgressiveTe(kind) => {
                let bare = before
                    .strip_suffix("いて")
                    .or_else(|| before.strip_suffix('て'))?;
                let full = before.ends_with("いて");
                let mut v = as_verb(
                    word(&[bare, if full { "いる" } else { "る" }])?.as_str(),
                    if full {
                        VerbClass::IchidanUpper
                    } else {
                        VerbClass::IchidanLower
                    },
                )?;
                v.layer = Layer::Progressive(kind);
                conjugate(v, form, suffix)
            }
            Head::Passive { original, .. } if form == 2 => {
                let causative = Auxiliary::Causative.derive(original)?;
                let derived = Auxiliary::Passive.derive(causative)?;
                finish(derived, Predicate::parse(form, suffix)?.ending, None)
            }
            Head::Renyou(None) => suru(before, form, suffix),
            Head::Verb(v)
            | Head::PhoneticVerb(v)
            | Head::Renyou(Some(v))
            | Head::Passive { derived: v, .. } => {
                if (form, suffix) == (4, "") && v.class == VerbClass::GodanRHonorific {
                    return Some(result(v.inflect(10, "")?, Head::Renyou(Some(v))));
                }
                let (text, next, offset, _) = conjugate(v, form, suffix)?;
                Some((text, next, offset, self.root && form == 3))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    extern crate std;
    use std::format;

    // The matrix below is a product of independently specified Japanese stems
    // and endings. It includes unassigned forms such as 読ませませんでした.
    #[test]
    fn derivation_and_finite_ending_are_independent() {
        use Auxiliary::*;
        let read = as_verb("よむ", VerbClass::GodanM).unwrap();
        for (aux, dictionary, negative_stem, polite_stem, past, te) in [
            (Base, "よむ", "よま", "よみ", "よんだ", "よんで"),
            (
                Causative,
                "よませる",
                "よませ",
                "よませ",
                "よませた",
                "よませて",
            ),
            (
                Passive,
                "よまれる",
                "よまれ",
                "よまれ",
                "よまれた",
                "よまれて",
            ),
            (Potential, "よめる", "よめ", "よめ", "よめた", "よめて"),
            (
                Progressive(Style::Full),
                "よんでいる",
                "よんでい",
                "よんでい",
                "よんでいた",
                "よんでいて",
            ),
            (
                Progressive(Style::Short),
                "よんでる",
                "よんで",
                "よんで",
                "よんでた",
                "よんでて",
            ),
            (
                Completion(Style::Full),
                "よんでしまう",
                "よんでしまわ",
                "よんでしまい",
                "よんでしまった",
                "よんでしまって",
            ),
            (
                Completion(Style::Short),
                "よんじゃう",
                "よんじゃわ",
                "よんじゃい",
                "よんじゃった",
                "よんじゃって",
            ),
        ] {
            let check = |ending, expected: &str| {
                let (actual, head, offset, _) = compose(read, Predicate { aux, ending }).unwrap();
                assert_eq!(offset, 0);
                assert!(head.is_some());
                assert_eq!(actual.as_str(), expected, "{aux:?} {ending:?}");
            };
            check(Ending::Te, te);
            for (past_tense, affirmative, negative, masu, masen) in [
                (false, dictionary, "ない", "ます", "ません"),
                (true, past, "なかった", "ました", "ませんでした"),
            ] {
                let finite = |negative, polite| {
                    Ending::Finite(Features {
                        negative,
                        polite,
                        past: past_tense,
                    })
                };
                check(finite(false, false), affirmative);
                check(finite(true, false), &format!("{negative_stem}{negative}"));
                check(finite(false, true), &format!("{polite_stem}{masu}"));
                check(finite(true, true), &format!("{polite_stem}{masen}"));
            }
        }
    }
}
