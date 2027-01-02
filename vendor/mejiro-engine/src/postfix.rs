//! Allocation-free connection of consecutive Mejiro grammatical strokes.
use crate::{
    Context, Mode, Result, RuleStore, State, Stroke, Text,
    conjugation::{Conjugation, stroke_ending, voiced_suffix},
    ime::{self, AdjectiveEnding, SegmentKind, VerbClass, VerbInfo},
};

mod chain;
mod copula;
mod grammar;
mod projection;
use chain::sentence::{Directive, Frame, Inner, Proposal};
use copula::Copula;
use grammar::Predicate;
pub use projection::{Projection, Rewrite, adjective_stem};

type Word = Text<128>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Verb {
    layer: Layer,
    class: VerbClass,
    lemma: Word,
}
// Track derivation independently of the kana. For example, 見せる is a
// lexical verb, while 見させる has a causative layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Layer {
    Lexical,
    ContractedYaru,
    Progressive(Progression),
    Passive(VerbClass),
    Causative,
    Potential,
    Completion,
}

// Only the verbal auxiliary ている drops い. In 〜ないでいる,
// 〜ずにいる and 〜でいる the same kana belong to a different construction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Progression {
    Contractible,
    Full,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Modal {
    Want,
    Wish,
    Permission,
    Exemption,
}

impl Modal {
    fn ending(self) -> (usize, &'static str) {
        match self {
            Self::Want => (4, "たい"),
            Self::Wish => (6, "てほしい"),
            Self::Permission => (6, "ていい"),
            Self::Exemption => (0, "なくていい"),
        }
    }
}

impl Verb {
    fn progression(self) -> Option<Progression> {
        match self.layer {
            Layer::Progressive(kind) => Some(kind),
            _ => None,
        }
    }

    fn from_stroke(text: &str, info: VerbInfo) -> Option<Self> {
        let class = info.class?;
        let source = crate::lexical::Paradigm::from_emitted(info, text)?;
        Some(Self {
            layer: Layer::Lexical,
            class,
            lemma: word(&source.lemma_parts())?,
        })
    }

    fn inflect(self, form: usize, suffix: &str) -> Option<Word> {
        let (conjugation, stem) = Conjugation::for_lemma(self.class, self.lemma.as_str())?;
        conjugation.inflect(stem, form, suffix).ok()
    }
}

