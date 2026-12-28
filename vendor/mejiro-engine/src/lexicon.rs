//! Lexical identities for Engine general abbreviations. A kana reading or an
//! IPA noun CID alone is not a lexical identity (感じ and 漢字 share both).
//! Keep attested spellings explicit; unlisted readings retain POS constraints.
pub const GENERAL: &[(&str, &[&str])] = &[
    ("かんじ", &["感じ"]),
    ("かんがえ", &["考え"]),
    ("ことば", &["言葉", "言ば", "こと葉"]),
    ("こと", &["事"]),
    ("ころ", &["頃"]),
    ("わけ", &["訳"]),
    ("もの", &["物", "者"]),
    ("ものごと", &["物事"]),
    ("とき", &["時"]),
    ("ところ", &["所", "処"]),
    ("とこ", &["所", "処"]),
    ("ため", &["為"]),
    ("はなし", &["話", "話し"]),
    ("ひと", &["人"]),
    ("なに", &["何"]),
    ("なん", &["何"]),
    ("すべて", &["全て", "総て", "凡て"]),
    ("おもい", &["思い", "想い"]),
    ("ちがい", &["違い"]),
    ("しごと", &["仕事"]),
    ("きもち", &["気持ち", "気持"]),
    ("つもり", &["積もり"]),
    ("よう", &["様"]),
    ("ふう", &["風"]),
    ("ほう", &["方"]),
    ("さい", &["際"]),
    ("せい", &["所為"]),
    ("さま", &["様"]),
    ("ざま", &["様"]),
    ("てい", &["体", "態"]),
    ("ここ", &[]),
    ("そこ", &[]),
    ("あそこ", &[]),
    ("どこ", &[]),
    ("こちら", &[]),
    ("そちら", &[]),
    ("あちら", &[]),
    ("どちら", &[]),
    ("こっち", &[]),
    ("そっち", &[]),
    ("あっち", &[]),
    ("どっち", &[]),
    ("これ", &[]),
    ("それ", &[]),
    ("あれ", &[]),
    ("どれ", &[]),
    ("そう", &[]),
    ("こう", &[]),
    ("ああ", &[]),
    ("どう", &[]),
    ("すら", &[]),
    ("まで", &[]),
    ("から", &[]),
    ("だから", &[]),
    ("だけ", &[]),
    ("ただ", &[]),
    ("かん", &["感"]),
    ("ごと", &["事"]),
    ("もん", &[]),
    ("てき", &["的"]),
    ("ふうな", &["風な"]),
    ("ほうの", &["方の"]),
    ("ような", &["様な"]),
    ("の", &[]),
    ("なんなの", &[]),
    ("くらい", &[]),
    ("ぐらい", &[]),
    ("ほど", &["程"]),
    ("しか", &[]),
    ("ばかり", &[]),
    ("のみ", &[]),
    ("ずつ", &[]),
    ("こそ", &[]),
    ("など", &[]),
    ("なり", &[]),
    ("つつ", &[]),
    ("かつ", &[]),
    ("もう", &[]),
    ("だけど", &[]),
    ("はず", &["筈"]),
    ("まま", &["儘"]),
    ("べき", &[]),
    ("どき", &["時"]),
    ("ごろ", &["頃"]),
    ("どころ", &["所", "処"]),
    ("まえ", &["前"]),
    ("さき", &["先"]),
    ("たび", &["度"]),
    ("もと", &["元", "下", "基"]),
    ("ほか", &["他", "外"]),
    ("わり", &["割", "割り"]),
    ("がわ", &["側"]),
    ("かた", &["方"]),
    ("しだい", &["次第"]),
    ("きり", &[]),
    ("さえ", &[]),
    ("すえ", &["末"]),
    ("なんか", &[]),
    ("なんて", &[]),
    ("にて", &[]),
    ("やら", &[]),
    ("だの", &[]),
    ("たり", &[]),
    ("だって", &[]),
    ("より", &[]),
    ("ものの", &[]),
    ("けど", &[]),
    ("けれど", &[]),
    ("ついて", &[]),
    ("だろう", &[]),
    ("ながら", &[]),
    ("なら", &[]),
    ("ならば", &[]),
    ("みたい", &[]),
    ("らしい", &[]),
    ("っぽい", &[]),
    ("べく", &[]),
    ("うち", &["内"]),
    ("うえ", &["上"]),
    ("なか", &["中"]),
    ("あと", &["後", "跡"]),
    ("あいだ", &["間"]),
    ("あたり", &["辺り", "当たり"]),
    ("へん", &["辺"]),
    ("とおり", &["通り"]),
    ("どおり", &["通り"]),
    ("かわり", &["代わり", "替わり"]),
    ("おかげ", &["御蔭", "お陰"]),
    ("ぶん", &["分"]),
    ("べつ", &["別"]),
    ("かな", &[]),
    ("かしら", &[]),
    ("っけ", &[]),
    ("よね", &[]),
    ("じゃん", &[]),
    ("くせ", &["癖"]),
    ("そば", &["側", "傍"]),
    ("ついで", &["序で"]),
    ("しかし", &[]),
    ("ただし", &[]),
    ("そして", &[]),
    ("しかも", &[]),
    ("また", &[]),
    ("なお", &[]),
    ("つまり", &[]),
    ("すなわち", &[]),
    ("たとえば", &["例えば"]),
    ("さら", &[]),
    ("だ", &[]),
    ("って", &[]),
    ("とか", &[]),
    ("っていう", &[]),
];
/// Orthographic variants licensed by an explicit particle stroke.
pub fn particle_spelling(reading: &str) -> Option<&'static str> {
    Some(match reading {
        "にかんして" => "に関して",
        "にかんして、" => "に関して、",
        "にたいして" => "に対して",
        "にたいして、" => "に対して、",
        _ => return None,
    })
}

