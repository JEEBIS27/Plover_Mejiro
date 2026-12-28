//! Lexical constraints for verb dictionaries. All offsets are UTF-8 bytes.
//! Callers supply dictionary rows and keep ownership of readings and spellings.
use crate::{
    InputMode,
    conjugation::{AUXILIARIES, Conjugation, HASH_AUXILIARIES},
    ime::{self, VerbClass, VerbInfo},
};

/// The end of the written stem can differ from the generation boundary.
/// In 見た, for instance, the first kana of the inflection represents 見.
pub fn boundary(class: VerbClass, stem_bytes: Option<usize>, reading: &str) -> Option<usize> {
    use VerbClass::*;
    let next = |at| Some(at + reading.get(at..)?.chars().next()?.len_utf8());
    match class {
        IchidanUpper | IchidanLower | Kureru => {
            let n = stem_bytes?;
            Conjugation::for_class(class, reading.get(n..)?.chars().next())?;
            next(n)
        }
        Kuru => next(stem_bytes.unwrap_or(0)),
        Suru if stem_bytes.is_none() => next(0),
        Aru => {
            let n = stem_bytes.unwrap_or(0);
            if reading.get(n..)?.starts_with('あ') {
                Some(n + "あ".len())
            } else {
                reading.get(..n)?.strip_suffix('あ')?;
                Some(n)
            }
        }
        _ => stem_bytes.filter(|&n| reading.is_char_boundary(n)),
    }
}

/// Whether preceding sound strokes may supply a longer stem for this ending.
pub fn can_extend(class: VerbClass, stem_bytes: Option<usize>, mode: InputMode) -> bool {
    use VerbClass::*;
    if class == Desu {
        return false;
    }
    match stem_bytes {
        None => matches!(class, Kuru | Suru | Aru),
        Some(0) => true,
        Some(n) if class == Iku => n == "い".len(),
        Some(_) => mode == InputMode::Both && !matches!(class, Kuru | Suru | Aru | SuruSa | Zuru),
    }
}

/// A phonetic と + する must stay kana. Registered 賭する has its own stroke.
pub fn kana_to_suru(class: VerbClass, stem_bytes: Option<usize>, reading: &str, raw: &str) -> bool {
    class == VerbClass::Suru
        && stem_bytes == Some("と".len())
        && reading.starts_with('と')
        && ime::is_phonetic_to_suru(raw)
}

/// A verb's inflection and the reversible spelling changes it permits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Paradigm<'a> {
    form: u8,
    row: Conjugation,
    prefix: &'a str,
    emitted: &'a str,
    boundary: usize,
}

impl<'a> Paradigm<'a> {
    /// Recover a dictionary lookup from an analyzed stroke or a longer stem.
    pub fn from_emitted(info: VerbInfo, reading: &'a str) -> Option<Self> {
        let class = info.class?;
        let (row, prefix, emitted) =
            Conjugation::for_emitted(class, reading, info.stem_bytes, usize::from(info.form))?;
        Some(Self {
            form: info.form,
            row,
            prefix,
            emitted,
            boundary: boundary(class, info.stem_bytes, reading)?,
        })
    }

    /// Conjugation class of the source verb.
    pub fn class(self) -> VerbClass {
        self.row.class()
    }

    /// Byte offset of the okurigana in the emitted reading.
    pub fn boundary(self) -> usize {
        self.boundary
    }

    /// The two parts of the dictionary-form reading.
    pub fn lemma_parts(self) -> [&'a str; 2] {
        [self.prefix, self.row.dictionary_tail()]
    }

    /// Recover the learned dictionary spelling from the selected inflection.
    pub fn lemma_surface_parts(self, surface: &str) -> Option<[&str; 2]> {
        use VerbClass::*;
        if let Some(stem) = surface.strip_suffix(self.emitted) {
            return Some([stem, self.row.dictionary_tail()]);
        }
        if self.class() == Iku {
            return Some([
                surface.strip_suffix(self.emitted.strip_prefix('い')?)?,
                "く",
            ]);
        }
        if matches!(self.class(), IchidanUpper | IchidanLower | Kureru | Kuru) {
            let rest = self
                .emitted
                .get(self.emitted.chars().next()?.len_utf8()..)?;
            return Some([surface.strip_suffix(rest)?, "る"]);
        }
        None
    }