fn word(parts: &[&str]) -> Option<Word> {
    let mut result = Word::new();
    for part in parts {
        result.push(part).ok()?;
    }
    Some(result)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Head {
    Verb(Verb),
    PhoneticVerb(Verb),
    Passive { original: Verb, derived: Verb },
    Adjective(Option<Progression>),
    Negative(Verb),
    Copula(Copula),
    Polite(crate::conjugation::PoliteForm, Option<Verb>),
    PoliteLink(crate::conjugation::PoliteForm, Verb),
    PoliteAdjective(Option<Progression>),
    AdjectiveTe(Option<Progression>),
    Tara(Option<Verb>),
    Link,
    Proposal(Verb, Proposal),
    Frame(Frame, Inner),
    Closed,
    Modal(Verb, Modal),
    Directive(Option<Verb>, Directive),
    NegativeIf(Progression),
    Te,
    VerbTe(Verb),
    ProgressiveTe(Progression),
    Past(Option<Verb>, Option<Progression>),
    Listing,
    Conditional(Option<Verb>),
    Renyou(Option<Verb>),
}

fn adjective_head(form: AdjectiveEnding) -> Option<Head> {
    Some(match form {
        AdjectiveEnding::Past | AdjectiveEnding::NegativePast => Head::Past(None, None),
        AdjectiveEnding::Te => Head::AdjectiveTe(None),
        AdjectiveEnding::Conditional => Head::Conditional(None),
        AdjectiveEnding::Tara => Head::Tara(None),
        _ => Head::Adjective(None),
    })
}

/// Conjugation of a derivational ending which produces a new lexical verb.
pub fn derived_verb_class(suffix: &str) -> Option<VerbClass> {
    use VerbClass::*;
    match suffix {
        "てくる" => Some(Kuru),
        "ていく" => Some(Iku),
        "てあげる" | "てくれる" | "かねる" | "たげる" | "せられる" | "される" | "える" | "うる"
        | "てる" => Some(IchidanLower),
        "すぎる" | "ている" => Some(IchidanUpper),
        "ていただく" | "ておく" | "とく" => Some(GodanK),
        "てく" => Some(GodanKSokuon),
        "てくださる" | "ていらっしゃる" | "てらっしゃる" | "なさる" | "おっしゃる" | "ござる" => {
            Some(GodanRHonorific)
        }
        "てもらう" | "ちまう" | "てしまう" | "ちゃう" => Some(GodanW),
        "ておる" | "とる" | "たがる" | "きる" | "はる" => Some(GodanR),
        "てある" => Some(Aru),
        _ => None,
    }
}

/// The inflection class and dictionary form of the new predicate.
pub fn derived_verb<'a>(
    form: usize,
    suffix: &str,
    reading: &'a str,
) -> Option<(VerbClass, [&'a str; 2])> {
    use VerbClass::{IchidanLower, IchidanUpper};
    let class = match (form, suffix) {
        (2, "せる") => IchidanLower,
        (9, "る" | "られる") => [IchidanUpper, IchidanLower]
            .into_iter()
            .find(|&class| Conjugation::for_lemma(class, reading).is_some())?,
        _ => derived_verb_class(suffix)?,
    };
    let lemma = if suffix == "うる" {
        [reading.strip_suffix("うる")?, "える"]
    } else {
        [reading, ""]
    };
    Some((class, lemma))
}

/// Whether an emitted verbal suffix has the paradigm of an i-adjective.
pub(crate) fn adjectival_ending(suffix: &str) -> bool {
    suffix.ends_with("ない")
        || matches!(
            suffix,
            "たい"
                | "たく"
                | "やすい"
                | "やすく"
                | "にくい"
                | "にくく"
                | "づらい"
                | "がたい"
                | "てほしい"
                | "てよい"
                | "ていい"
                | "なくていい"
                | "なく"
        )
}

fn head(verb: Option<Verb>, form: usize, suffix: &str, text: Word) -> Option<Head> {
    use VerbClass::*;
    if let Some(predicate) = Predicate::parse(form, suffix) {
        return predicate.emitted_head(verb, text.as_str());
    }
    let inherited = verb.and_then(Verb::progression);
    if let Some(v) = verb {
        let modal = match (form, suffix) {
            (4, "たい") => Some(Modal::Want),
            (6, "てほしい") => Some(Modal::Wish),
            (6, "ていい") => Some(Modal::Permission),
            (0, "なくていい") => Some(Modal::Exemption),
            _ => None,
        };
        if let Some(modal) = modal {
            return Some(Head::Modal(v, modal));
        }
        if let Some(proposal) = Proposal::parse(form, suffix) {
            return Some(if suffix == "ませんか?" && v.class == Kureru {
                Head::Closed
            } else {
                Head::Proposal(v, proposal)
            });
        }
    }
    match (form, suffix) {
        (6, "たら") => return Some(Head::Tara(verb)),
        (_, "てください" | "てくれ") => return Some(Directive::request(verb, suffix)),
        (_, "ないでください") => return Some(Head::Directive(None, Directive::Please)),
        (_, "なさい") => return Some(Head::Directive(verb, Directive::Command)),
        (_, "ませんか?") => return Some(Head::Closed),
        (_, "ず" | "ながら" | "ないで") => return Some(Head::Link),
        _ => {}
    }
    if suffix == "なければ"
        && let Some(kind) = inherited
    {
        return Some(Head::NegativeIf(kind));
    }
    if suffix.ends_with("れば") || (form, suffix) == (8, "ば") {
        return Some(Head::Conditional(if suffix == "なければ" {
            None
        } else {
            verb
        }));
    }
    if suffix == "たり" {
        return Some(Head::Listing);
    }
    if adjectival_ending(suffix) {
        return Some(Head::Adjective(None));
    }
    if suffix.ends_with('た') {
        return Some(Head::Past(None, None));
    }
    if let Some((class, lemma)) = derived_verb(form, suffix, text.as_str()) {
        return Some(Head::Verb(Verb {
            layer: Layer::Lexical,
            class,
            lemma: word(&lemma)?,
        }));
    }
    if (form, suffix) == (4, "") {
        return if inherited.is_some() && text.as_str().ends_with(['て', 'で']) {
            Some(Head::VerbTe(verb?))
        } else {
            Some(Head::Renyou(verb))
        };
    }
    suffix.ends_with('て').then_some(Head::Te)
}

/// A trailing grammatical unit known to be contiguous with the cursor.
/// Keep it alongside the host's history and discard it at editing boundaries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pending {
    text: Word,
    head: Head,
    active_start: usize,
    root: bool,
}
impl Pending {
    pub fn text(&self) -> &str {
        self.text.as_str()
    }

    fn replaceable_stem(&self) -> Option<&str> {
        if !self.root {
            return None;
        }
        let verb = match &self.head {
            Head::Verb(verb) => verb,
            Head::Passive { original, .. } => original,
            _ => return None,
        };
        let (_, stem) = Conjugation::for_lemma(verb.class, verb.lemma.as_str())?;
        (!stem.is_empty() && self.text().get(self.active_start..)?.starts_with(stem))
            .then_some(stem)
    }

    /// Bare right-hand verb endings share keys with editing commands. An
    /// immediately preceding, replaceable verb stem gives the ending priority.
    pub fn uses_commands(&self, raw: &str) -> bool {
        !matches!(raw, "-T" | "-K" | "-N" | "-Tn" | "-Kn" | "-Nn")
            || self.replaceable_stem().is_none()
    }
}

