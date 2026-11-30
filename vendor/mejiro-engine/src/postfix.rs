//! Allocation-free connection of consecutive Mejiro grammatical strokes.
use crate::{
    InputMode, Mode, Result, RuleStore, State, Stroke, Text,
    ime::{self, AdjectiveEnding, SegmentKind, VerbClass, VerbInfo},
    tables::*,
};

type Word = Text<128>;

#[derive(Clone, Copy, Debug)]
struct Verb {
    class: VerbClass,
    lemma: Word,
}
impl Verb {
    fn row(class: VerbClass, first: Option<char>) -> Option<&'static [&'static str]> {
        use VerbClass::*;
        let (table, key) = match class {
            GodanK => (CONJUGATE_GODAN_MAP, "k"),
            GodanG => (CONJUGATE_GODAN_MAP, "g"),
            GodanS => (CONJUGATE_GODAN_MAP, "s"),
            GodanT => (CONJUGATE_GODAN_MAP, "t"),
            GodanN => (CONJUGATE_GODAN_MAP, "n"),
            GodanB => (CONJUGATE_GODAN_MAP, "b"),
            GodanM => (CONJUGATE_GODAN_MAP, "m"),
            GodanR => (CONJUGATE_GODAN_MAP, "r"),
            GodanW => (CONJUGATE_GODAN_MAP, "w"),
            IchidanUpper | IchidanLower => {
                let (kana, table) = if class == IchidanUpper {
                    ("いきぎしじちぢにひびぴみり", CONJUGATE_KAMI_MAP)
                } else {
                    ("えけげせぜてでねへべぺめれ", CONJUGATE_SIMO_MAP)
                };
                let keys = [
                    "w", "k", "g", "s", "z", "t", "d", "n", "h", "b", "p", "m", "r",
                ];
                let first = first?;
                (table, keys[kana.chars().position(|c| c == first)?])
            }
            Iku => return Some(IKU_LIST),
            Aru => return Some(ARU_LIST),
            Kuru => return Some(KAHEN_LIST),
            Suru => return Some(SAHEN_LIST),
            Desu => return None,
        };
        crate::get(table, key).copied()
    }

    fn from_stroke(text: &str, info: VerbInfo) -> Option<Self> {
        use VerbClass::*;
        let class = info.class?;
        let mut boundary = info.stem_bytes.unwrap_or(0);
        if class == Iku || (class == Aru && !text.get(boundary..)?.starts_with('あ')) {
            boundary = boundary.checked_sub("い".len())?;
        }
        let tail = text.get(boundary..)?;
        let forms = Self::row(class, tail.chars().next())?;
        let base = *forms.get(usize::from(info.form))?;
        if !tail.starts_with(base)
            && !(info.form == 4
                && class == GodanR
                && honorific_r(&text[..boundary])
                && tail.starts_with('い'))
        {
            return None;
        }
        Some(Self {
            class,
            lemma: word(&[&text[..boundary], forms[5]])?,
        })
    }

    fn inflect(self, form: usize, suffix: &str) -> Option<Word> {
        use VerbClass::*;
        let lemma = self.lemma.as_str();
        let ichidan = matches!(self.class, IchidanUpper | IchidanLower);
        let first = if ichidan {
            lemma.strip_suffix('る')?.chars().last()
        } else {
            None
        };
        let row = Self::row(self.class, first)?;
        let stem = lemma.strip_suffix(row[5])?;
        let base = if form == 4 && self.class == GodanR && honorific_r(stem) {
            "い"
        } else {
            *row.get(form)?
        };
        let voiced = form == 6 && matches!(self.class, GodanG | GodanN | GodanB | GodanM);
        if voiced {
            if let Some(rest) = suffix.strip_prefix('て') {
                return word(&[stem, base, "で", rest]);
            }
            if let Some(rest) = suffix.strip_prefix('た') {
                return word(&[stem, base, "だ", rest]);
            }
        }
        word(&[stem, base, suffix])
    }
}

fn honorific_r(stem: &str) -> bool {
    ["くださ", "ござ", "なさ", "いらっしゃ", "おっしゃ"]
        .iter()
        .any(|tail| stem.ends_with(tail))
}

fn word(parts: &[&str]) -> Option<Word> {
    let mut result = Word::new();
    for part in parts {
        result.push(part).ok()?;
    }
    Some(result)
}

#[derive(Clone, Copy, Debug)]
enum Head {
    Verb(Verb),
    Passive { original: Verb, derived: Verb },
    Adjective,
    Te,
    Renyou,
}

