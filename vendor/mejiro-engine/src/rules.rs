use super::*;
use crate::conjugation::{Conjugation, stroke_ending, voiced_suffix};
use crate::ime::{self, SegmentKind as Kind, Trace, VerbClass as Class, VerbInfo};
fn particle_index(p: &str) -> usize {
    PARTICLE_KEY_LIST.iter().position(|s| *s == p).unwrap()
}
fn base_kana(consonant: &str, vowel: &str, particle: Option<&str>, fallback: &str) -> Result<Text> {
    let cv = small_key(&[consonant, vowel])?;
    let empty = cv.as_str().is_empty() || cv.as_str() == "STN";
    if empty {
        return Text::of(
            particle
                .map(|p| SECOND_SOUND_LIST[particle_index(p)])
                .unwrap_or(""),
        );
    }
    let current = if vowel.is_empty() { fallback } else { vowel };
    let minor_key = small_key(&[current, particle.unwrap_or("")])?;
    let minor = particle.and_then(|_| get(MINOR_DIPHTHONGS, minor_key.as_str()));
    if minor.is_none()
        && let Some(kana) = get(EXCEPTION_KANA, cv.as_str())
    {
        return join(&[
            kana,
            particle
                .map(|p| SECOND_SOUND_LIST[particle_index(p)])
                .unwrap_or(""),
        ]);
    }
    let (v, suffix, extra) = if let Some(row) = minor {
        (row[0], row[1], "")
    } else if let Some(row) = get(DIPHTHONGS, current) {
        (
            row[0],
            row[1],
            particle
                .map(|p| SECOND_SOUND_LIST[particle_index(p)])
                .unwrap_or(""),
        )
    } else {
        (
            value(VOWELS, current),
            "",
            particle
                .map(|p| SECOND_SOUND_LIST[particle_index(p)])
                .unwrap_or(""),
        )
    };
    let index = ["a", "i", "u", "e", "o", "ya", "yu", "yo"]
        .iter()
        .position(|x| *x == v)
        .ok_or(Error::InvalidStroke)?;
    let consonant = value(CONSONANTS, consonant);
    let row = get(KANA, consonant).ok_or(Error::InvalidStroke)?;
    join(&[row[index], suffix, extra])
}
fn choose_he(context: Context, right: &str) -> &'static str {
    let ka = if matches!(right, "k" | "nk") {
        matches!(
            context,
            Context::Nominalizable | Context::AttributiveNa | Context::IndefiniteNoun
        )
    } else {
        matches!(
            context,
            Context::Nominalizable
                | Context::QuestionPredicate
                | Context::Noun
                | Context::IndefiniteNoun
                | Context::QuestionParticle
        )
    };
    if ka { "か" } else { "へ" }
}
/// Resolve a pair of thumb groups on the unshifted particle layer.
pub fn particle(left: &str, right: &str, _context: Context) -> Result<Output> {
    thumb_output(left, right, false)
}

fn thumb_output(left: &str, right: &str, shifted: bool) -> Result<Output> {
    if !PARTICLE_KEY_LIST.contains(&left) || !PARTICLE_KEY_LIST.contains(&right) {
        return Err(Error::InvalidStroke);
    }
    let mut output = Output::new();
    output.context = Context::Incomplete;
    match (left, right, shifted) {
        ("", "n", false) => output.push_key(Key::Return)?,
        ("n", "", false) => output.push_key(Key::Space)?,
        ("n", "n", false) => output.push_key(Key::Tab)?,
        ("", "n", true) => output.push_key(Key::F6)?,
        ("n", "", true) => output.push_key(Key::F7)?,
        ("n", "n", true) => output.push_key(Key::F8)?,
        ("", "nt", true) => output.push_text("…")?,
        ("", "nk", true) => output.push_text("・")?,
        ("n", "nt", true) => output.push_text("〜")?,
        ("n", "nk", true) => output.push_text("ー")?,
        ("n", "ntk", true) => output.push_fixed_hiragana('っ')?,
        _ => {
            let text = PARTICLE_GRID[particle_index(left)][particle_index(right)];
            output.context = particle_context(text);
            output.push_text(text)?;
            if shifted && !text.is_empty() {
                output.push_text("、")?;
                output.context = Context::Incomplete;
            }
        }
    }
    Ok(output)
}

// Enter, Space, and Tab keep their nominal copulas even on the shifted layer.
fn attached_particle(left: &str, right: &str, shifted: bool) -> Result<Output> {
    let copula = matches!((left, right), ("", "n") | ("n", "") | ("n", "n"));
    thumb_output(left, right, shifted && !copula)
}

fn particle_context(text: &str) -> Context {
    if text == "な" {
        Context::AttributiveNa
    } else if QUESTION_PARTICLES.contains(&text) {
        Context::QuestionParticle
    } else {
        Context::Incomplete
    }
}
fn attached_context(left: &str, right: &str, p: &Output, base: Context) -> Context {
    if left.is_empty() && right.is_empty() {
        base
    } else if left == "n" && matches!(right, "" | "n") {
        Context::Nominalizable
    } else {
        p.context
    }
}
fn verb_context(left: &str, right: &str, desu: bool) -> Context {
    if desu {
        return if right == "k" {
            Context::QuestionPredicate
        } else if matches!(right, "" | "t") {
            Context::Nominalizable
        } else {
            Context::Incomplete
        };
    }
    if left == "ntk" && matches!(right, "k" | "nk" | "ntk") {
        return Context::QuestionPredicate;
    }
    if left == "t" && matches!(right, "k" | "tk" | "nt" | "nk") {
        return Context::Incomplete;
    }
    if matches!(left, "nt" | "tk" | "ntk") {
        let is_complete = NOMINALIZABLE_EXCEPTIONS
            .iter()
            .any(|key| key.split_once('-') == Some((left, right)));
        if is_complete {
            Context::Nominalizable
        } else {
            Context::Incomplete
        }
    } else if right != "ntk" {
        Context::Nominalizable
    } else {
        Context::Incomplete
    }
}
pub(crate) fn fixed_ending(key: &str, s: &Stroke<'_>) -> Option<FixedEnding> {
    if !s.hyphen || s.star || (s.hash && s.left.particle.is_empty() && s.right.particle.is_empty())
    {
        return None;
    }
    get(FIXED_ENDINGS, key).copied()
}