pub fn demonstrative(reading: &str) -> bool {
    matches!(
        reading,
        "ここ"
            | "そこ"
            | "あそこ"
            | "どこ"
            | "こちら"
            | "そちら"
            | "あちら"
            | "どちら"
            | "こっち"
            | "そっち"
            | "あっち"
            | "どっち"
            | "これ"
            | "それ"
            | "あれ"
            | "どれ"
            | "こう"
            | "そう"
            | "ああ"
            | "どう"
            | "この"
            | "その"
            | "あの"
            | "どの"
            | "こんな"
            | "そんな"
            | "あんな"
            | "どんな"
            | "こんなの"
            | "そんなの"
            | "あんなの"
            | "どんなの"
    ) || [
        "こういった",
        "そういった",
        "ああいった",
        "どういった",
        "このような",
        "そのような",
        "あのような",
        "どのような",
        "こういう",
        "そういう",
        "ああいう",
        "どういう",
        "こんなふう",
        "そんなふう",
        "あんなふう",
        "どんなふう",
    ]
    .iter()
    .any(|prefix| reading.starts_with(prefix))
}

fn spellings(reading: &str) -> Option<&'static [&'static str]> {
    GENERAL
        .iter()
        .find(|(kana, _)| *kana == reading)
        .map(|(_, forms)| *forms)
}
// Engine's starred left/right general abbreviations can add a kana prefix
// to the lexical head. Preserve that prefix instead of accepting arbitrary
// homophones for the resulting whole reading.
pub const PREFIXES: &[&str] = &[
    "ああいうふうな",
    "ああいうような",
    "こういうふうな",
    "こういうような",
    "そういうふうな",
    "そういうような",
    "どういうふうな",
    "どういうような",
    "あんなふうな",
    "こんなふうな",
    "そんなふうな",
    "どんなふうな",
    "ああいった",
    "こういった",
    "そういった",
    "どういった",
    "あのような",
    "このような",
    "そのような",
    "どのような",
    "いうふうな",
    "いうような",
    "っていう",
    "なんていう",
    "ああいう",
    "ああした",
    "こういう",
    "こうした",
    "そういう",
    "そうした",
    "どういう",
    "どうした",
    "あんな",
    "こんな",
    "そんな",
    "という",
    "どんな",
    "なんの",
    "ふうな",
    "ほうの",
    "ような",
    "あの",
    "って",
    "いう",
    "この",
    "その",
    "との",
    "どの",
    "な",
];
pub fn identity(reading: &str) -> Option<(&str, &'static [&'static str])> {
    if let Some(forms) = spellings(reading) {
        return Some(("", forms));
    }
    if PREFIXES.contains(&reading) {
        return Some(("", &[]));
    }
    PREFIXES.iter().find_map(|prefix| {
        reading
            .strip_prefix(prefix)
            .and_then(spellings)
            .map(|forms| (*prefix, forms))
    })
}
pub fn noun_context(context: &str, reading: &str) -> bool {
    // In an abbreviation + copula chord, Engine can report the preceding
    // context on the abbreviation. Registered noun spellings still apply.
    matches!(context, "noun" | "place" | "indefinite_noun")
        || identity(reading).is_some_and(|(_, forms)| !forms.is_empty())
}