    /// Reapply a spelling to another form of the very same lexical verb.
    /// Reusing the stem with a new ending (話す → 放つ) starts a new lookup.
    pub fn reapply<const N: usize>(
        self,
        next: Paradigm<'_>,
        surface: &str,
    ) -> Option<crate::Text<N>> {
        if self.class() != next.class() || self.lemma_parts() != next.lemma_parts() {
            return None;
        }
        let join = |parts: [&str; 2]| {
            let mut out = crate::Text::<N>::new();
            for part in parts {
                out.push(part).ok()?;
            }
            Some(out)
        };
        let lemma = join(self.lemma_surface_parts(surface)?)?;
        join(next.surface_parts(lemma.as_str())?)
    }

    /// Preserve the selected written stem while inflecting its okurigana.
    pub fn surface_parts<'s>(self, lemma: &'s str) -> Option<[&'s str; 2]>
    where
        'a: 's,
    {
        use VerbClass::*;
        match self.class() {
            Kuru if lemma.ends_with("くる") => Some([lemma.strip_suffix("くる")?, self.emitted]),
            Iku => Some([lemma.strip_suffix('く')?, self.emitted.strip_prefix('い')?]),
            Suru if lemma.ends_with("する") => Some([lemma.strip_suffix("する")?, self.emitted]),
            // The potential of する is できる. 為きる is not a valid spelling.
            Suru if self.emitted.starts_with("でき") => None,
            IchidanUpper | IchidanLower | Kureru | Kuru | Aru | Suru => {
                let rest = self
                    .emitted
                    .get(self.emitted.chars().next()?.len_utf8()..)?;
                Some([lemma.strip_suffix('る')?, rest])
            }
            _ => Some([
                lemma.strip_suffix(self.row.dictionary_tail())?,
                self.emitted,
            ]),
        }
    }
}

/// A validated dictionary form and its generation boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Registration<'a> {
    row: Conjugation,
    prefix: &'a str,
    stem_bytes: usize,
    boundary: usize,
}

impl<'a> Registration<'a> {
    /// Reject a dictionary reading inconsistent with the specified class.
    pub fn new(class: VerbClass, reading: &'a str) -> Option<Self> {
        let (row, prefix) = Conjugation::for_lemma(class, reading)?;
        let stem_bytes = prefix.len()
            + if class == VerbClass::Iku {
                "い".len()
            } else {
                0
            };
        Some(Self {
            row,
            prefix,
            stem_bytes,
            boundary: boundary(class, Some(stem_bytes), reading)?,
        })
    }

    /// Byte offset of the okurigana in the dictionary form.
    pub fn boundary(self) -> usize {
        self.boundary
    }

    /// Enumerate both grids. The caller may deduplicate identical spellings.
    pub fn forms(self) -> impl Iterator<Item = ([&'a str; 4], VerbInfo)> {
        AUXILIARIES
            .iter()
            .chain(HASH_AUXILIARIES)
            .filter_map(move |&(form, suffix)| {
                // Match a registered stroke: 下さい alone, 下さりながら with an ending.
                let form = if form == 4 && suffix.is_empty() {
                    self.row.bare_continuative_stroke_form()
                } else {
                    form
                };
                Some((
                    self.row.inflected_parts(self.prefix, form, suffix)?,
                    VerbInfo {
                        class: Some(self.row.class()),
                        stem_bytes: Some(self.stem_bytes),
                        form: form.try_into().ok()?,
                    },
                ))
            })
    }
}

/// Whether a spelling represents one of the exceptional honorific R-row verbs.
pub fn honorific_lemma(reading: &str, surface: &str) -> bool {
    let forms: &[&str] = match reading {
        "くださる" => &["くださる", "下さる"],
        "なさる" => &["なさる", "為さる"],
        "ござる" => &["ござる", "御座る", "御坐る"],
        "おっしゃる" => &["おっしゃる", "仰る", "仰言る", "仰しゃる"],
        "いらっしゃる" => &["いらっしゃる", "入らっしゃる"],
        "らっしゃる" => &["らっしゃる"],
        _ => return false,
    };
    forms.contains(&surface)
}

fn giving_verb(reading: &str, surface: &str) -> bool {
    reading.ends_with("くれる")
        && ["くれる", "呉れる"]
            .iter()
            .any(|word| surface.ends_with(word))
}

/// Recover the exceptional subclasses omitted by older registrations.
/// Only use this for legacy input. An explicit modern class takes priority.
pub fn legacy_subclass(class: VerbClass, reading: &str, surface: &str) -> Option<VerbClass> {
    use VerbClass::*;
    match class {
        GodanR
            if ["くださる", "なさる", "いらっしゃる", "おっしゃる", "ござる"]
                .iter()
                .any(|word| reading.ends_with(word)) =>
        {
            Some(GodanRHonorific)
        }
        IchidanLower if giving_verb(reading, surface) => Some(Kureru),
        GodanK
            if reading.ends_with("ゆく")
                && ["ゆく", "行く", "往く", "逝く", "征く"]
                    .iter()
                    .any(|word| surface.ends_with(word)) =>
        {
            Some(Yuku)
        }
        _ => None,
    }
}

/// A dictionary may group the two ichidan classes under one label.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DictionaryClass {
    /// A specific class as reported by the dictionary.
    Known(VerbClass),
    /// No explicit distinction between upper and lower ichidan.
    Ichidan,
}