// The empty right-hand entry normally exposes the left abbreviation alone.
// Left-hand ST remains available as a prefix in longer compounds, and STIU-STN*
// belongs to the explicitly registered verb 類する.
pub(crate) fn builtin_general_pair(left: &str, right: &str) -> bool {
    right != "STN" || !matches!(left, "ST" | "STIU")
}

fn general_abbreviation(
    s: &Stroke<'_>,
    key: &str,
    rules: &RuleStore,
    trace: &mut Option<&mut Trace>,
) -> Result<Option<Output>> {
    let full = small_key(&[key, if s.star { "*" } else { "" }])?;
    let lk = small_key(&[s.left.consonant, s.left.vowel])?;
    let rk = small_key(&[s.right.consonant, s.right.vowel])?;
    let direct = rules.find(RuleKind::General, full.as_str());
    let ending = if direct.is_none() {
        fixed_ending(key, s)
    } else {
        None
    };
    if let Some(ending) = ending
        && let Some(base) = ending.adjective
        && s.left.particle.is_empty()
        && let Some(form) = ime::AdjectiveEnding::from_thumb(s.right.particle)
    {
        let stem = ending
            .reading
            .strip_suffix(base.suffix())
            .ok_or(Error::InvalidStroke)?;
        let mut output = Output::new();
        output.push_text(stem)?;
        output.push_text(form.suffix())?;
        if s.hash {
            output.push_text("、")?;
        }
        output.context = form.context();
        ime::mark_fixed_ending(
            trace,
            output.text.as_str().len(),
            output.context,
            Some(form),
        )?;
        return Ok(Some(output));
    }
    let builtin = if direct.is_none() {
        get(ABSTRACT_MAP, full.as_str()).copied().or_else(|| {
            if s.star {
                None
            } else {
                demonstrative_direct(s.left.consonant, s.left.vowel, rk.as_str())
            }
        })
    } else {
        None
    };
    let (word, head, context) = if let Some(entry) = direct.filter(|e| !e.hidden) {
        (
            Text::of(entry.value.as_str())?,
            entry.value.as_str(),
            Some(entry.context),
        )
    } else if let Some(ending) = ending {
        (
            Text::of(ending.reading)?,
            ending.reading,
            Some(ending.context),
        )
    } else if let Some(word) = builtin {
        (Text::of(word)?, word, None)
    } else if s.star {
        let left = rules.find(RuleKind::GeneralLeft, lk.as_str());
        let right = rules.find(RuleKind::GeneralRight, rk.as_str());
        let left_word = if let Some(e) = left {
            (!e.hidden).then_some(e.value.as_str())
        } else {
            get(ABSTRACT_MAP_LEFT, lk.as_str())
                .copied()
                .or_else(|| demonstrative_left(s.left.consonant, s.left.vowel))
        };
        let right_word = if let Some(e) = right {
            (!e.hidden).then_some(e.value.as_str())
        } else {
            get(ABSTRACT_MAP_RIGHT, rk.as_str()).copied()
        };
        if left.is_none() && right.is_none() && !builtin_general_pair(lk.as_str(), rk.as_str()) {
            // Retire ST-STN* rather than reinterpret it as unregistered らする.
            let retired = lk.as_str() == "ST"
                && !rules
                    .find(RuleKind::Verb, key)
                    .is_some_and(|entry| !entry.hidden);
            return Ok(retired.then(Output::new));
        }
        if let (Some(l), Some(r)) = (left_word, right_word) {
            let l = match (l, r) {
                ("なんの", "の") => "なんな",
                ("ほうの", "の") => "ほう",
                (_, "の" | "ふう") => demonstrative_before_nominal(l).unwrap_or(l),
                _ => l,
            };
            (
                join(&[l, r])?,
                r,
                if r == "の" {
                    Some(Context::Noun)
                } else if r.is_empty() {
                    Some(if ATTRIBUTIVE_NA_WORDS.contains(&l) {
                        Context::AttributiveNa
                    } else {
                        Context::Incomplete
                    })
                } else {
                    None
                },
            )
        } else {
            return Ok(None);
        }
    } else {
        return Ok(None);
    };
    // Empty composite abbreviations fall through in the Python reference too.
    if word.as_str().is_empty() {
        return Ok(None);
    }
    let context = context
        .filter(|c| *c != Context::Unknown)
        .unwrap_or_else(|| {
            if PLACE_WORDS.contains(&head) {
                Context::Place
            } else if INDEFINITE_WORDS.contains(&head) {
                Context::IndefiniteNoun
            } else if ATTRIBUTIVE_NA_WORDS.contains(&head) {
                Context::AttributiveNa
            } else if QUESTION_PARTICLES.contains(&head) {
                Context::QuestionParticle
            } else if matches!(head, "ただ" | "って" | "とか") {
                Context::Incomplete
            } else {
                Context::Noun
            }
        });
    let (left, right) = (s.left.particle, s.right.particle);
    // With a right-hand ending, n on the opposite hand selects だ.
    let (left, right) = if ending.is_some() && matches!((left, right), ("n", "") | ("", "n")) {
        (right, left)
    } else {
        (left, right)
    };
    let p = attached_particle(left, right, s.hash)?;
    // Alternate abbreviation readings depend on the resolved suffix.
    let suffix = p.text.as_str().trim_end_matches('、');
    let reading = if builtin.is_some() {
        match key {
            "N-" if suffix.starts_with(['の', 'で', 'か']) || !p.operations().is_empty() => {
                "なん"
            }
            "S-" if suffix == "も" => "すら",
            "STK-" if suffix.starts_with('を') => "さま",
            "TK-" if suffix == "な" => "ふう",
            "TKN-" if suffix == "も" => "べく",
            "TN-" if suffix == "が" => "だ",
            _ => word.as_str(),
        }
    } else {
        word.as_str()
    };
    let copula = !p.operations().is_empty();
    let nominalize = ending.is_some() && copula;
    let mut output = Output::new();
    output.context = if nominalize {
        Context::Nominalizable
    } else {
        attached_context(left, right, &p, context)
    };
    output.push_text(reading)?;
    if let Some(ending) = ending {
        ime::mark_fixed_ending(trace, reading.len(), context, ending.adjective)?;
    } else {
        ime::mark(
            trace,
            0,
            reading.len(),
            Kind::GeneralAbbreviation,
            context,
            None,
        )?;
    }
    if nominalize {
        push_predicate_segment(&mut output, trace, "の", Kind::Particle, Context::Noun)?;
    }
    let suffix_start = output.text.as_str().len();
    append_attached(&mut output, &p, s.hash)?;
    ime::mark(
        trace,
        suffix_start,
        output.text.as_str().len(),
        if p.fixed_hiragana_bytes != 0 {
            Kind::FixedKana
        } else if copula {
            Kind::Copula
        } else {
            Kind::Particle
        },
        if nominalize {
            output.context
        } else {
            p.context
        },
        None,
    )?;
    Ok(Some(output))
}

