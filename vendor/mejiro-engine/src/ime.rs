//! Forward, pre-render analysis for IME adapters. Existing translation/FFI APIs
//! remain unchanged. Ranges are UTF-8 byte offsets into `canonical_text`.
//! User literals are surfaces, NOT inferred readings. General abbreviations
//! retain Engine context; adapters must not invent a part of speech from kana.
use crate::{Context, Error, Result, RuleStore, State, Text, Translation};

pub const SEGMENT_CAPACITY: usize = 16;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SegmentKind {
    Sound,
    Particle,
    GeneralAbbreviation,
    Verb,
    Copula,
    UserLiteral,
    CommandLiteral,
    FixedKana,
    Unknown,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VerbClass {
    GodanK,
    GodanG,
    GodanS,
    GodanT,
    GodanN,
    GodanB,
    GodanM,
    GodanR,
    GodanW,
    IchidanUpper,
    IchidanLower,
    Iku,
    Aru,
    Suru,
    Kuru,
    Desu,
    Yuku,
    GodanKSokuon,
    GodanRHonorific,
    GodanWUonbin,
    Kureru,
    SuruSa,
    Zuru,
}
impl VerbClass {
    pub fn from_name(name: &str) -> Option<Self> {
        use VerbClass::*;
        Some(match name {
            "GodanK" => GodanK,
            "GodanG" => GodanG,
            "GodanS" => GodanS,
            "GodanT" => GodanT,
            "GodanN" => GodanN,
            "GodanB" => GodanB,
            "GodanM" => GodanM,
            "GodanR" => GodanR,
            "GodanW" => GodanW,
            "IchidanUpper" => IchidanUpper,
            "IchidanLower" => IchidanLower,
            "Iku" => Iku,
            "Aru" => Aru,
            "Suru" => Suru,
            "Kuru" => Kuru,
            "Desu" => Desu,
            "Yuku" => Yuku,
            "GodanKSokuon" => GodanKSokuon,
            "GodanRHonorific" => GodanRHonorific,
            "GodanWUonbin" => GodanWUonbin,
            "Kureru" => Kureru,
            "SuruSa" => SuruSa,
            "Zuru" => Zuru,
            _ => return None,
        })
    }

    pub(crate) fn row(row: &str) -> Option<Self> {
        Some(match row {
            "k" => Self::GodanK,
            "g" => Self::GodanG,
            "s" => Self::GodanS,
            "t" => Self::GodanT,
            "n" => Self::GodanN,
            "b" => Self::GodanB,
            "m" => Self::GodanM,
            "r" => Self::GodanR,
            "w" => Self::GodanW,
            "sh" => Self::Suru,
            "kh" => Self::Kuru,
            r if r.ends_with('i') => Self::IchidanUpper,
            r if r.ends_with('e') => Self::IchidanLower,
            _ => return None,
        })
    }
}
/// Morphological form of an explicit i-adjective ending stroke.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdjectiveEnding {
    Plain,
    Continuative,
    Past,
    Negative,
    NegativePast,
    NegativeContinuative,
    Te,
    Conditional,
    Tara,
}

impl AdjectiveEnding {
    pub(crate) fn from_thumb(thumb: &str) -> Option<Self> {
        Some(match thumb {
            "t" => Self::Past,
            "n" => Self::Negative,
            "nt" => Self::NegativePast,
            "nk" => Self::NegativeContinuative,
            "ntk" => Self::Te,
            "k" => Self::Conditional,
            "tk" => Self::Tara,
            _ => return None,
        })
    }