/// Compare the two kana tails at a UTF-8 boundary, leaving common text in place.
#[derive(Clone, Copy, Debug)]
pub struct Replacement {
    pub common_bytes: usize,
    pub rewrite: Rewrite,
    text: Word,
}
impl Replacement {
    pub fn suffix(&self) -> &str {
        &self.text.as_str()[self.common_bytes..]
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Update {
    /// Treatment selected by the stroke, if the layout assigns one.
    pub honorific: Option<crate::conjugation::HonorificLookup>,
    pub pending: Option<Pending>,
    pub replacement: Option<Replacement>,
}

/// Inflect a recognized copula without involving a lexical verb.
pub fn copula_tail(previous: &str, form: usize, suffix: &str) -> Option<&'static str> {
    Copula::from_ending(previous)?.inflect(form, suffix)
}

/// Grammatical uses of the standalone fixed endings.
pub fn fixed_tail_form(raw: &str, text: &str) -> Option<(usize, &'static str)> {
    match (raw, text) {
        ("-TKNA", "ば") => Some((8, "ば")),
        ("-STA", "ら") => Some((6, "たら")),
        ("-STIU", "り") => Some((6, "たり")),
        _ => None,
    }
}

/// Shared rules for connecting a particle to a complete grammatical tail.
pub fn particle_tail<const N: usize>(
    previous: &str,
    particle: &str,
    plain_copula: bool,
) -> Option<Text<N>> {
    let (particle, punctuation) = particle
        .strip_suffix('、')
        .map_or((particle, ""), |p| (p, "、"));
    let stem = if plain_copula {
        previous.strip_suffix('だ')?
    } else {
        previous
    };
    let (connector, ending) = match (plain_copula, particle) {
        (_, "を" | "をも") => (if plain_copula { "なの" } else { "の" }, particle),
        (true, "では" | "でも") => ("", particle),
        // A typed の stays explicit. Only the copula before it changes.
        (true, ending) if ending.starts_with('の') => ("な", ending),
        _ => return None,
    };
    let mut result = Text::new();
    result.push(stem).ok()?;
    result.push(connector).ok()?;
    result.push(ending).ok()?;
    result.push(punctuation).ok()?;
    Some(result)
}

/// Attach a modifier to a completed past or listing supplied by a text-only host.
/// Use `advance` when stroke history is available to distinguish homophones.
/// A plain past plus ます needs the verb class and returns `None` here.
pub fn outer_suru<const N: usize>(
    previous: &str,
    listing: bool,
    form: usize,
    suffix: &str,
) -> Option<Text<N>> {
    if !listing {
        // A text-only caller has no verb metadata. Avoid repeating a past
        // when the reading could be an adjective, a copula or already polite.
        let polite = previous.ends_with("ました") || previous.ends_with("でした");
        let ambiguous = previous.ends_with("かった")
            || previous.ends_with("だった")
            || previous.ends_with("たった")
            || previous.ends_with("たです");
        if (polite && matches!((form, suffix), (6, "た") | (4, "ます" | "ました")))
            || (ambiguous && (form, suffix) == (6, "た"))
        {
            let mut result = Text::new();
            result.push(previous).ok()?;
            return Some(result);
        }
    }
    let (text, ..) = chain::past_or_listing(previous, listing, form, suffix)?;
    let mut result = Text::new();
    result.push(text.as_str()).ok()?;
    Some(result)
}

/// Add another negative layer inside ば, preserving the outer condition.
pub fn negative_condition<const N: usize>(
    previous: &str,
    lexical_lemma: Option<(&str, VerbClass)>,
) -> Option<Text<N>> {
    let mut result = Text::new();
    if let Some(stem) = previous.strip_suffix("なければ") {
        result.push(stem).ok()?;
        result.push("なくなければ").ok()?;
    } else if previous.ends_with("たりすれば") {
        result.push(previous.strip_suffix("すれば")?).ok()?;
        result.push("しなければ").ok()?;
    } else if previous == "であれば" {
        result.push("ではなければ").ok()?;
    } else if previous == "なら" {
        result.push("じゃなければ").ok()?;
    } else if let Some((lemma, class)) = lexical_lemma {
        let (row, stem) = Conjugation::for_lemma(class, lemma)?;
        return row.inflect(stem, 0, "なければ").ok();
    } else {
        result.push(previous.strip_suffix("ければ")?).ok()?;
        result.push("くなければ").ok()?;
    }
    Some(result)
}

/// Express an otherwise unavailable conditional + past as たりすれば.
pub fn past_inside_condition<const N: usize>(
    previous: &str,
    lexical_lemma: Option<(&str, VerbClass)>,
) -> Option<Text<N>> {
    let mut result = Text::new();
    if let Some(stem) = previous.strip_suffix("なければ") {
        result.push(stem).ok()?;
        result.push("なかったり").ok()?;
    } else if let Some((lemma, class)) = lexical_lemma {
        let (row, stem) = Conjugation::for_lemma(class, lemma)?;
        result = row.inflect(stem, 6, "たり").ok()?;
    } else {
        result.push(previous.strip_suffix("ければ")?).ok()?;
        result.push("かったり").ok()?;
    }
    result.push("すれば").ok()?;
    Some(result)
}

/// Attach a conjugational ending to an identified i-adjective tail.
pub fn adjective_tail<const N: usize>(
    previous: &str,
    form: usize,
    suffix: &str,
) -> Option<Text<N>> {
    let regular_stem = previous
        .strip_suffix('い')
        .or_else(|| previous.strip_suffix('く'))?;
    let ii = previous == "いい"
        || previous.ends_with("ていい")
        || previous.ends_with("でいい")
        || previous.ends_with("ずにいい");
    let mut result = Text::new();
    if ii {
        result.push(previous.strip_suffix("いい")?).ok()?;
        result.push("よ").ok()?;
    } else {
        result.push(regular_stem).ok()?;
    }
    let ending = match (form, suffix) {
        (4, "") => "く",
        (4, "そう") if ii || previous.ends_with("ない") || previous.ends_with("なく") => {
            "さそう"
        }
        (4, "そう") => "そう",
        (4, "げ") => "げ",
        (4, "さ" | "たさ") => "さ",
        (0, "なくて") => "くなくて",
        (0, "ないで") => "くないで",
        (0, "なきゃ") => "くなきゃ",
        (0, "なけりゃ") => "くなけりゃ",
        (6, "たら") => "かったら",
        (6, "たり") => "かったり",
        (0, "なかったら") => "くなかったら",
        (0, "ない") => "くない",
        (0, "なかった") => "くなかった",
        (0, "なければ") => "くなければ",
        (0, "なく") => "くなく",
        (8, "ば") => "ければ",
        (6, "た") => "かった",
        (6, "て") => "くて",
        _ => return None,
    };
    result.push(ending).ok()?;
    Some(result)
}

/// The connection chosen for two adjacent verbs. The host emits one result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Connection {
    Unknown,
    Te,
    TeAuxiliary,
    Renyou,
    Honorific,
}