fn abbreviation_predicate(
    s: &Stroke<'_>,
    context: Context,
    rules: &RuleStore,
    trace: &mut Option<&mut Trace>,
) -> Result<Option<Output>> {
    let r = s.right;
    if !r.vowel.is_empty() {
        return Ok(None);
    }
    let (suffix, desu) = match r.consonant {
        "TN" => (value(DESU, r.particle), true),
        "SN" if !s.star => {
            let Some(suffix) = get(DA, r.particle).copied() else {
                return Ok(None);
            };
            (suffix, false)
        }
        _ => return Ok(None),
    };
    let l = s.left;
    let cv = small_key(&[l.consonant, l.vowel])?;
    let cv = cv.as_str();
    let mut output = Output::new();
    output.context = if desu {
        verb_context(l.particle, r.particle, true)
    } else if matches!(r.particle, "" | "t" | "n" | "nt") {
        Context::Nominalizable
    } else {
        Context::Incomplete
    };

    let explanatory_verb = match cv {
        "K" => Some(("K-", KAHEN_LIST[5], Class::Kuru, None)),
        "S" => Some(("S-", SAHEN_LIST[5], Class::Suru, Some(0))),
        _ => None,
    };
    if desu
        && !s.hash
        && !s.star
        && matches!(l.particle, "" | "n")
        && let Some((key, word, class, stem_bytes)) = explanatory_verb
        && rules.find(RuleKind::General, key).is_none()
    {
        output.push_text(word)?;
        ime::mark(
            trace,
            0,
            word.len(),
            Kind::Verb,
            Context::Unknown,
            Some(VerbInfo {
                class: Some(class),
                stem_bytes,
                form: 5,
            }),
        )?;
        let particle = if l.particle == "n" { "ん" } else { "の" };
        push_predicate_segment(
            &mut output,
            trace,
            particle,
            Kind::Particle,
            Context::Incomplete,
        )?;
    } else if !s.star && matches!((cv, l.particle), ("", "n") | ("N", "n") | ("NA", "n")) {
        let (prefix, kind) = match cv {
            "" => ("ん", Kind::Particle),
            "N" => ("なん", Kind::Particle),
            _ => ("なん", Kind::Sound),
        };
        push_predicate_segment(&mut output, trace, prefix, kind, Context::Incomplete)?;
    } else if cv.is_empty() {
        if !desu && !l.particle.is_empty() || desu && l.particle.is_empty() {
            return Ok(None);
        }
        if !l.particle.is_empty() {
            let prefix = if l.particle == "ntk" {
                choose_he(context, "")
            } else {
                L_PARTICLE[particle_index(l.particle)]
            };
            push_predicate_segment(&mut output, trace, prefix, Kind::Particle, context)?;
        }
    } else {
        if s.star && !l.particle.is_empty() {
            return Ok(None);
        }
        let (kind, key, builtin) = if s.star {
            (RuleKind::GeneralRight, Text::of(cv)?, ABSTRACT_MAP_RIGHT)
        } else {
            (RuleKind::General, small_key(&[cv, "-"])?, ABSTRACT_MAP)
        };
        let (word, lexical_context) = if let Some(entry) = rules.find(kind, key.as_str()) {
            if entry.hidden {
                return Ok(None);
            }
            (entry.value.as_str(), entry.context)
        } else if let Some(word) = get(builtin, key.as_str()).copied() {
            (word, Context::Noun)
        } else {
            return Ok(None);
        };
        let prefix = if s.star {
            ""
        } else {
            match l.particle {
                "t" | "nt" => "って",
                "k" | "nk" => "いう",
                "tk" | "ntk" => "っていう",
                _ => "",
            }
        };
        // だから introduces a clause on its own. After quoted speech the
        // preceding verb supplies the clause that the causal から follows.
        let (prefix, reading, kind, lexical_context) = match (prefix, word) {
            ("って", "だから") => ("っていう", "から", Kind::Particle, Context::Incomplete),
            ("いう" | "っていう", "だから") => {
                (prefix, "から", Kind::Particle, Context::Incomplete)
            }
            (_, "なに") => (prefix, "なん", Kind::GeneralAbbreviation, lexical_context),
            _ => (prefix, word, Kind::GeneralAbbreviation, lexical_context),
        };
        if !prefix.is_empty() {
            push_predicate_segment(
                &mut output,
                trace,
                prefix,
                Kind::Particle,
                Context::Incomplete,
            )?;
        }
        push_predicate_segment(&mut output, trace, reading, kind, lexical_context)?;
        if !s.star && l.particle.contains('n') {
            push_predicate_segment(
                &mut output,
                trace,
                "なん",
                Kind::Particle,
                Context::Incomplete,
            )?;
        }
    }
    let predicate_context = output.context;
    push_predicate_segment(&mut output, trace, suffix, Kind::Copula, predicate_context)?;
    Ok(Some(output))
}

