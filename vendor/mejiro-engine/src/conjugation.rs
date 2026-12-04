//! Verb inflection shared by stroke translation and dictionary adapters.
pub use crate::tables::AUXILIARIES;
use crate::{Error, Result, Text, get, ime::VerbClass, tables::*};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Conjugation {
    class: VerbClass,
    row: &'static str,
    forms: &'static [&'static str],
}

impl Conjugation {
    /// Parse a row literally. In particular, `k` is ordinary k-row here.
    pub fn from_row(row: &str) -> Option<Self> {
        use VerbClass::*;
        let row = match row {
            "godan-k" => "k",
            "godan-r" => "r",
            _ => row,
        };
        let (class, row, forms) = match row {
            "iku" => (Iku, "iku", IKU_LIST),
            "aru" => (Aru, "aru", ARU_LIST),
            "kh" => (Kuru, "kh", KAHEN_LIST),
            "sh" => (Suru, "sh", SAHEN_LIST),
            "sh-sa" => (SuruSa, "sh-sa", SAHEN_LIST),
            "zh" => (Zuru, "zh", ZAHEN_LIST),
            "yuku" => (Yuku, "yuku", *get(CONJUGATE_GODAN_MAP, "k")?),
            "k-sokuon" => (GodanKSokuon, "k-sokuon", *get(CONJUGATE_GODAN_MAP, "k")?),
            "r-hon" => (GodanRHonorific, "r-hon", *get(CONJUGATE_GODAN_MAP, "r")?),
            "w-u" => (GodanWUonbin, "w-u", *get(CONJUGATE_GODAN_MAP, "w")?),
            "kureru" => (Kureru, "kureru", *get(CONJUGATE_SIMO_MAP, "r")?),
            _ => {
                let (table, rows, consonant, class) = if let Some(c) = row.strip_suffix('i') {
                    (CONJUGATE_KAMI_MAP, UPPER_ROWS, c, Some(IchidanUpper))
                } else if let Some(c) = row.strip_suffix('e') {
                    (CONJUGATE_SIMO_MAP, LOWER_ROWS, c, Some(IchidanLower))
                } else {
                    (CONJUGATE_GODAN_MAP, GODAN_ROWS, row, VerbClass::row(row))
                };
                let row = rows.iter().copied().find(|&s| s == row)?;
                (class?, row, *get(table, consonant)?)
            }
        };
        Some(Self { class, row, forms })
    }

    pub fn for_class(class: VerbClass, ichidan_vowel: Option<char>) -> Option<Self> {
        use VerbClass::*;
        Self::from_row(match class {
            GodanK => "k",
            GodanG => "g",
            GodanS => "s",
            GodanT => "t",
            GodanN => "n",
            GodanB => "b",
            GodanM => "m",
            GodanR => "r",
            GodanW => "w",
            GodanKSokuon => "k-sokuon",
            GodanRHonorific => "r-hon",
            GodanWUonbin => "w-u",
            Kureru => "kureru",
            Iku => "iku",
            Yuku => "yuku",
            Aru => "aru",
            Suru => "sh",
            SuruSa => "sh-sa",
            Zuru => "zh",
            Kuru => "kh",
            Desu => return None,
            IchidanUpper | IchidanLower => {
                let (kana, rows) = if class == IchidanUpper {
                    ("いきぎしじちぢにひびぴみり", UPPER_ROWS)
                } else {
                    ("えけげせぜてでねへべぺめれ", LOWER_ROWS)
                };
                let vowel = ichidan_vowel?;
                rows[kana.chars().position(|ch| ch == vowel)?]
            }
        })
    }

    pub fn for_lemma(class: VerbClass, lemma: &str) -> Option<(Self, &str)> {
        let vowel = lemma.strip_suffix('る').and_then(|s| s.chars().last());
        let conjugation = Self::for_class(class, vowel)?;
        let stem = lemma.strip_suffix(conjugation.dictionary_tail())?;
        if match class {
            VerbClass::Aru => !stem.is_empty(),
            VerbClass::Yuku => !stem.ends_with('ゆ'),
            VerbClass::Kureru => !stem.ends_with('く'),
            _ => false,
        } {
            return None;
        }
        Some((conjugation, stem))
    }