impl Connection {
    pub fn for_verb(
        raw: &str,
        class: VerbClass,
        lemma: &str,
        preceding_renyou: Option<&str>,
        explicit_te: bool,
    ) -> Self {
        use VerbClass::*;
        if ime::is_independent_predicate(raw, class, lemma) {
            return Self::Unknown;
        }
        let ordinary = match (class, lemma) {
            (GodanR, "なる") => Self::Honorific,
            (Kuru, "くる")
            | (Iku, "いく")
            | (Aru, "ある")
            | (IchidanUpper, "いる" | "みる")
            | (IchidanLower, "あげる" | "くれる")
            | (Kureru, "くれる")
            | (GodanK, "おく" | "いただく")
            | (GodanR, "やる")
            | (GodanW, "しまう" | "もらう")
            | (GodanRHonorific, "くださる" | "いらっしゃる") => Self::TeAuxiliary,
            _ => Self::Te,
        };
        if explicit_te {
            return if ordinary == Self::Honorific {
                Self::Te
            } else {
                ordinary
            };
        }
        let productive = matches!(
            (class, lemma),
            (
                GodanS,
                "だす" | "なおす" | "とおす" | "こなす" | "つくす" | "のこす"
            ) | (GodanK, "ぬく")
                | (GodanM, "こむ")
                | (GodanR, "おわる" | "きる" | "かかる" | "まくる" | "あやまる")
                | (GodanW, "あう" | "そこなう")
                | (IchidanUpper, "すぎる" | "あきる" | "そんじる")
                | (
                    IchidanLower,
                    "つづける"
                        | "はじめる"
                        | "おえる"
                        | "かける"
                        | "そびれる"
                        | "そこねる"
                        | "かねる"
                        | "おくれる"
                        | "わすれる"
                        | "あぐねる"
                        | "つける"
                        | "なれる"
                        | "える"
                )
        );
        if productive
            || preceding_renyou.is_some_and(|first| registered_compound(first, class, lemma))
        {
            Self::Renyou
        } else {
            ordinary
        }
    }
}

// NINJAL Compound Verb Lexicon (CC BY 4.0), reduced to regular reading pairs.
// See docs/examples.md for the source and generation procedure.
const COMPOUND_PAIRS: &str = include_str!("compound_pairs.tsv");

fn listed_compound(first: &str, second: &str) -> bool {
    use core::cmp::Ordering;
    let mut rows = COMPOUND_PAIRS;
    while !rows.is_empty() {
        let middle = rows.len() / 2;
        let bytes = rows.as_bytes();
        let start = bytes[..middle]
            .iter()
            .rposition(|&b| b == b'\n')
            .map_or(0, |i| i + 1);
        let end = bytes[middle..]
            .iter()
            .position(|&b| b == b'\n')
            .map_or(rows.len(), |i| middle + i);
        let row = rows[start..end]
            .split_once('\t')
            .expect("generated compound pair");
        match (first, second).cmp(&row) {
            Ordering::Equal => return true,
            Ordering::Less => rows = &rows[..start],
            Ordering::Greater => rows = rows.get(end + 1..).unwrap_or_default(),
        }
    }
    false
}

fn registered_compound(first: &str, class: VerbClass, lemma: &str) -> bool {
    if listed_compound(first, lemma)
        // The lexicon's grammatical notes also attest 鳴きしきる.
        || (first, class, lemma) == ("なき", VerbClass::GodanR, "しきる")
    {
        return true;
    }
    let Some((conjugation, stem)) = Conjugation::for_lemma(class, lemma) else {
        return false;
    };
    // The spelling of a registered compound is the first verb's continuative
    // followed by the second verb's stem, with the latter's inflection class.
    crate::tables::VERB_MAP.iter().any(|&(_, entry)| {
        let [registered, row] = entry else {
            return false;
        };
        registered.starts_with(first)
            && Conjugation::from_row(row).is_some_and(|compound| {
                compound == conjugation
                    && compound
                        .registered_prefix(registered)
                        .and_then(|prefix| prefix.strip_prefix(first))
                        == Some(stem)
            })
    })
}