fn push_predicate_segment(
    output: &mut Output,
    trace: &mut Option<&mut Trace>,
    text: &str,
    kind: Kind,
    context: Context,
) -> Result<()> {
    let start = output.text.as_str().len();
    output.push_text(text)?;
    ime::mark(
        trace,
        start,
        output.text.as_str().len(),
        kind,
        context,
        None,
    )
}
fn conjugate(
    row: &[(&str, &[&str])],
    consonant: &str,
    index: usize,
    suffix: &str,
    voiced: bool,
) -> Result<Text> {
    let forms = get(row, consonant).ok_or(Error::InvalidStroke)?;
    let (index, suffix) = match (voiced, index, suffix) {
        (false, 8, "ゃ") if forms.len() == 11 => (4, "りゃ"),
        (_, 10, "よ") if forms.len() == 11 => (4, "よ"),
        (_, 10, "よ") => (10, ""),
        (true, 9, "られる") => (9, "る"),
        (false, 9, "られる") if forms.len() == 11 => (4, "られる"),
        (false, 9, "られる") => (9, "る"),
        (false, 0, "される") if forms.len() == 11 => (2, "せられる"),
        _ => (index, suffix),
    };
    let base = match index {
        10 if forms.len() == 10 => forms.get(8),
        8 if voiced && suffix == "ゃ" => forms.get(4),
        _ => forms.get(index),
    }
    .copied()
    .ok_or(Error::InvalidStroke)?;
    if voiced
        && index == 6
        && matches!(consonant, "g" | "n" | "b" | "m")
        && let Some((voiced, rest)) = voiced_suffix(suffix)
    {
        return join(&[base, voiced, rest]);
    }
    join(&[base, suffix])
}
fn registered_verb(stem: &str, conjugation: Conjugation, i: usize, suffix: &str) -> Result<Text> {
    let prefix = conjugation
        .registered_prefix(stem)
        .ok_or(Error::InvalidStroke)?;
    conjugation.inflect(prefix, i, suffix)
}
fn observed_verb(
    text: Text,
    class: Option<Class>,
    stem: Option<usize>,
    i: usize,
    trace: &mut Option<&mut Trace>,
) -> Result<Text> {
    ime::mark(
        trace,
        0,
        text.as_str().len(),
        Kind::Verb,
        Context::Unknown,
        Some(VerbInfo {
            class,
            stem_bytes: stem,
            form: i as u8,
        }),
    )?;
    Ok(text)
}
fn observed_registered(
    stem: &str,
    row: &str,
    i: usize,
    suffix: &str,
    trace: &mut Option<&mut Trace>,
) -> Result<Text> {
    let conjugation = Conjugation::from_row(row).ok_or(Error::InvalidStroke)?;
    // Keep the existing bare honorific stroke as the imperative. A
    // continuative with an attachment (e.g. ながら) still uses form 4.
    let i = if i == 4 && suffix.is_empty() {
        conjugation.bare_continuative_stroke_form()
    } else {
        i
    };
    let text = registered_verb(stem, conjugation, i, suffix)?;
    let boundary = text.as_str().starts_with(stem).then_some(stem.len());
    observed_verb(text, Some(conjugation.class()), boundary, i, trace)
}
fn observed_builtin_verb(
    key: &str,
    entry: &[&str],
    i: usize,
    suffix: &str,
    trace: &mut Option<&mut Trace>,
) -> Result<Text> {
    if !matches!(key, "SAU-" | "TNAU-") {
        return observed_registered(entry[0], entry[1], i, suffix, trace);
    }
    let stem = if key == "SAU-" && suffix == "て" && i == 6 {
        "そ"
    } else {
        entry[0]
    };
    observed_fixed_suru(stem, i, suffix, trace)
}
fn observed_fixed_suru(
    stem: &str,
    i: usize,
    suffix: &str,
    trace: &mut Option<&mut Trace>,
) -> Result<Text> {
    let text = registered_verb(
        stem,
        Conjugation::from_row("sh").ok_or(Error::InvalidStroke)?,
        i,
        suffix,
    )?;
    ime::mark(
        trace,
        0,
        text.as_str().len(),
        Kind::FixedKana,
        Context::Unknown,
        Some(VerbInfo {
            class: Some(Class::Suru),
            stem_bytes: Some(stem.len()),
            form: i as u8,
        }),
    )?;
    Ok(text)
}
fn verb(
    s: &Stroke<'_>,
    key: &str,
    left: &str,
    left_syllable: &str,
    right: &str,
    rules: &RuleStore,
    trace: &mut Option<&mut Trace>,
) -> Result<Text> {
    let l = s.left.particle;
    let r = s.right.particle;
    let (i, suffix) = stroke_ending(s, InputMode::Both).ok_or(Error::InvalidStroke)?;
    let rc = value(CONSONANTS, s.right.consonant);
    let rc = if rc.is_empty() { "w" } else { rc };
    if s.star
        && let Some(entry) = rules.find(RuleKind::Verb, key)
    {
        if entry.hidden {
            return Ok(Text::new());
        }
        return observed_registered(entry.value.as_str(), entry.row.as_str(), i, suffix, trace);
    }
    if s.right.consonant == "TN" && s.right.vowel.is_empty() {
        return observed_verb(
            join(&[left_syllable, value(DESU, r)])?,
            Some(Class::Desu),
            Some(left_syllable.len()),
            i,
            trace,
        );
    }
    let special = match key {
        "I-K" => Some(("iku", Some("い".len()))),
        "A-ST" => Some(("aru", None)),
        "K-" => Some(("kh", None)),
        _ => None,
    };
    if let Some((row, boundary)) = special {
        let conjugation = Conjugation::from_row(row).ok_or(Error::InvalidStroke)?;
        return observed_verb(
            conjugation.inflect("", i, suffix)?,
            Some(conjugation.class()),
            boundary,
            i,
            trace,
        );
    }
    if left.is_empty() && l.is_empty() {
        if s.right.vowel == "I" && get(CONJUGATE_KAMI_MAP, rc).is_some() {
            return observed_verb(
                conjugate(CONJUGATE_KAMI_MAP, rc, i, suffix, false)?,
                Some(Class::IchidanUpper),
                Some(0),
                i,
                trace,
            );
        }
        if s.right.vowel == "IA" && get(CONJUGATE_SIMO_MAP, rc).is_some() {
            return observed_verb(
                conjugate(CONJUGATE_SIMO_MAP, rc, i, suffix, false)?,
                Some(Class::IchidanLower),
                Some(0),
                i,
                trace,
            );
        }
    }
    if s.right.vowel.is_empty()
        && !s.right.consonant.is_empty()
        && get(CONJUGATE_GODAN_MAP, rc).is_some()
    {
        let tail = conjugate(CONJUGATE_GODAN_MAP, rc, i, suffix, true)?;
        return observed_verb(
            join(&[left, tail.as_str()])?,
            Class::row(rc),
            Some(left.len()),
            i,
            trace,
        );
    }
    if !s.star {
        return Ok(Text::new());
    }
    if let Some((_, entry)) = VERB_MAP.iter().find(|(stroke, _)| *stroke == key) {
        return observed_builtin_verb(key, entry, i, suffix, trace);
    }
    if s.right.vowel == "IU" && s.right.consonant.is_empty() {
        let tail = conjugate(CONJUGATE_GODAN_MAP, "w", i, suffix, false)?;
        return observed_verb(
            join(&[left, "い", tail.as_str()])?,
            Some(Class::GodanW),
            Some(left.len() + "い".len()),
            i,
            trace,
        );
    }
    if right.is_empty() {
        if matches!(key, "KIAU-" | "SIAU-" | "TNIAU-") {
            return observed_fixed_suru(left, i, suffix, trace);
        }
        return observed_verb(
            registered_verb(
                left,
                Conjugation::from_row("sh").ok_or(Error::InvalidStroke)?,
                i,
                suffix,
            )?,
            Some(Class::Suru),
            Some(left.len()),
            i,
            trace,
        );
    }
    if s.right.vowel == "I" && get(CONJUGATE_KAMI_MAP, rc).is_some() {
        let tail = conjugate(CONJUGATE_KAMI_MAP, rc, i, suffix, false)?;
        return observed_verb(
            join(&[left, tail.as_str()])?,
            Some(Class::IchidanUpper),
            Some(left.len()),
            i,
            trace,
        );
    }
    if s.right.vowel == "IA" && get(CONJUGATE_SIMO_MAP, rc).is_some() {
        let tail = conjugate(CONJUGATE_SIMO_MAP, rc, i, suffix, false)?;
        return observed_verb(
            join(&[left, tail.as_str()])?,
            Some(Class::IchidanLower),
            Some(left.len()),
            i,
            trace,
        );
    }
    let stem = join(&[left, right])?;
    observed_registered(stem.as_str(), "r", i, suffix, trace)
}