fn ichidan(vowel: char) -> Option<VerbClass> {
    [VerbClass::IchidanUpper, VerbClass::IchidanLower]
        .into_iter()
        .find(|&class| Conjugation::for_class(class, Some(vowel)).is_some())
}

impl DictionaryClass {
    /// Resolve lexical exceptions in a dictionary whose labels omit them.
    /// None means the label and spelling are insufficient to choose a class.
    pub fn resolve(self, reading: &str, surface: &str) -> Option<VerbClass> {
        use DictionaryClass::*;
        use VerbClass::*;
        Some(match self {
            Known(GodanK)
                if reading.ends_with("いく")
                    && (["行く", "往く", "逝く"]
                        .iter()
                        .any(|tail| surface.ends_with(tail))
                        || (matches!(reading, "いく" | "ていく" | "でいく")
                            && reading == surface)) =>
            {
                Iku
            }
            Known(GodanK) if matches!(reading, "てく" | "でく") && reading == surface => {
                GodanKSokuon
            }
            Known(GodanK)
                if ["いく", "ゆく", "てく", "でく"]
                    .iter()
                    .any(|tail| reading.ends_with(tail)) =>
            {
                return None;
            }
            Known(GodanR) if honorific_lemma(reading, surface) => GodanRHonorific,
            Known(GodanR) if reading == "ある" && matches!(surface, "ある" | "有る" | "在る") => {
                Aru
            }
            Known(GodanW)
                if [
                    ("とう", "問う"),
                    ("こう", "請う"),
                    ("こう", "乞う"),
                    ("こう", "恋う"),
                ]
                .iter()
                .any(|(kana, kanji)| reading.ends_with(kana) && surface.ends_with(kanji)) =>
            {
                GodanWUonbin
            }
            Known(Suru) if reading == "あいする" && surface == "愛する" => SuruSa,
            Ichidan if giving_verb(reading, surface) => Kureru,
            Ichidan => ichidan(reading.strip_suffix('る')?.chars().last()?)?,
            Known(class) => class,
        })
    }

    fn shared_w_row(self, selected: VerbClass, form: Option<u8>) -> bool {
        use VerbClass::*;
        form.is_some_and(|form| form != 6)
            && matches!(
                (self, selected),
                (Self::Known(GodanW), GodanWUonbin) | (Self::Known(GodanWUonbin), GodanW)
            )
    }