/// A one-stroke phonetic reading may be interpreted as a verb for a licensed
/// compound. Its ordinary analysis remains phonetic outside that context.
pub fn phonetic_compound_verb(raw: &str, reading: &str) -> Option<VerbClass> {
    let stroke = Stroke::parse(raw).ok()?;
    if stroke.star
        || stroke.hash
        || !stroke.hyphen
        || !stroke.left.particle.is_empty()
        || !stroke.right.particle.is_empty()
        || !stroke.right.consonant.is_empty()
        || stroke.right.vowel != "U"
    {
        return None;
    }
    Some(match reading {
        "とう" | "こう" => VerbClass::GodanWUonbin,
        "あう" | "いう" | "おう" | "かう" | "くう" | "すう" | "そう" | "ぬう" | "はう" | "まう"
        | "ゆう" | "よう" => VerbClass::GodanW,
        _ => return None,
    })
}

impl Pending {
    fn attach(
        self,
        raw: &str,
        verb: Verb,
        incoming: Word,
        (form, suffix): (usize, &str),
        suffix_only: bool,
        phonetic: bool,
    ) -> Option<(chain::Edit, Rewrite)> {
        use VerbClass::*;
        let before = &self.text()[self.active_start..];
        let active = match self.head {
            Head::Verb(v)
            | Head::PhoneticVerb(v)
            | Head::Passive { derived: v, .. }
            | Head::Renyou(Some(v)) => Some(v),
            _ => None,
        };
        // A lexical continuative is an explicit spelling, even before する.
        // Keep auxiliary stems and the linking し in 〜たりし editable.
        let suru = (verb.class, verb.lemma.as_str()) == (Suru, "する");
        let keep_renyou = match self.head {
            Head::Renyou(Some(v)) => {
                v.layer == Layer::Lexical && (v.class, v.lemma.as_str()) != (Suru, "する")
            }
            // Explicit 〜く starts a new する predicate. Derived 〜たく
            // and negative 〜なく still take their own adjective endings.
            Head::Adjective(_) => suru && self.root && before.ends_with('く'),
            _ => false,
        };
        if !keep_renyou && suru {
            return Some((
                self.attach_form(form, suffix)?,
                Rewrite::Inflect { form: form as u8 },
            ));
        }
        let first = active.and_then(|verb| verb.inflect(4, ""));
        let connection = if keep_renyou && !phonetic {
            if ime::is_independent_predicate(raw, verb.class, verb.lemma.as_str()) {
                return None;
            }
            Connection::Renyou
        } else {
            Connection::for_verb(
                raw,
                verb.class,
                verb.lemma.as_str(),
                first.as_ref().map(Word::as_str),
                matches!(
                    self.head,
                    Head::Te | Head::VerbTe(_) | Head::AdjectiveTe(_) | Head::ProgressiveTe(_)
                ),
            )
        };
        if (phonetic || matches!(self.head, Head::PhoneticVerb(_)))
            && connection != Connection::Renyou
        {
            return None;
        }
        if suffix_only
            && matches!(connection, Connection::Te)
            && !matches!(verb.class, Suru | SuruSa)
            && let Some(stem) = self.replaceable_stem()
        {
            let text = word(&[stem, incoming.as_str()])?;
            let verb = Verb {
                layer: Layer::Lexical,
                class: verb.class,
                lemma: word(&[stem, verb.lemma.as_str()])?,
            };
            return Some((
                (
                    text,
                    head(Some(verb), form, suffix, text),
                    0,
                    matches!((form, suffix), (4 | 5, "") | (3, "れる")),
                ),
                Rewrite::ReplaceEnding {
                    stem_bytes: self.active_start + stem.len(),
                },
            ));
        }
        let link = match (connection, self.head) {
            (
                Connection::Te | Connection::TeAuxiliary,
                Head::Te | Head::VerbTe(_) | Head::AdjectiveTe(_) | Head::ProgressiveTe(_),
            )
            | (Connection::Renyou, Head::Renyou(_) | Head::Adjective(_)) => word(&[before])?,
            (Connection::Te | Connection::TeAuxiliary, _) => active?.inflect(6, "て")?,
            (Connection::Renyou, _) => first?,
            (Connection::Honorific, Head::Verb(base))
                if self.root
                    && !matches!(base.class, Suru | Kuru | Aru)
                    && base.lemma.as_str().chars().count() > 1 =>
            {
                let stem = base.inflect(4, "")?;
                word(&["お", stem.as_str(), "に"])?
            }
            (Connection::Honorific | Connection::Unknown, _) => return None,
        };
        let text = word(&[link.as_str(), incoming.as_str()])?;
        let rewrite = Rewrite::Connect {
            connection,
            split: self.active_start + link.as_str().len(),
        };
        if matches!(connection, Connection::TeAuxiliary) {
            let combined = Verb {
                layer: if verb.lemma.as_str() == "いる" {
                    Layer::Progressive(Progression::Contractible)
                } else {
                    Layer::Lexical
                },
                class: verb.class,
                lemma: word(&[link.as_str(), verb.lemma.as_str()])?,
            };
            return Some((
                (text, head(Some(combined), form, suffix, text), 0, false),
                rewrite,
            ));
        }
        Some((
            (
                text,
                head(Some(verb), form, suffix, incoming),
                link.as_str().len(),
                !matches!(connection, Connection::Honorific)
                    && matches!((form, suffix), (4 | 5, "") | (3, "れる")),
            ),
            rewrite,
        ))
    }
}