/// A request is classified before expensive kana/verb work. Controls never
/// mutate vowels just because a dictionary was probed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    Output,
    Undo,
    Repeat,
    ToggleTyping,
    /// Legacy firmware request codes. The engine no longer emits these variants.
    ToggleRecording(u8),
    StopRecording,
    Replay(u8),
}
#[derive(Clone, Copy, Debug)]
pub struct Translation {
    pub output: Output,
    pub next: State,
    pub request: Request,
    pub dynamic_particle: bool,
}
fn control(raw: &str) -> Option<Request> {
    match raw {
        "-U" => Some(Request::Undo),
        "#-" | "#" => Some(Request::Repeat),
        "#-*" | "#*" => Some(Request::ToggleTyping),
        _ => None,
    }
}
fn command(raw: &str) -> Option<(&'static str, Key, Key)> {
    use Key::*;
    Some(match raw {
        "#-k*" => ("", SelectAlternateSystem, ImeOff),
        "#-t*" => ("", ImeOn, None),
        "#n-n*" | "#nn*" => ("", ShiftReturn, None),
        "#k-n*" | "#kn*" => ("", CtrlReturn, None),
        "-AU" => ("", Backspace, None),
        "-IU" => ("", Delete, None),
        "-A" => ("", Left, None),
        "-N" => ("", Down, None),
        "-K" => ("", Right, None),
        "-Y" => ("", Up, None),
        "-I" => ("", Home, None),
        "-T" => ("", End, None),
        "-An" => ("", ShiftLeft, None),
        "-Nn" => ("", ShiftDown, None),
        "-Kn" => ("", ShiftRight, None),
        "-Yn" => ("", ShiftUp, None),
        "-In" => ("", ShiftHome, None),
        "-Tn" => ("", ShiftEnd, None),
        "-YI" => ("（", None, None),
        "-TY" => ("）", None, None),
        "-SYI" => ("【", None, None),
        "-STY" => ("】", None, None),
        "-TYI" => ("（）", Left, None),
        "-STYI" => ("【】", Left, None),
        "-NA" => ("「", None, None),
        "-KN" => ("」", None, None),
        "-SNA" => ("『", None, None),
        "-SKN" => ("』", None, None),
        "-KNA" => ("「」", Left, None),
        "-SKNA" => ("『』", Left, None),
        "-NYIA" => ("〈", None, None),
        "-TKNY" => ("〉", None, None),
        "-SNYIA" => ("《", None, None),
        "-STKNY" => ("》", None, None),
        "-TKNYIA" => ("〈〉", Left, None),
        "-STKNYIA" => ("《》", Left, None),
        "-YA" => ("\"", None, None),
        "-SYA" => ("\"\"", Left, None),
        "-TK" => ("|", None, None),
        "-TKIA" => ("||", None, None),
        "-IA" => (":", None, None),
        "-NY" => ("・", None, None),
        "-SNY" => ("＊", None, None),
        "-KY" => ("※", None, None),
        "-KA" => ("…", None, None),
        "-SKA" => ("～", None, None),
        "-TNI" => ("↓", None, None),
        "-KYA" => ("↑", None, None),
        "-IAU" => ("←", None, None),
        "-STK" => ("→", None, None),
        _ => return core::option::Option::None,
    })
}

fn empty(h: Hand<'_>) -> bool {
    h.consonant.is_empty() && h.vowel.is_empty() && h.particle.is_empty()
}

fn input_mode_selector(s: &Stroke<'_>) -> Option<InputMode> {
    let full = |h: Hand<'_>| h.consonant == "STKN" && h.vowel == "YIAU" && h.particle == "ntk";
    if full(s.left) && full(s.right) && s.hash && s.star {
        Some(InputMode::Both)
    } else if full(s.left) && empty(s.right) && s.hash && !s.star {
        Some(InputMode::Left)
    } else if full(s.right) && empty(s.left) && s.star && !s.hash {
        Some(InputMode::Right)
    } else {
        None
    }
}

pub(crate) fn is_text_stroke(raw: &str) -> bool {
    control(raw).is_none()
        && command(raw).is_none()
        && Stroke::parse(raw).is_ok_and(|s| input_mode_selector(&s).is_none())
}

/// Translate a committed-state snapshot without changing it. Set
/// `include_commands=false` to compare the procedural Plover dictionary beneath
/// its higher-priority command dictionary.
pub fn translate(raw: &str, state: State, include_commands: bool) -> Result<Translation> {
    translate_with_rules(raw, state, include_commands, &RuleStore::new())
}