    /// Check a row already written in the requested form and return its
    /// proven class and okurigana boundary. Unknown classes stay unproven.
    pub fn evidence(
        self,
        selected: VerbClass,
        stem_bytes: Option<usize>,
        form: Option<u8>,
        reading: &str,
        surface: &str,
    ) -> Option<(VerbClass, Option<usize>)> {
        use DictionaryClass::*;
        use VerbClass::*;
        let class = match (self, selected) {
            (Known(GodanR), Aru) if reading.starts_with('あ') => Aru,
            (Known(GodanR), GodanRHonorific) if honorific_lemma(reading, surface) => {
                GodanRHonorific
            }
            (Known(Suru), SuruSa) => SuruSa,
            _ if self.shared_w_row(selected, form) => selected,
            (Ichidan | Known(Kureru), IchidanUpper | IchidanLower)
                if stem_bytes
                    .and_then(|n| reading.get(n..)?.chars().next())
                    .and_then(ichidan)
                    == Some(selected) =>
            {
                selected
            }
            (Known(class), _) => class,
            _ => return None,
        };
        let stem = (class == selected)
            .then(|| boundary(class, stem_bytes, reading))
            .flatten()
            .filter(|&n| reading.get(n..).is_some_and(|tail| surface.ends_with(tail)));
        Some((class, stem))
    }
}

/// Sound-change evidence that can distinguish homophonous K-row verbs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KOnbin {
    /// 書いた, 書いて.
    I,
    /// 行った, 行って.
    Sokuon,
}