    pub(crate) const fn suffix(self) -> &'static str {
        match self {
            Self::Plain => "い",
            Self::Continuative => "く",
            Self::Past => "かった",
            Self::Negative => "くない",
            Self::NegativePast => "くなかった",
            Self::NegativeContinuative => "くなく",
            Self::Te => "くて",
            Self::Conditional => "ければ",
            Self::Tara => "かったら",
        }
    }

    pub(crate) const fn context(self) -> Context {
        match self {
            Self::Plain | Self::Past | Self::Negative | Self::NegativePast => {
                Context::Nominalizable
            }
            _ => Context::Incomplete,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VerbInfo {
    pub class: Option<VerbClass>,
    /// Relative byte boundary between the actual emitted stem and inflection.
    /// None means an irregular stem cannot be aligned safely.
    pub stem_bytes: Option<usize>,
    /// Index into the Engine conjugation table; not a dictionary POS ID.
    pub form: u8,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Segment {
    pub start: usize,
    pub end: usize,
    pub kind: SegmentKind,
    pub context: Context,
    pub verb: Option<VerbInfo>,
}
const EMPTY: Segment = Segment {
    start: 0,
    end: 0,
    kind: SegmentKind::Unknown,
    context: Context::Unknown,
    verb: None,
};
#[derive(Clone, Debug)]
pub struct Analysis {
    pub translation: Translation,
    /// Text immediately before output encoding, including literal surfaces.
    /// Consult segment kinds before treating any part as a kana reading.
    pub canonical_text: Text,
    segments: [Segment; SEGMENT_CAPACITY],
    adjective_endings: [Option<AdjectiveEnding>; SEGMENT_CAPACITY],
    len: usize,
}
impl Analysis {
    /// This layout has no dedicated treatment strokes. Callers may query
    /// the dictionary explicitly with `HonorificLookup::new`.
    pub fn honorific_lookup(&self) -> Option<&crate::conjugation::HonorificLookup> {
        None
    }

    pub fn segments(&self) -> &[Segment] {
        &self.segments[..self.len]
    }

    /// Grammar of an explicit i-adjective ending at the given segment index.
    /// Attached particles and phonetic lookalikes have no adjective metadata.
    pub fn adjective_ending(&self, segment: usize) -> Option<AdjectiveEnding> {
        self.adjective_endings[..self.len]
            .get(segment)
            .copied()
            .flatten()
    }
}
#[derive(Default)]
pub(crate) struct Trace {
    text: Text,
    segments: [Segment; SEGMENT_CAPACITY],
    adjective_endings: [Option<AdjectiveEnding>; SEGMENT_CAPACITY],
    len: usize,
}
impl Default for Segment {
    fn default() -> Self {
        EMPTY
    }
}
impl Trace {
    pub(crate) fn push(
        &mut self,
        start: usize,
        end: usize,
        kind: SegmentKind,
        context: Context,
        verb: Option<VerbInfo>,
    ) -> Result<()> {
        if start == end {
            return Ok(());
        }
        if self.len == SEGMENT_CAPACITY {
            return Err(Error::Capacity);
        }
        self.segments[self.len] = Segment {
            start,
            end,
            kind,
            context,
            verb,
        };
        self.len += 1;
        Ok(())
    }
    pub(crate) fn capture(&mut self, text: &Text) {
        self.text = *text;
    }
}
pub(crate) fn mark(
    trace: &mut Option<&mut Trace>,
    start: usize,
    end: usize,
    kind: SegmentKind,
    context: Context,
    verb: Option<VerbInfo>,
) -> Result<()> {
    if let Some(t) = trace {
        t.push(start, end, kind, context, verb)?;
    }
    Ok(())
}
pub(crate) fn mark_fixed_ending(
    trace: &mut Option<&mut Trace>,
    end: usize,
    context: Context,
    adjective: Option<AdjectiveEnding>,
) -> Result<()> {
    if let Some(t) = trace {
        let index = t.len;
        t.push(0, end, SegmentKind::FixedKana, context, None)?;
        if t.len > index {
            t.adjective_endings[index] = adjective;
        }
    }
    Ok(())
}
pub(crate) fn capture(trace: &mut Option<&mut Trace>, text: &Text) {
    if let Some(t) = trace {
        t.capture(text);
    }
}
/// Whether the stroke spells the particle と and a form of する without
/// the registered stem of 賭する (TAU-SU*).
pub fn is_phonetic_to_suru(raw: &str) -> bool {
    crate::Stroke::parse(raw).is_ok_and(|stroke| {
        stroke.star && stroke.hyphen && stroke.kana_key().is_ok_and(|key| key.as_str() == "TAU-")
    })
}

/// A predicate whose own particle or demonstrative determines the connection
/// to the previous clause. The previous verb keeps the form the user entered.
pub(crate) fn is_independent_predicate(raw: &str, class: VerbClass, lemma: &str) -> bool {
    use VerbClass::*;
    if (class, lemma) == (Suru, "とする") {
        // The registered 賭する shares the reading but is a lexical verb.
        return is_phonetic_to_suru(raw);
    }
    matches!(
        (class, lemma),
        (
            Suru,
            "きがする"
                | "きにする"
                | "ことにする"
                | "ようにする"
                | "にする"
                | "にたいする"
                | "にかんする"
                | "こうする"
                | "そうする"
                | "どうする"
        ) | (
            GodanR,
            "きになる" | "きにいる" | "ことになる" | "ようになる" | "にあたる" | "にかかわる"
        ) | (IchidanUpper, "ことができる")
            | (
                IchidanLower,
                "きをつける" | "とされる" | "といえる" | "とかんがえる"
            )
            | (GodanW, "とおもう" | "まにあう")
    )
}

/// Same rules/state transition as `translate_with_rules`, plus information
/// emitted by the successful rule branches. Does not mutate a Session.
pub fn analyze(
    raw: &str,
    state: State,
    include_commands: bool,
    rules: &RuleStore,
) -> Result<Analysis> {
    let mut trace = Trace::default();
    let translation =
        crate::rules::translate_observed(raw, state, include_commands, rules, Some(&mut trace))?;
    let n = trace.text.as_str().len();
    let mut end = 0;
    for span in &trace.segments[..trace.len] {
        if span.start != end || span.end > n || !trace.text.as_str().is_char_boundary(span.end) {
            return Err(Error::InvalidState);
        }
        end = span.end;
    }
    if end != n {
        return Err(Error::InvalidState);
    }
    Ok(Analysis {
        translation,
        canonical_text: trace.text,
        segments: trace.segments,
        adjective_endings: trace.adjective_endings,
        len: trace.len,
    })
}