    /// Reconstruct the dictionary-form stem from Engine's emitted boundary.
    pub fn for_emitted(
        class: VerbClass,
        reading: &str,
        stem_bytes: Option<usize>,
        form: usize,
    ) -> Option<(Self, &str, &str)> {
        let boundary = stem_bytes.unwrap_or(0);
        let boundary = match class {
            VerbClass::Iku => boundary.checked_sub("い".len())?,
            VerbClass::Aru if !reading.get(boundary..)?.starts_with('あ') => {
                reading.get(..boundary)?.strip_suffix('あ')?.len()
            }
            _ => boundary,
        };
        let prefix = reading.get(..boundary)?;
        let emitted = reading.get(boundary..)?;
        let conjugation = Self::for_class(class, emitted.chars().next())?;
        let suffix = if form == 4 && class == VerbClass::GodanRHonorific {
            emitted.strip_prefix(['り', 'い'])?
        } else {
            emitted.strip_prefix(conjugation.base(form, "")?)?
        };
        let base = conjugation.base(form, suffix)?;
        if base.is_empty() || !emitted.starts_with(base) {
            return None;
        }
        Some((conjugation, prefix, emitted))
    }

    /// The spelling stored in the existing Rust/C overlay row field.
    pub fn registration_row(self) -> &'static str {
        match self.row {
            "k" => "godan-k",
            "r" => "godan-r",
            row => row,
        }
    }

    /// Interpret only the ambiguous legacy registration codes. Store the
    /// returned explicit code so generation and subsequent loads agree.
    pub(crate) fn from_legacy_row(stem: &str, row: &str) -> Option<Self> {
        Self::from_row(match row {
            "k" if stem.ends_with('い') => "iku",
            "r" if stem == "あ" => "aru",
            "r" if ["くださ", "ござ", "なさ", "いらっしゃ", "おっしゃ"]
                .iter()
                .any(|tail| stem.ends_with(tail)) =>
            {
                "r-hon"
            }
            _ => row,
        })
    }

    pub const fn class(self) -> VerbClass {
        self.class
    }

    pub fn dictionary_tail(self) -> &'static str {
        self.forms[5]
    }

    /// The overlay retains the existing stored stem spelling for Iku and Aru.
    pub(crate) fn registered_prefix(self, stem: &str) -> Option<&str> {
        let prefix = match self.class {
            VerbClass::Iku => stem.strip_suffix('い')?,
            VerbClass::Aru => stem.strip_prefix('あ').filter(|rest| rest.is_empty())?,
            VerbClass::Yuku if !stem.ends_with('ゆ') => return None,
            VerbClass::Kureru if !stem.ends_with('く') => return None,
            _ => stem,
        };
        Some(prefix)
    }

    fn base(self, form: usize, suffix: &str) -> Option<&'static str> {
        use VerbClass::*;
        let honorific_masu = matches!(suffix, "ます" | "ました" | "ません" | "ましょう");
        match (self.class, form) {
            (GodanRHonorific, 4) if honorific_masu => Some("い"),
            (GodanRHonorific, 10) => Some("い"),
            (GodanKSokuon, 6) => Some("っ"),
            (GodanWUonbin, 6) => Some("う"),
            (Kureru, 10) => Some("れ"),
            (SuruSa, 0) => Some("さ"),
            (SuruSa, 9) => Some("せ"),
            _ => self.forms.get(form).copied(),
        }
    }

    pub fn inflected_parts<'a>(
        self,
        prefix: &'a str,
        form: usize,
        suffix: &'a str,
    ) -> Option<[&'a str; 4]> {
        let base = self.base(form, suffix)?;
        if form == 6
            && matches!(
                self.class,
                VerbClass::GodanG | VerbClass::GodanN | VerbClass::GodanB | VerbClass::GodanM
            )
        {
            if let Some(rest) = suffix.strip_prefix('て') {
                return Some([prefix, base, "で", rest]);
            }
            if let Some(rest) = suffix.strip_prefix('た') {
                return Some([prefix, base, "だ", rest]);
            }
        }
        Some([prefix, base, "", suffix])
    }

    pub fn inflect<const N: usize>(
        self,
        prefix: &str,
        form: usize,
        suffix: &str,
    ) -> Result<Text<N>> {
        let mut text = Text::new();
        for part in self
            .inflected_parts(prefix, form, suffix)
            .ok_or(Error::InvalidStroke)?
        {
            text.push(part)?;
        }
        Ok(text)
    }
}

const GODAN_ROWS: &[&str] = &["b", "g", "k", "m", "n", "r", "s", "t", "w"];
const UPPER_ROWS: &[&str] = &[
    "wi", "ki", "gi", "si", "zi", "ti", "di", "ni", "hi", "bi", "pi", "mi", "ri",
];
const LOWER_ROWS: &[&str] = &[
    "we", "ke", "ge", "se", "ze", "te", "de", "ne", "he", "be", "pe", "me", "re",
];
const ZAHEN_LIST: &[&str] = &[
    "じ",
    "ぜ",
    "じさ",
    "じら",
    "じ",
    "ずる",
    "じ",
    "じよう",
    "ずれ",
    "じられ",
    "ぜよ",
];