impl KOnbin {
    /// The dictionary label and endings to look up as proof.
    pub fn evidence(self) -> (VerbClass, [&'static str; 3]) {
        match self {
            Self::I => (VerbClass::GodanK, ["い", "いた", "いて"]),
            Self::Sokuon => (VerbClass::Iku, ["っ", "った", "って"]),
        }
    }
}

impl Paradigm<'_> {
    /// Check a dictionary-form row against this stroke. Query attested
    /// spellings lazily, only for ambiguous K-row sound changes.
    ///
    /// # Errors
    /// Returns any error from the dictionary lookup.
    pub fn accepts_lemma<E>(
        self,
        dictionary: DictionaryClass,
        lemma: &str,
        surface: &str,
        mut attested: impl FnMut(KOnbin, &str, &str) -> Result<bool, E>,
    ) -> Result<bool, E> {
        use DictionaryClass::*;
        use VerbClass::*;
        let selected = self.class();
        if lemma.strip_prefix(self.prefix) != Some(self.row.dictionary_tail()) {
            return Ok(false);
        }
        Ok(match selected {
            Kureru => dictionary == Known(Kureru),
            IchidanUpper | IchidanLower => {
                matches!(dictionary, Ichidan | Known(Kureru)) || dictionary == Known(selected)
            }
            Aru => matches!(dictionary, Known(Aru | GodanR)),
            GodanRHonorific => {
                dictionary == Known(GodanRHonorific)
                    || (dictionary == Known(GodanR) && honorific_lemma(lemma, surface))
            }
            SuruSa => matches!(dictionary, Known(SuruSa | Suru)),
            _ if dictionary.shared_w_row(selected, Some(self.form)) => true,
            GodanK | Yuku | GodanKSokuon if matches!(dictionary, Known(GodanK | Iku)) => {
                let (Some(stem), Some(written)) =
                    (lemma.strip_suffix('く'), surface.strip_suffix('く'))
                else {
                    return Ok(dictionary == Known(selected));
                };
                let regular = dictionary == Known(GodanK);
                if selected == GodanKSokuon {
                    attested(KOnbin::Sokuon, stem, written)?
                } else if self.form == 6 && (!regular || attested(KOnbin::Sokuon, stem, written)?) {
                    attested(KOnbin::I, stem, written)?
                } else {
                    regular || !attested(KOnbin::Sokuon, stem, written)?
                }
            }
            _ => dictionary == Known(selected),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Text;
    use DictionaryClass::{Ichidan, Known};
    use VerbClass::*;

    fn join(parts: &[&str]) -> Text<128> {
        let mut text = Text::new();
        for part in parts {
            text.push(part).unwrap();
        }
        text
    }

    #[test]
    fn registered_spellings_preserve_written_stem_and_okurigana() {
        for (class, lemma, surface, reading, written, stem) in [
            (GodanM, "よむ", "読む", "よんだ", "読んだ", "よ"),
            (Iku, "いく", "行く", "いった", "行った", "い"),
            (
                IchidanLower,
                "かんがえる",
                "考える",
                "かんがえた",
                "考えた",
                "かんがえ",
            ),
            (IchidanUpper, "みる", "見る", "みない", "見ない", "み"),
            (
                Suru,
                "べんきょうする",
                "勉強する",
                "べんきょうした",
                "勉強した",
                "べんきょう",
            ),
            (
                Kuru,
                "もってくる",
                "持って来る",
                "もってこない",
                "持って来ない",
                "もってこ",
            ),
            (
                GodanRHonorific,
                "くださる",
                "下さる",
                "くださいます",
                "下さいます",
                "くださ",
            ),
        ] {
            let registration = Registration::new(class, lemma).unwrap();
            let (_, info) = registration
                .forms()
                .find(|(parts, _)| join(parts).as_str() == reading)
                .unwrap_or_else(|| panic!("{class:?} {reading}"));
            let p = Paradigm::from_emitted(info, reading).unwrap();
            assert_eq!(join(&p.lemma_parts()).as_str(), lemma);
            assert_eq!(&reading[..p.boundary()], stem);
            assert_eq!(join(&p.surface_parts(surface).unwrap()).as_str(), written);
            assert_eq!(
                join(&p.lemma_surface_parts(written).unwrap()).as_str(),
                surface
            );
        }
    }

    #[test]
    fn bare_honorific_stroke_preserves_the_imperative_form() {
        let registration = Registration::new(GodanRHonorific, "くださる").unwrap();
        for (reading, written, form) in [
            ("ください", "下さい", 10),
            ("くださりながら", "下さりながら", 4),
            ("くださいます", "下さいます", 4),
        ] {
            let (_, info) = registration
                .forms()
                .find(|(parts, _)| join(parts).as_str() == reading)
                .unwrap_or_else(|| panic!("missing {reading}"));
            assert_eq!(info.form, form);
            let p = Paradigm::from_emitted(info, reading).unwrap();
            assert_eq!(join(&p.surface_parts("下さる").unwrap()).as_str(), written);
        }
    }

    #[test]
    fn dictionary_evidence_uses_both_spelling_and_inflection() {
        assert_eq!(Known(GodanK).resolve("もっていく", "持って行く"), Some(Iku));
        assert_eq!(Known(GodanK).resolve("ぬいく", "ぬいく"), None);
        assert_eq!(Known(GodanW).resolve("こう", "請う"), Some(GodanWUonbin));
        assert_eq!(Known(GodanW).resolve("こう", "こう"), Some(GodanW));
        assert_eq!(Ichidan.resolve("くれる", "暮れる"), Some(IchidanLower));
        assert_eq!(Ichidan.resolve("くれる", "呉れる"), Some(Kureru));
        assert_eq!(
            Ichidan.evidence(IchidanUpper, Some(0), Some(6), "みた", "見た"),
            Some((IchidanUpper, Some(3)))
        );
        assert_eq!(
            Ichidan.evidence(IchidanLower, Some(0), Some(6), "みた", "見た"),
            None
        );
        assert_eq!(
            Ichidan.evidence(IchidanUpper, Some(1), Some(6), "みた", "見た"),
            None
        );
        assert_eq!(
            Known(GodanWUonbin).evidence(GodanW, Some(3), Some(5), "とう", "問う"),
            Some((GodanW, Some(3)))
        );
        assert_eq!(
            Known(GodanWUonbin).evidence(GodanW, Some(3), Some(6), "とった", "問った"),
            Some((GodanWUonbin, None))
        );
    }

    #[test]
    fn conflicting_k_row_class_requires_attested_spelling() {
        let info = VerbInfo {
            class: Some(GodanK),
            stem_bytes: Some(3),
            form: 6,
        };
        let p = Paradigm::from_emitted(info, "あいた").unwrap();
        assert_eq!(
            p.accepts_lemma(Known(GodanK), "かく", "書く", |_, _, _| Err("lookup")),
            Ok(false)
        );
        for expected in [false, true] {
            let agrees =
                p.accepts_lemma(Known(Iku), "あく", "空く", |onbin, reading, surface| {
                    assert_eq!((onbin, reading, surface), (KOnbin::I, "あ", "空"));
                    Ok::<_, ()>(expected)
                });
            assert_eq!(agrees, Ok(expected));
        }
        assert_eq!(
            p.accepts_lemma(Known(GodanK), "あく", "空く", |_, _, _| Err("lookup")),
            Err("lookup")
        );
    }
}