/// The host decides when text is still editable. Unsupported input starts a
/// new unit. A recognized modifier that overflows the bounded rewrite buffer
/// returns `Error::Capacity` without emitting a standalone verb.
pub fn advance(
    raw: &str,
    mut state: State,
    rules: &RuleStore,
    previous: Option<&Pending>,
) -> Result<Update> {
    state.mode = Mode::Kana;
    state = state.with_pending_sokuon(false);
    let commands = previous.is_none_or(|pending| pending.uses_commands(raw));
    let analysis = ime::analyze(raw, state, commands, rules)?;
    advance_analyzed(raw, state, &analysis, previous)
}

/// Advance from the exact analysis used by the host, including its command
/// policy and rule overlays. The caller must pass the state before the stroke.
pub fn advance_analyzed(
    raw: &str,
    state: State,
    analysis: &ime::Analysis,
    previous: Option<&Pending>,
) -> Result<Update> {
    let mut update = Update {
        honorific: analysis.honorific_lookup().copied(),
        pending: None,
        replacement: None,
    };
    if analysis.translation.request != crate::Request::Output
        || analysis.translation.next.input_mode != state.input_mode
        || !analysis.translation.output.operations().is_empty()
    {
        return Ok(update);
    }
    let segments = analysis.segments();
    let Some(segment) = segments.last() else {
        return Ok(update);
    };
    let text = analysis.canonical_text.as_str();
    let reading = match segment.kind {
        SegmentKind::Copula => text.trim_end_matches(['?', '？']),
        _ if segment
            .verb
            .is_some_and(|v| v.class == Some(VerbClass::Desu)) =>
        {
            text.trim_end_matches('?')
        }
        SegmentKind::Particle => text.strip_suffix('、').unwrap_or(text),
        SegmentKind::Verb | SegmentKind::FixedKana
            if segment.verb.is_some()
                && analysis.translation.output.context == Context::QuestionPredicate =>
        {
            text.strip_suffix('?').unwrap_or(text)
        }
        _ => text,
    };
    if !reading.chars().all(|ch| matches!(ch, 'ぁ'..='ゖ')) {
        return Ok(update);
    }
    let Some(incoming) = word(&[text]) else {
        return Ok(update);
    };
    let ending_index = segments.len() - 1;
    if segment.end != text.len() {
        return Ok(update);
    }
    let adjective = analysis.adjective_ending(ending_index);
    let copula_start = if segment.kind == SegmentKind::Copula {
        Some(segment.start)
    } else {
        segment
            .verb
            .filter(|info| info.class == Some(VerbClass::Desu))
            .map(|info| segment.start + info.stem_bytes.unwrap_or(0))
    };
    let copula =
        copula_start.and_then(|start| Some((start, Copula::from_ending(text.get(start..)?)?)));
    if segments.len() != 1 && adjective.is_none() && copula_start.is_none() {
        return Ok(update);
    }
    let form = Stroke::parse(raw)
        .ok()
        .and_then(|s| stroke_ending(&s, state.input_mode));
    let phonetic = (segment.kind == SegmentKind::Sound && segments.len() == 1)
        .then(|| phonetic_compound_verb(raw, text))
        .flatten();
    let verb = segment
        .verb
        .and_then(|info| Verb::from_stroke(text, info))
        .or_else(|| {
            Some(Verb {
                layer: Layer::Lexical,
                class: phonetic?,
                lemma: incoming,
            })
        });
    let verb_form = form
        .filter(|(form, _)| {
            matches!(segment.kind, SegmentKind::Verb | SegmentKind::FixedKana)
                && segment.verb.is_some_and(|info| {
                    info.class != Some(VerbClass::Desu) && usize::from(info.form) == *form
                })
        })
        .or_else(|| phonetic.map(|_| (5, "")));
    let fixed_form = (segment.kind == SegmentKind::FixedKana)
        .then(|| fixed_tail_form(raw, text))
        .flatten();
    let mut active_start = 0;
    let mut root = false;
    let mut effective = incoming;
    let next = if let Some((start, copula)) = copula {
        active_start = start;
        Some(Head::Copula(copula))
    } else if let Some(start) = copula_start
        && let Some(frame) = Frame::parse(&text[start..])
    {
        // A stroke with its own noun (e.g. わけでしょう) starts a new
        // predicate. A bare ending can modify the previous editable one.
        active_start = start;
        let mut inner = Inner::Copula;
        if start == 0
            && let Some(prev) = previous
            && let Some(source) = frame.inner(prev)
        {
            effective = word(&[prev.text(), text]).ok_or(crate::Error::Capacity)?;
            active_start = prev.active_start;
            inner = source;
        }
        Some(Head::Frame(frame, inner))
    } else if let Some(form) = adjective {
        active_start = segment.start;
        root = matches!(
            form,
            AdjectiveEnding::Plain | AdjectiveEnding::Continuative | AdjectiveEnding::Te
        );
        adjective_head(form)
    } else if let Some(previous) = previous
        && let Some(((modified, next, offset, is_root), rewrite)) = if segment.kind
            == SegmentKind::Particle
            && matches!(
                previous.head,
                Head::Verb(_)
                    | Head::Passive { .. }
                    | Head::Adjective(_)
                    | Head::Modal(..)
                    | Head::Negative(_)
                    | Head::Copula(_)
                    | Head::Polite(..)
                    | Head::PoliteAdjective(_)
                    | Head::Past(..)
            )
            && !(matches!(previous.head, Head::Adjective(_)) && previous.text().ends_with('く'))
        {
            particle_tail(
                &previous.text()[previous.active_start..],
                text,
                matches!(previous.head, Head::Copula(Copula::Plain)),
            )
            .map(|text| ((text, None, 0, false), Rewrite::Particle))
        } else if let Some((form, suffix)) = fixed_form {
            previous
                .attach_form(form, suffix)
                .map(|edit| (edit, Rewrite::Inflect { form: form as u8 }))
        } else {
            let suffix_only = segment.verb.is_some_and(|info| info.stem_bytes == Some(0));
            verb_form.and_then(|form| {
                previous.attach(raw, verb?, incoming, form, suffix_only, phonetic.is_some())
            })
        }
        && let Some(text) = word(&[&previous.text()[..previous.active_start], modified.as_str()])
    {
        let common_bytes = previous
            .text()
            .chars()
            .zip(text.as_str().chars())
            .take_while(|(a, b)| a == b)
            .map(|(a, _)| a.len_utf8())
            .sum();
        update.replacement = Some(Replacement {
            common_bytes,
            text,
            rewrite,
        });
        effective = text;
        active_start = previous.active_start + offset;
        root = is_root;
        next
    } else if previous.is_some()
        && (fixed_form.is_some()
            || verb.is_some_and(|v| v.lemma.as_str() == "する" && v.class == VerbClass::Suru)
                && verb_form.is_some())
    {
        // A grammatical rewrite must never degrade to a literal する when
        // the bounded history cannot hold its result.
        return Err(crate::Error::Capacity);
    } else if phonetic.is_some() {
        verb.map(Head::PhoneticVerb)
    } else if let Some((form, suffix)) = verb_form {
        root = matches!((form, suffix), (4 | 5, "") | (3, "れる"));
        head(verb, form, suffix, incoming)
    } else {
        None
    };
    update.pending = next.map(|head| Pending {
        text: effective,
        head,
        active_start,
        root,
    });
    Ok(update)
}