/// Preview using the same runtime dictionary overlay as a Session.
pub fn translate_with_rules(
    raw: &str,
    state: State,
    include_commands: bool,
    rules: &RuleStore,
) -> Result<Translation> {
    translate_observed(raw, state, include_commands, rules, None)
}
pub(crate) fn translate_observed(
    raw: &str,
    state: State,
    include_commands: bool,
    rules: &RuleStore,
    mut trace: Option<&mut Trace>,
) -> Result<Translation> {
    let s = Stroke::parse(raw)?;
    let mut next = state;
    let mut output = Output::new();
    if let Some(mode) = input_mode_selector(&s) {
        render::flush_pending(&mut output, &mut next)?;
        next.input_mode = mode;
        return Ok(Translation {
            output,
            next,
            request: Request::Output,
            dynamic_particle: false,
        });
    }
    let active = match state.input_mode {
        InputMode::Left if empty(s.right) && !s.star => Some(s.left),
        InputMode::Right if empty(s.left) && !s.hash => Some(s.right),
        _ => None,
    };
    if let Some(hand) = active {
        return one_hand(
            hand,
            if state.input_mode == InputMode::Left {
                s.hash
            } else {
                s.star
            },
            next,
            rules,
            trace,
        );
    }
    next.input_mode = InputMode::Both;
    if let Some(request) = control(raw) {
        if request == Request::ToggleTyping {
            render::flush_pending(&mut output, &mut next)?;
        }
        return Ok(Translation {
            output,
            next,
            request,
            dynamic_particle: false,
        });
    }
    if include_commands && let Some((text, k1, k2)) = command(raw) {
        // The pending small-tsu belongs to the preceding stroke, not to the
        // command's canonical spelling or its UTF-8 segment.
        if let Some(trace) = trace {
            trace.push(0, text.len(), Kind::CommandLiteral, Context::Unknown, None)?;
            trace.capture(&Text::of(text)?);
        }
        render::flush_pending(&mut output, &mut next)?;
        output.push_text(text)?;
        if k1 != Key::None {
            output.push_key(k1)?;
        }
        if k2 != Key::None {
            output.push_key(k2)?;
        }
        // Command dictionary entries bypass typing conversion and vowel updates.
        next.context = Context::Unknown;
        return Ok(Translation {
            output,
            next,
            request: Request::Output,
            dynamic_particle: false,
        });
    }
    let l = s.left;
    let r = s.right;
    // Explicitly reproduce the reference's vowel inheritance, without four
    // writes to a global. Its left syllable sees an explicit right vowel.
    let lv = if l.vowel.is_empty() {
        state.last_vowel()
    } else {
        l.vowel
    };
    let rv = if r.vowel.is_empty() { lv } else { r.vowel };
    let lsv = if l.vowel.is_empty() { rv } else { l.vowel };
    let rsv = if r.vowel.is_empty() { lsv } else { r.vowel };
    next = next.with_vowel(rsv)?;
    output = convert(
        &s,
        raw,
        state.context,
        [lv, rv, lsv, rsv],
        rules,
        &mut trace,
    )?;
    ime::capture(&mut trace, &output.text);
    let dynamic = s.dynamic_particle();
    // STN without a vowel represents no kana. When its extra sound is a
    // terminal small-tsu, emit it now; ordinary trailing small-tsu still
    // waits so the next consonant can be doubled in typing modes.
    let terminal_stn_tsu = output.text.as_str().ends_with('っ')
        && ((r.consonant == "STN" && r.vowel.is_empty() && r.particle == "tk")
            || (r.consonant.is_empty()
                && r.vowel.is_empty()
                && r.particle.is_empty()
                && l.consonant == "STN"
                && l.vowel.is_empty()
                && l.particle == "tk"));
    // Empty formatting preserves context; real output carries its explicit
    // classification, as Plover's confirmed formatting actions do.
    render(&mut output, &mut next)?;
    if terminal_stn_tsu {
        render::flush_pending(&mut output, &mut next)?;
    }
    if !output.is_empty() {
        next.context = output.context;
    }
    Ok(Translation {
        output,
        next,
        request: Request::Output,
        dynamic_particle: dynamic,
    })
}
/// Priority is explicit: user word → particle → general abbreviation → verb
/// → left kana with particle → ordinary syllables. Each successful branch
/// returns immediately; fallback kana/syllable work is performed only as needed.
fn convert(
    s: &Stroke<'_>,
    raw: &str,
    context: Context,
    vowels: [&str; 4],
    rules: &RuleStore,
    trace: &mut Option<&mut Trace>,
) -> Result<Output> {
    let [lv, rv, lsv, rsv] = vowels;
    let l = s.left;
    let r = s.right;
    let mut output = Output::new();
    if let Some(entry) = rules.find(RuleKind::User, raw) {
        if !entry.hidden {
            output.push_text(entry.value.as_str())?;
            ime::mark(
                trace,
                0,
                output.text.as_str().len(),
                Kind::UserLiteral,
                Context::Unknown,
                None,
            )?;
            return Ok(output);
        }
    } else if let Some(user) = get(USERS_MAP, raw) {
        output.push_text(user)?;
        ime::mark(
            trace,
            0,
            output.text.as_str().len(),
            Kind::UserLiteral,
            Context::Unknown,
            None,
        )?;
        return Ok(output);
    }
    let no_kana = l.consonant.is_empty()
        && l.vowel.is_empty()
        && r.consonant.is_empty()
        && r.vowel.is_empty();
    if no_kana && !s.star {
        let p = thumb_output(l.particle, r.particle, s.hash)?;
        if !p.is_empty() {
            ime::mark(
                trace,
                0,
                p.text.as_str().len(),
                if p.fixed_hiragana_bytes != 0 {
                    Kind::FixedKana
                } else if matches!(
                    p.text.as_str(),
                    "。" | "、" | "?" | "!" | "…" | "・" | "〜" | "ー"
                ) {
                    Kind::CommandLiteral
                } else {
                    Kind::Particle
                },
                p.context,
                None,
            )?;
            return Ok(p);
        }
    }
    let key = s.kana_key()?;
    if let Some(abbreviation) = general_abbreviation(s, key.as_str(), rules, trace)? {
        return Ok(abbreviation);
    }
    if let Some(predicate) = abbreviation_predicate(s, context, rules, trace)? {
        return Ok(predicate);
    }
    let lk = base_kana(l.consonant, l.vowel, None, lv)?;
    let rk = base_kana(r.consonant, r.vowel, None, rv)?;
    let desu = r.consonant == "TN" && r.vowel.is_empty();
    let left_syllable = if desu {
        base_kana(l.consonant, l.vowel, Some(l.particle), lsv)?
    } else {
        Text::new()
    };
    let word = verb(
        s,
        key.as_str(),
        lk.as_str(),
        left_syllable.as_str(),
        rk.as_str(),
        rules,
        trace,
    )?;
    if !word.as_str().is_empty() {
        output.text = word;
        output.context = verb_context(l.particle, r.particle, desu);
        return Ok(output);
    }
    if !lk.as_str().is_empty()
        && r.consonant.is_empty()
        && r.vowel.is_empty()
        && !(l.particle == "ntk" && r.particle == "n")
        && !r.particle.is_empty()
    {
        let p = attached_particle(l.particle, r.particle, s.hash)?;
        output.context = attached_context(l.particle, r.particle, &p, Context::Unknown);
        output.text = lk;
        ime::mark(
            trace,
            0,
            lk.as_str().len(),
            Kind::Sound,
            Context::Unknown,
            None,
        )?;
        append_attached(&mut output, &p, s.hash)?;
        ime::mark(
            trace,
            lk.as_str().len(),
            output.text.as_str().len(),
            if p.fixed_hiragana_bytes != 0 {
                Kind::FixedKana
            } else if p.operations().is_empty() {
                Kind::Particle
            } else {
                Kind::Copula
            },
            p.context,
            None,
        )?;
        return Ok(output);
    }
    let undefined_right = l.consonant.is_empty()
        && l.vowel.is_empty()
        && l.particle.is_empty()
        && !rk.as_str().is_empty()
        && r.particle.is_empty();
    if undefined_right {
        return Ok(output);
    }
    output.text = base_kana(l.consonant, l.vowel, Some(l.particle), lsv)?;
    let rs = base_kana(r.consonant, r.vowel, Some(r.particle), rsv)?;
    output.push_text(rs.as_str())?;
    if s.hash {
        let copy = output;
        output.append(&copy)?;
    }
    ime::mark(
        trace,
        0,
        output.text.as_str().len(),
        Kind::Sound,
        output.context,
        None,
    )?;
    Ok(output)
}