pub fn kana_only(reading: &str) -> bool {
    identity(reading).is_some_and(|(_, forms)| forms.is_empty())
}

pub fn allows(reading: &str, surface: &str) -> bool {
    surface == reading
        || identity(reading).is_some_and(|(prefix, forms)| {
            surface
                .strip_prefix(prefix)
                .is_some_and(|head| forms.contains(&head))
        })
}
pub fn explicit_spelling(reading: &str, surface: &str) -> bool {
    surface != reading && identity(reading).is_some() && allows(reading, surface)
}

/// A dictionary row for a single explicitly constrained segment. Hosts
/// translate their own part-of-speech IDs before asking for a match.
#[derive(Clone, Copy, Debug)]
pub enum Spelling {
    Noun,
    Particle,
    Copula,
    Verb {
        class: crate::ime::VerbClass,
        okurigana: usize,
        nominal_stem: bool,
    },
    Other,
}

#[derive(Clone, Copy, Debug)]
pub enum Constraint<'a> {
    Abbreviation(&'a str),
    Particle,
    Copula,
    Verb {
        class: crate::ime::VerbClass,
        stem_bytes: Option<usize>,
        stroke: Option<&'a str>,
        honorific_stem: bool,
    },
}

impl Constraint<'_> {
    /// Check the lexical identity, conjugation class and kana that the
    /// candidate must preserve. A missing class never licenses substitution.
    pub fn accepts(self, reading: &str, surface: &str, spelling: Spelling) -> bool {
        match (self, spelling) {
            (Self::Abbreviation(context), _) => {
                noun_context(context, reading)
                    && (matches!(spelling, Spelling::Noun) || explicit_spelling(reading, surface))
                    && allows(reading, surface)
            }
            (Self::Particle, Spelling::Particle) => {
                reading == surface || particle_spelling(reading) == Some(surface)
            }
            (Self::Copula, Spelling::Copula) => reading == surface,
            (
                Self::Verb {
                    class,
                    stem_bytes,
                    stroke,
                    honorific_stem,
                },
                Spelling::Verb {
                    class: candidate,
                    okurigana,
                    nominal_stem,
                },
            ) => {
                class == candidate
                    && crate::lexical::boundary(class, stem_bytes, reading) == Some(okurigana)
                    && (surface == reading
                        || !stroke.is_some_and(|raw| {
                            crate::lexical::kana_to_suru(class, stem_bytes, reading, raw)
                        }))
                    && if nominal_stem {
                        honorific_stem
                    } else {
                        surface.ends_with(&reading[okurigana..])
                    }
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ime::VerbClass::*;

    #[test]
    fn explicit_identity_survives_dictionary_ambiguity() {
        let noun = Constraint::Abbreviation("noun");
        assert!(noun.accepts("このようなこと", "このような事", Spelling::Noun));
        assert!(noun.accepts("かんじ", "感じ", Spelling::Noun));
        assert!(!noun.accepts("かんじ", "漢字", Spelling::Noun));
        assert!(Constraint::Particle.accepts("にたいして", "に対して", Spelling::Particle));
        assert!(!Constraint::Particle.accepts("にたいして", "に体して", Spelling::Particle));
    }

    #[test]
    fn matching_reading_alone_cannot_substitute_a_different_inflection() {
        let verb = Constraint::Verb {
            class: Iku,
            stem_bytes: Some(3),
            stroke: Some("I-Kt"),
            honorific_stem: false,
        };
        let row = |class| Spelling::Verb {
            class,
            okurigana: 3,
            nominal_stem: false,
        };
        assert!(verb.accepts("いった", "行った", row(Iku)));
        assert!(!verb.accepts("いった", "言った", row(GodanW)));
        assert!(!verb.accepts("いった", "行た", row(Iku)));
    }
}