#[cfg(test)]
mod compound_tests {
    use super::{COMPOUND_PAIRS, listed_compound};

    #[test]
    fn indexed_compound_readings_match_the_generated_pairs() {
        let mut previous = None;
        for row in COMPOUND_PAIRS.lines() {
            let pair = row.split_once('\t').unwrap();
            assert!(previous.is_none_or(|before| before < pair), "{row}");
            assert!(listed_compound(pair.0, pair.1), "{row}");
            previous = Some(pair);
        }
        assert!(!listed_compound("あ", "あ"));
        assert!(!listed_compound("ん", "ん"));
        assert!(!listed_compound("たべ", "わびる"));
    }
}

#[cfg(test)]
mod registered_tests {
    extern crate std;
    use super::advance;
    use crate::{RuleStore, State, tables::VERB_MAP, translate};
    use std::format;

    #[test]
    fn every_registered_verb_preserves_explicit_continuatives() {
        let rules = RuleStore::default();
        let state = State::default();
        let verify = |first: &str, second: &str| {
            let t = translate(first, state, true).unwrap();
            let pending = advance(first, state, &rules, None).unwrap().pending;
            let update = advance(second, t.next, &rules, pending.as_ref()).unwrap();
            if let Some(edit) = update.replacement {
                let expected = translate(second, t.next, true).unwrap();
                assert_eq!(
                    edit.common_bytes,
                    t.output.text.as_str().len(),
                    "{first}/{second}"
                );
                assert_eq!(
                    edit.suffix(),
                    expected.output.text.as_str(),
                    "{first}/{second}"
                );
            }
        };
        for &(key, _) in VERB_MAP {
            let (left, right) = key.split_once('-').unwrap();
            let renyou = format!("{left}ntk-{right}*");
            verify(&renyou, "TNIA-*");
            verify(&renyou, "-k*");
            verify("TKIntk-KNU*", &format!("{key}*"));
        }
    }