fn append_attached(out: &mut Output, p: &Output, with_comma: bool) -> Result<()> {
    if let [op] = p.operations() {
        let reading = match op.key {
            Key::Space => "である",
            Key::Return => "だ",
            Key::Tab => "だった",
            _ => return out.append(p),
        };
        out.push_text(reading)?;
        if with_comma {
            out.push_text("、")?;
        }
        Ok(())
    } else {
        out.append(p)
    }
}

/// One-hand rules share the ordinary phonetic and conjugation tables.
fn one_hand(
    h: Hand<'_>,
    star: bool,
    mut next: State,
    rules: &RuleStore,
    mut trace: Option<&mut Trace>,
) -> Result<Translation> {
    let mut output = Output::new();
    let cv = small_key(&[h.consonant, h.vowel])?;
    let p = h.particle;
    if star && p.is_empty() && h.consonant.is_empty() && matches!(h.vowel, "U" | "AU") {
        let request = if h.vowel == "U" {
            Request::Undo
        } else {
            render::flush_pending(&mut output, &mut next)?;
            output.push_key(Key::Backspace)?;
            next.context = Context::Unknown;
            Request::Output
        };
        return Ok(Translation {
            output,
            next,
            request,
            dynamic_particle: false,
        });
    }
    if cv.as_str().is_empty() && !star {
        match p {
            "n" => output.push_key(Key::Space)?,
            "ntk" => output.push_key(Key::Return)?,
            _ => output.push_text(match p {
                "t" => "、",
                "k" => "。",
                "tk" => "・",
                "nt" => "？",
                "nk" => "を",
                _ => "",
            })?,
        }
        output.context = Context::Incomplete;
        ime::mark(
            &mut trace,
            0,
            output.text.as_str().len(),
            if p == "nk" {
                Kind::Particle
            } else {
                Kind::CommandLiteral
            },
            output.context,
            None,
        )?;
    } else {
        if !h.vowel.is_empty() {
            next = next.with_vowel(h.vowel)?;
        }
        // Explicit irregular verbs take precedence over general abbreviations.
        let irregular = star && matches!(cv.as_str(), "" | "KU" | "TN");
        let general = if star && !irregular {
            if cv.as_str() == "ST" {
                Some(("から", Context::Incomplete))
            } else {
                // Right-hand vocabulary first, then left-hand vocabulary.
                let find = |kind, builtin: Option<&'static str>| {
                    if let Some(entry) = rules.find(kind, cv.as_str()) {
                        (!entry.hidden && !entry.value.as_str().is_empty())
                            .then_some((entry.value.as_str(), entry.context))
                    } else {
                        builtin
                            .filter(|s| !s.is_empty())
                            .map(|s| (s, Context::Noun))
                    }
                };
                find(
                    RuleKind::GeneralRight,
                    get(ABSTRACT_MAP_RIGHT, cv.as_str()).copied(),
                )
                .or_else(|| {
                    find(
                        RuleKind::GeneralLeft,
                        get(ABSTRACT_MAP_LEFT, cv.as_str())
                            .copied()
                            .filter(|_| cv.as_str() != "STIU")
                            .or_else(|| demonstrative_left(h.consonant, h.vowel)),
                    )
                })
            }
        } else {
            None
        };
        if let Some((word, context)) = general {
            output.push_text(word)?;
            ime::mark(
                &mut trace,
                0,
                word.len(),
                Kind::GeneralAbbreviation,
                context,
                None,
            )?;
            output.push_text(match p {
                "n" => "、",
                "t" => "に",
                "k" => "の",
                "tk" => "で",
                "nt" => "と",
                "nk" => "を",
                "ntk" => "は",
                _ => "",
            })?;
            ime::mark(
                &mut trace,
                word.len(),
                output.text.as_str().len(),
                if p == "n" {
                    Kind::CommandLiteral
                } else {
                    Kind::Particle
                },
                Context::Incomplete,
                None,
            )?;
            output.context = if p.is_empty() {
                context
            } else {
                Context::Incomplete
            };
        } else {
            let (i, suffix) = AUXILIARIES[particle_index(p)];
            let key = small_key(&[cv.as_str(), "-"])?;
            let registered = if star {
                rules.find(RuleKind::Verb, key.as_str())
            } else {
                None
            };
            let builtin = if star && registered.is_none() {
                VERB_MAP
                    .iter()
                    .find(|(k, _)| *k == key.as_str())
                    .map(|(_, v)| *v)
            } else {
                None
            };
            let consonant = value(CONSONANTS, h.consonant);
            let class;
            let mut stem_bytes = Some(0);
            if irregular {
                class = Some(match cv.as_str() {
                    "KU" => Class::Kuru,
                    "TN" => Class::Desu,
                    _ => Class::Suru,
                });
                stem_bytes = None;
                output.text = match cv.as_str() {
                    "KU" => join(&[KAHEN_LIST[i], suffix])?,
                    "TN" => Text::of(value(DESU, p))?,
                    _ => join(&[SAHEN_LIST[i], suffix])?,
                };
            } else if star
                && matches!(h.vowel, "I" | "IA")
                && get(
                    if h.vowel == "I" {
                        CONJUGATE_KAMI_MAP
                    } else {
                        CONJUGATE_SIMO_MAP
                    },
                    if consonant.is_empty() { "w" } else { consonant },
                )
                .is_some()
            {
                class = Some(if h.vowel == "I" {
                    Class::IchidanUpper
                } else {
                    Class::IchidanLower
                });
                output.text = conjugate(
                    if h.vowel == "I" {
                        CONJUGATE_KAMI_MAP
                    } else {
                        CONJUGATE_SIMO_MAP
                    },
                    if consonant.is_empty() { "w" } else { consonant },
                    i,
                    suffix,
                    false,
                )?;
            } else if let Some(entry) = registered.filter(|e| !e.hidden) {
                output.text = observed_registered(
                    entry.value.as_str(),
                    entry.row.as_str(),
                    i,
                    suffix,
                    &mut trace,
                )?;
                class = None;
            } else if let Some(entry) = builtin {
                output.text = observed_builtin_verb(key.as_str(), entry, i, suffix, &mut trace)?;
                class = None;
            } else if h.vowel.is_empty()
                && !h.consonant.is_empty()
                && get(CONJUGATE_GODAN_MAP, consonant).is_some()
            {
                class = Class::row(consonant);
                output.text = conjugate(CONJUGATE_GODAN_MAP, consonant, i, suffix, true)?;
            } else if star {
                // Unassigned abbreviation: no invented verb or phonetic output.
                return Err(Error::InvalidStroke);
            } else {
                output.text = base_kana(h.consonant, h.vowel, Some(p), next.last_vowel())?;
                output.context = Context::Unknown;
                ime::mark(
                    &mut trace,
                    0,
                    output.text.as_str().len(),
                    Kind::Sound,
                    output.context,
                    None,
                )?;
                return finish_one_hand(output, next, h, trace);
            }
            if class.is_some() {
                ime::mark(
                    &mut trace,
                    0,
                    output.text.as_str().len(),
                    Kind::Verb,
                    Context::Unknown,
                    Some(VerbInfo {
                        class,
                        stem_bytes,
                        form: i as u8,
                    }),
                )?;
            }
            output.context = verb_context("", p, cv.as_str() == "TN" && star);
        }
    }
    finish_one_hand(output, next, h, trace)
}