fn head(verb: Option<Verb>, form: usize, suffix: &str, text: Word) -> Option<Head> {
    use VerbClass::*;
    if suffix.ends_with("ない") || matches!(suffix, "たい" | "やすい" | "にくい" | "てほしい")
    {
        return Some(Head::Adjective);
    }
    if suffix.ends_with('て') {
        return Some(Head::Te);
    }
    match (form, suffix) {
        (4, "") => Some(Head::Renyou),
        (5, "") => verb.map(Head::Verb),
        (3, "れる") => Some(Head::Passive {
            original: verb?,
            derived: Verb {
                class: IchidanLower,
                lemma: text,
            },
        }),
        (2, "せる") | (9, "る") => Some(Head::Verb(Verb {
            class: IchidanLower,
            lemma: text,
        })),
        (6, "ている") => Some(Head::Verb(Verb {
            class: IchidanUpper,
            lemma: text,
        })),
        (6, "てしまう") => Some(Head::Verb(Verb {
            class: GodanW,
            lemma: text,
        })),
        _ => None,
    }
}

/// A trailing grammatical unit known to be contiguous with the cursor.
/// Keep it alongside the host's history and discard it at editing boundaries.
#[derive(Clone, Copy, Debug)]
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
}

/// Compare the two kana tails at a UTF-8 boundary, leaving common text in place.
#[derive(Clone, Copy, Debug)]
pub struct Replacement {
    pub common_bytes: usize,
    text: Word,
}
impl Replacement {
    pub fn suffix(&self) -> &str {
        &self.text.as_str()[self.common_bytes..]
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Update {
    pub pending: Option<Pending>,
    pub replacement: Option<Replacement>,
}

fn ending(raw: &str, mode: InputMode) -> Option<(usize, &'static str)> {
    let s = Stroke::parse(raw).ok()?;
    let index = |p| PARTICLE_KEY_LIST.iter().position(|&v| v == p);
    let left = index(s.left.particle)?;
    let right = index(s.right.particle)?;
    let empty =
        |h: crate::Hand<'_>| h.consonant.is_empty() && h.vowel.is_empty() && h.particle.is_empty();
    let index = match mode {
        InputMode::Left if empty(s.right) && !s.star => left,
        InputMode::Right if empty(s.left) && !s.hash => right,
        _ => left * 8 + right,
    };
    AUXILIARIES.get(index).copied()
}

fn adjective(previous: &str, form: usize, suffix: &str) -> Option<Word> {
    let stem = previous.strip_suffix('い')?;
    let ending = match (form, suffix) {
        (0, "ない") => "くない",
        (0, "なかった") => "くなかった",
        (0, "なければ") => "くなければ",
        (0, "なく") => "くなく",
        (8, "ば") => "ければ",
        (6, "た") => "かった",
        (6, "て") => "くて",
        _ => return None,
    };
    word(&[stem, ending])
}

#[derive(Clone, Copy)]
enum Connection {
    Te,
    TeAuxiliary,
    Renyou,
    Honorific,
}
impl Connection {
    fn of(verb: Verb) -> Self {
        use VerbClass::*;
        match (verb.class, verb.lemma.as_str()) {
            (GodanR, "なる") => Self::Honorific,
            (Kuru, "くる")
            | (Iku, "いく")
            | (Aru, "ある")
            | (IchidanUpper, "いる" | "みる")
            | (IchidanLower, "あげる" | "くれる")
            | (GodanK, "おく" | "いただく")
            | (GodanW, "しまう" | "もらう")
            | (GodanR, "くださる") => Self::TeAuxiliary,
            (GodanS, "だす" | "なおす" | "とおす" | "こなす")
            | (GodanK, "ぬく")
            | (GodanR, "おわる" | "きる")
            | (GodanW, "あう" | "そこなう")
            | (IchidanUpper, "すぎる")
            | (IchidanLower, "つづける" | "はじめる" | "おえる" | "かける" | "そびれる") => {
                Self::Renyou
            }
            _ => Self::Te,
        }
    }
}

impl Pending {
    fn attach(
        self,
        verb: Verb,
        incoming: Word,
        form: usize,
        suffix: &str,
    ) -> Option<(Word, Option<Head>, usize, bool)> {
        use VerbClass::*;
        let before = &self.text()[self.active_start..];
        let active = match self.head {
            Head::Verb(v) | Head::Passive { derived: v, .. } => Some(v),
            _ => None,
        };
        if (verb.class, verb.lemma.as_str()) == (Suru, "する") {
            if (form, suffix) == (5, "") {
                return None;
            }
            let text = match self.head {
                Head::Adjective => adjective(before, form, suffix)?,
                Head::Passive { original, .. } if form == 2 => {
                    let causative = original.inflect(2, "せる")?;
                    word(&[
                        causative.as_str().strip_suffix('る')?,
                        "られ",
                        suffix.strip_prefix('せ')?,
                    ])?
                }
                _ => active?.inflect(form, suffix)?,
            };
            let next = head(active, form, suffix, text);
            return Some((text, next, 0, self.root && form == 3));
        }
        let connection = Connection::of(verb);
        let link = match (connection, self.head) {
            (Connection::Te | Connection::TeAuxiliary, Head::Te)
            | (Connection::Renyou, Head::Renyou) => word(&[before])?,
            (Connection::Te | Connection::TeAuxiliary, _) => active?.inflect(6, "て")?,
            (Connection::Renyou, _) => active?.inflect(4, "")?,
            (Connection::Honorific, Head::Verb(base))
                if self.root
                    && !matches!(base.class, Suru | Kuru | Aru)
                    && base.lemma.as_str().chars().count() > 1 =>
            {
                let stem = base.inflect(4, "")?;
                word(&["お", stem.as_str(), "に"])?
            }
            (Connection::Honorific, _) => return None,
        };
        let text = word(&[link.as_str(), incoming.as_str()])?;
        if matches!(connection, Connection::TeAuxiliary) {
            let combined = Verb {
                class: verb.class,
                lemma: word(&[link.as_str(), verb.lemma.as_str()])?,
            };
            return Some((text, head(Some(combined), form, suffix, text), 0, false));
        }
        Some((
            text,
            head(Some(verb), form, suffix, incoming),
            link.as_str().len(),
            !matches!(connection, Connection::Honorific)
                && matches!((form, suffix), (5, "") | (3, "れる")),
        ))
    }
}

/// The hosts decide when their text is still editable. Unsupported shapes and
/// words exceeding the bounded tail buffer are handled as ordinary input.
pub fn advance(
    raw: &str,
    mut state: State,
    rules: &RuleStore,
    previous: Option<&Pending>,
) -> Result<Update> {
    state.mode = Mode::Kana;
    state = state.with_pending_sokuon(false);
    let analysis = ime::analyze(raw, state, true, rules)?;
    let mut update = Update {
        pending: None,
        replacement: None,
    };
    if analysis.translation.request != crate::Request::Output
        || analysis.translation.next.input_mode != state.input_mode
        || !analysis.translation.output.operations().is_empty()
    {
        return Ok(update);
    }
    let [segment] = analysis.segments() else {
        return Ok(update);
    };
    let text = analysis.canonical_text.as_str();
    if !text.chars().all(|ch| matches!(ch, 'ぁ'..='ゖ')) {
        return Ok(update);
    }
    let Some(incoming) = word(&[text]) else {
        return Ok(update);
    };
    let adjective = analysis.adjective_ending(0) == Some(AdjectiveEnding::Plain);
    let form = ending(raw, state.input_mode);
    let verb = segment.verb.and_then(|info| Verb::from_stroke(text, info));
    let mut active_start = 0;
    let mut root = false;
    let mut effective = incoming;
    let next = if adjective {
        Some(Head::Adjective)
    } else if segment.kind == SegmentKind::Verb
        && let Some((form, suffix)) = form
        && segment.verb.is_some_and(|info| {
            info.class != Some(VerbClass::Desu) && usize::from(info.form) == form
        })
    {
        if let Some(previous) = previous
            && let Some((modified, next, offset, is_root)) =
                verb.and_then(|v| previous.attach(v, incoming, form, suffix))
            && let Some(text) =
                word(&[&previous.text()[..previous.active_start], modified.as_str()])
        {
            let common_bytes = previous
                .text()
                .chars()
                .zip(text.as_str().chars())
                .take_while(|(a, b)| a == b)
                .map(|(a, _)| a.len_utf8())
                .sum();
            update.replacement = Some(Replacement { common_bytes, text });
            effective = text;
            active_start = previous.active_start + offset;
            root = is_root;
            next
        } else {
            root = matches!((form, suffix), (5, "") | (3, "れる"));
            head(verb, form, suffix, incoming)
        }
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