    #[test]
    fn past_then_polite_preserves_the_ta_or_da_of_every_registered_verb() {
        let rules = RuleStore::default();
        let state = State::default();
        for &(stem, _) in VERB_MAP {
            let past = format!("{stem}t*");
            let first = advance(&past, state, &rules, None)
                .unwrap()
                .pending
                .unwrap();
            let next = translate(&past, state, true).unwrap().next;
            let direct = translate(&format!("{stem}tk*"), state, true).unwrap();
            for (polite, tail) in [("-k*", "ります"), ("-tk*", "りました")] {
                let edit = advance(polite, next, &rules, Some(&first))
                    .unwrap()
                    .replacement
                    .unwrap();
                let actual = format!("{}{}", &first.text()[..edit.common_bytes], edit.suffix());
                assert_eq!(actual, format!("{}{tail}", first.text()), "{past}/{polite}");
                assert_ne!(actual, direct.output.text.as_str(), "{past}/{polite}");
            }
        }
    }

    #[test]
    fn requests_invitations_and_contractions_match_direct_forms_for_every_verb() {
        let rules = RuleStore::default();
        let verify = |path: &[&str], expected: &str| {
            let mut state = State::default();
            let mut pending = None;
            for &stroke in path {
                pending = advance(stroke, state, &rules, pending.as_ref())
                    .unwrap()
                    .pending;
                state = translate(stroke, state, true).unwrap().next;
            }
            assert_eq!(pending.as_ref().unwrap().text(), expected, "{path:?}");
        };
        let reading = |stroke: &str| {
            translate(stroke, State::default(), true)
                .unwrap()
                .output
                .text
        };
        for &(stem, _) in VERB_MAP {
            let (left, right) = stem.split_once('-').unwrap();
            let start = format!("{stem}*");
            let negative = reading(&format!("{left}t-{right}nk*"));
            verify(&[&format!("{left}t-{right}k*"), "-n*"], negative.as_str());
            verify(&[&start, "-ntk*", "t-k*", "-n*"], negative.as_str());
            verify(
                &[&format!("{left}t-{right}tk*"), "-n*"],
                &format!("{}な", reading(&start).as_str()),
            );
            let suggestion = reading(&format!("{left}ntk-{right}k*"));
            for end in ["k", "ntk"] {
                verify(
                    &[&format!("{left}ntk-{right}{end}*"), "ntk-nk*"],
                    &format!("{}か?", suggestion.as_str()),
                );
            }
            let full = format!("{left}nk-{right}*");
            let short = format!("{left}nk-{right}n*");
            verify(&[&full, "nk-n*"], reading(&short).as_str());
            verify(&[&short, "nk-*"], reading(&full).as_str());
            let first = advance(&start, State::default(), &rules, None).unwrap();
            for inner in ["t-*", "n-*", "#n-*"] {
                let action =
                    advance(inner, State::default(), &rules, first.pending.as_ref()).unwrap();
                for outer in ["nt-t*", "nt-k*", "nt-nt*", "nt-nk*"] {
                    let expected =
                        advance(outer, State::default(), &rules, action.pending.as_ref()).unwrap();
                    verify(
                        &[&start, outer, inner],
                        expected.pending.as_ref().unwrap().text(),
                    );
                }
            }
            for key in ["", "n", "t", "k", "tk", "nt", "nk", "ntk"] {
                let full = format!("{left}n-{right}{key}*");
                assert_eq!(
                    reading(&format!("#{full}")).as_str(),
                    reading(&full).as_str()
                );
                if key != "n" {
                    verify(&[&start, &format!("#n-{key}*")], reading(&full).as_str());
                }
            }
        }
    }

    // Exercise every dictionary entry, including the verbs with irregular
    // sound changes. The one-stroke spelling bypasses the postfix code.
    #[test]
    fn dictionary_verbs_accept_all_verbal_postfixes() {
        let keys = ["", "n", "t", "k", "tk", "nt", "nk", "ntk"];
        let state = State::default();
        let rules = RuleStore::default();
        for &(stem, _) in VERB_MAP {
            let (left, right) = stem.split_once('-').unwrap();
            let start = format!("{stem}*");
            let base = advance(&start, state, &rules, None)
                .unwrap()
                .pending
                .unwrap();
            let next = translate(&start, state, true).unwrap().next;
            let mut count = 0;
            for hash in ["", "#"] {
                for a in keys {
                    for b in keys {
                        let postfix = format!("{hash}{a}-{b}*");
                        if matches!(
                            postfix.as_str(),
                            "#-*" | "#-t*" | "#-k*" | "#k-n*" | "#n-n*"
                        ) {
                            continue;
                        }
                        let single = format!("{hash}{left}{a}-{right}{b}*");
                        let direct = translate(&single, state, true).unwrap();
                        let expected = if stem == "SAU-" && a.is_empty() && b == "ntk" {
                            // The dedicated shortcut spells そして.
                            "そうして"
                        } else {
                            direct.output.text.as_str()
                        };
                        let update = advance(&postfix, next, &rules, Some(&base)).unwrap();
                        let edit = update
                            .replacement
                            .unwrap_or_else(|| panic!("{start}/{postfix}"));
                        let actual =
                            format!("{}{}", &base.text()[..edit.common_bytes], edit.suffix());
                        assert_eq!(actual, expected, "{start}/{postfix}");
                        count += 1;
                    }
                }
            }
            assert_eq!(count, 123);
        }
    }
}