fn finish_one_hand(
    mut output: Output,
    mut next: State,
    h: Hand<'_>,
    mut trace: Option<&mut Trace>,
) -> Result<Translation> {
    ime::capture(&mut trace, &output.text);
    let terminal = h.consonant == "STN" && h.vowel.is_empty() && h.particle == "tk";
    render(&mut output, &mut next)?;
    if terminal {
        render::flush_pending(&mut output, &mut next)?;
    }
    if !output.is_empty() {
        next.context = output.context;
    }
    Ok(Translation {
        output,
        next,
        request: Request::Output,
        dynamic_particle: false,
    })
}

#[cfg(test)]
mod verb_tests {
    use super::*;

    fn stroke_order(key: &str) -> Text {
        let s = Stroke::parse(key).unwrap();
        let lv = if s.left.vowel.is_empty() {
            "A"
        } else {
            s.left.vowel
        };
        let rv = if s.right.vowel.is_empty() {
            lv
        } else {
            s.right.vowel
        };
        let l = base_kana(s.left.consonant, s.left.vowel, None, lv).unwrap();
        let r = base_kana(s.right.consonant, s.right.vowel, None, rv).unwrap();
        join(&[l.as_str(), "-", r.as_str()]).unwrap()
    }

    #[test]
    fn two_hand_verbs_have_unique_conjugations() {
        extern crate std;
        let mut seen = std::collections::BTreeMap::new();
        for &(key, entry) in VERB_MAP {
            let (left, right) = key.split_once('-').unwrap();
            if left.is_empty() || right.is_empty() {
                continue;
            }
            let conjugation = Conjugation::from_row(entry[1]).unwrap();
            let lemma = registered_verb(entry[0], conjugation, 5, "").unwrap();
            let forms: std::vec::Vec<_> = (0..10)
                .map(|i| {
                    let form = registered_verb(entry[0], conjugation, i, "").unwrap();
                    std::string::String::from(form.as_str())
                })
                .collect();
            if let Some(previous) = seen.insert(forms, key) {
                panic!(
                    "duplicate two-hand verb conjugations {}: {previous} / {key}",
                    lemma.as_str()
                );
            }
        }
    }

    #[test]
    fn verbs_are_unique_in_stroke_kana_order_with_valid_rows() {
        for (index, &(key, entry)) in VERB_MAP.iter().enumerate() {
            assert_eq!(entry.len(), 2);
            assert!(!VERB_MAP[..index].iter().any(|(other, _)| *other == key));
            assert!(
                Conjugation::from_row(entry[1])
                    .and_then(|row| row.registered_prefix(entry[0]))
                    .is_some(),
                "invalid row: {key}"
            );
        }
        for pair in VERB_MAP.windows(2) {
            let a = stroke_order(pair[0].0);
            let b = stroke_order(pair[1].0);
            assert!(
                (a.as_str(), pair[0].0) < (b.as_str(), pair[1].0),
                "unsorted: {} / {}",
                pair[0].0,
                pair[1].0
            );
        }
    }
}
