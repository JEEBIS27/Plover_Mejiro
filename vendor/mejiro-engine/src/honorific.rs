//! Lexical treatments and their source senses. Productive grammar lives in conjugation.
use crate::{Text, conjugation::Honorific, ime::VerbClass};

/// One distinct output with the source spellings and usage it applies to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HonorificCandidate {
    pub source_surfaces: &'static [&'static str],
    pub reading: &'static str,
    pub surface: &'static str,
    pub class: VerbClass,
    pub usage: &'static str,
    source_classes: &'static [VerbClass],
}

/// Source predicate and requested treatment for a dictionary lookup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HonorificLookup {
    pub treatment: Honorific,
    reading: Text<128>,
    pub source_class: Option<VerbClass>,
}

impl HonorificLookup {
    pub fn new(
        treatment: Honorific,
        reading: &str,
        source_class: Option<VerbClass>,
    ) -> Option<Self> {
        Some(Self {
            treatment,
            reading: Text::of(reading).ok()?,
            source_class,
        })
    }

    pub fn source_reading(&self) -> &str {
        self.reading.as_str()
    }

    /// Candidates are returned in descending default priority. The first
    /// result is the form used by the single-output path for the same source.
    /// Filtering by spelling preserves the relative order of the results.
    pub fn candidates<'a>(
        &'a self,
        selected_surface: Option<&'a str>,
    ) -> impl Iterator<Item = &'static HonorificCandidate> + 'a {
        candidates(
            self.treatment,
            self.source_reading(),
            self.source_class,
            selected_surface,
        )
    }
}

pub(crate) fn candidates(
    treatment: Honorific,
    reading: &str,
    source_class: Option<VerbClass>,
    selected_surface: Option<&str>,
) -> impl Iterator<Item = &'static HonorificCandidate> {
    let selected_surface = selected_surface.filter(|surface| *surface != reading);
    entries(treatment, reading).iter().filter(move |candidate| {
        (candidate.source_classes.is_empty()
            || source_class.is_none_or(|class| candidate.source_classes.contains(&class)))
            && selected_surface.is_none_or(|surface| candidate.source_surfaces.contains(&surface))
    })
}

/// Dictionary senses whose predicate has an event, object, or body part as
/// subject. Check the actual spelling because the same reading may be agentive.
pub(crate) fn restrict_regular_subject(reading: &str, selected_surface: Option<&str>) -> bool {
    matches!(
        (reading, selected_surface),
        ("あく", Some("空く" | "開く"))
            | ("あける", Some("明ける"))
            | ("きく", Some("効く"))
            | ("さける", Some("裂ける"))
            | ("にる", Some("似る" | "肖る"))
            | ("すむ", Some("済む"))
            | ("つく", Some("点く"))
            | ("とける", Some("溶ける"))
            | ("なくなる", Some("無くなる" | "失くなる"))
            | ("なる", Some("鳴る"))
            | ("はれる", Some("晴れる" | "腫れる"))
            | ("ふる", Some("降る"))
    )
}

fn entries(treatment: Honorific, reading: &str) -> &'static [HonorificCandidate] {
    use Honorific::{Courteous, Humble, Respectful};
    use VerbClass::*;

    macro_rules! entry {
        ($sources:expr, $classes:expr, $reading:expr, $surface:expr, $class:ident, $usage:expr) => {
            HonorificCandidate {
                source_surfaces: $sources,
                source_classes: $classes,
                reading: $reading,
                surface: $surface,
                class: $class,
                usage: $usage,
            }
        };
    }

    macro_rules! drinking_and_eating {
        ($sources:expr, $class:ident) => {
            &[
                entry!(
                    $sources,
                    &[$class],
                    "めしあがる",
                    "召し上がる",
                    GodanR,
                    "飲食"
                ),
                entry!(
                    $sources,
                    &[$class],
                    "おめしあがりになる",
                    "お召し上がりになる",
                    GodanR,
                    "飲食。慣用的な形"
                ),
                entry!(
                    $sources,
                    &[$class],
                    "めす",
                    "召す",
                    GodanS,
                    "飲食。古風な形"
                ),
            ]
        };
    }

    macro_rules! dying {
        ($surface:literal, $class:ident) => {
            &[
                entry!(
                    &[$surface],
                    &[$class],
                    "おなくなりになる",
                    "お亡くなりになる",
                    GodanR,
                    "人の死去"
                ),
                entry!(
                    &[$surface],
                    &[$class],
                    "ごせいきょなさる",
                    "ご逝去なさる",
                    GodanRHonorific,
                    "人の死去。弔事などの改まった表現"
                ),
                entry!(
                    &[$surface],
                    &[$class],
                    "おかくれになる",
                    "お隠れになる",
                    GodanR,
                    "高位の人の死去。古風な形"
                ),
            ]
        };
    }

    // In each arm, put the representative modern form first. Later entries
    // may be confined to a particular situation, collocation or register.
    match (treatment, reading) {
        (Respectful, "いう") => &[entry!(
            &["言う", "云う"],
            &[GodanW],
            "おっしゃる",
            "おっしゃる",
            GodanRHonorific,
            "発言"
        )],
        (Respectful, "はなす") => &[entry!(
            &["話す"],
            &[GodanS],
            "おっしゃる",
            "おっしゃる",
            GodanRHonorific,
            "発言の内容を伝える"
        )],
        (Respectful, "する") => &[entry!(
            &["する", "為る"],
            &[Suru],
            "なさる",
            "なさる",
            GodanRHonorific,
            "行為"
        )],
        (Respectful, "いく" | "ゆく") => &[
            entry!(
                &["行く", "往く"],
                &[Iku, Yuku, GodanK, GodanKSokuon],
                "いらっしゃる",
                "いらっしゃる",
                GodanRHonorific,
                "人の移動"
            ),
            entry!(
                &["行く", "往く"],
                &[Iku, Yuku, GodanK, GodanKSokuon],
                "おいでになる",
                "おいでになる",
                GodanR,
                "人の移動"
            ),
            entry!(
                &["行く", "往く"],
                &[Iku, Yuku, GodanK, GodanKSokuon],
                "おこしになる",
                "お越しになる",
                GodanR,
                "敬意を向ける人が目的地へ赴く"
            ),
            entry!(
                &["行く", "往く"],
                &[Iku, Yuku, GodanK, GodanKSokuon],
                "おいでなさる",
                "おいでなさる",
                GodanRHonorific,
                "人の移動。改まった表現"
            ),
            entry!(
                &["逝く"],
                &[Iku, Yuku, GodanK, GodanKSokuon],
                "おなくなりになる",
                "お亡くなりになる",
                GodanR,
                "人の死去"
            ),
        ],
        (Respectful, "くる") => &[
            entry!(
                &["来る"],
                &[Kuru],
                "いらっしゃる",
                "いらっしゃる",
                GodanRHonorific,
                "人の到来"
            ),
            entry!(
                &["来る"],
                &[Kuru],
                "おこしになる",
                "お越しになる",
                GodanR,
                "人の到来"
            ),
            entry!(
                &["来る"],
                &[Kuru],
                "おみえになる",
                "お見えになる",
                GodanR,
                "人の到来"
            ),
            entry!(
                &["来る"],
                &[Kuru],
                "おいでになる",
                "おいでになる",
                GodanR,
                "人の到来"
            ),
            entry!(
                &["来る"],
                &[Kuru],
                "おいでなさる",
                "おいでなさる",
                GodanRHonorific,
                "人の到来。改まった表現"
            ),
        ],
        (Respectful, "いる") => &[
            entry!(
                &["居る", "いる"],
                &[IchidanUpper],
                "いらっしゃる",
                "いらっしゃる",
                GodanRHonorific,
                "人の所在"
            ),
            entry!(
                &["居る", "いる"],
                &[IchidanUpper],
                "おいでになる",
                "おいでになる",
                GodanR,
                "人の所在"
            ),
            entry!(
                &["居る", "いる"],
                &[IchidanUpper],
                "おいでなさる",
                "おいでなさる",
                GodanRHonorific,
                "人の所在。改まった表現"
            ),
        ],
        (Respectful, "たべる") => drinking_and_eating!(&["食べる"], IchidanLower),
        (Respectful, "くう") => drinking_and_eating!(&["食う", "喰う"], GodanW),
        (Respectful, "しょくする") => drinking_and_eating!(&["食する"], Suru),
        (Respectful, "のむ") => drinking_and_eating!(&["飲む", "呑む", "吞む"], GodanM),
        (Respectful, "みる") => &[
            entry!(
                &["見る", "観る", "視る", "覧る"],
                &[IchidanUpper],
                "ごらんになる",
                "ご覧になる",
                GodanR,
                "見る・観覧"
            ),
            entry!(
                &["見る", "観る", "視る", "覧る"],
                &[IchidanUpper],
                "ごらんなさる",
                "ご覧なさる",
                GodanRHonorific,
                "見る・観覧"
            ),
        ],
        (Respectful, "くれる") => &[
            entry!(
                &["くれる", "呉れる"],
                &[Kureru, IchidanLower],
                "くださる",
                "くださる",
                GodanRHonorific,
                "受け手への恩恵"
            ),
            entry!(
                &["くれる", "呉れる"],
                &[Kureru, IchidanLower],
                "たまわる",
                "賜る",
                GodanR,
                "高位の人が授ける。改まった表現"
            ),
        ],
        (Respectful, "ねる") => &[entry!(
            &["寝る", "寐る"],
            &[IchidanLower],
            "おやすみになる",
            "お休みになる",
            GodanR,
            "就寝"
        )],
        (Respectful, "しぬ") => dying!("死ぬ", GodanN),
        (Respectful, "なくなる") => dying!("亡くなる", GodanR),
        (Respectful, "きる") => &[
            entry!(
                &["着る"],
                &[IchidanUpper],
                "おめしになる",
                "お召しになる",
                GodanR,
                "衣服を着る"
            ),
            entry!(
                &["着る"],
                &[IchidanUpper],
                "めす",
                "召す",
                GodanS,
                "衣服を着る。古風な形"
            ),
        ],
        (Respectful, "きにいる") => &[entry!(
            &["気に入る", "気にいる"],
            &[GodanR],
            "おきにめす",
            "お気に召す",
            GodanS,
            "好みに合う"
        )],
        (Respectful, "きにする") => &[entry!(
            &["気にする"],
            &[Suru],
            "おきになさる",
            "お気になさる",
            GodanRHonorific,
            "気に掛ける・心配する"
        )],
        (Respectful, "すむ") => &[entry!(
            &["住む"],
            &[GodanM],
            "おすまいになる",
            "お住まいになる",
            GodanR,
            "人が居住する"
        )],
        (Respectful, "かう") => &[entry!(
            &["買う"],
            &[GodanW],
            "おかいもとめになる",
            "お買い求めになる",
            GodanR,
            "品物を購入する"
        )],
        (Respectful, "めいじる") => &[entry!(
            &["命じる"],
            &[IchidanUpper],
            "おおせつける",
            "仰せつける",
            IchidanLower,
            "指示する・任命する"
        )],
        (Respectful, "にんじる") => &[entry!(
            &["任じる"],
            &[IchidanUpper],
            "おおせつける",
            "仰せつける",
            IchidanLower,
            "人を役目に任命する"
        )],
        (Respectful, "でんごんする") => &[entry!(
            &["伝言する"],
            &[Suru],
            "おことづけになる",
            "お言付けになる",
            GodanR,
            "第三者に伝言を託す"
        )],
        (Respectful, "すわる") => &[entry!(
            &["座る"],
            &[GodanR],
            "おかけになる",
            "お掛けになる",
            GodanR,
            "椅子などに腰を下ろす"
        )],
        (Respectful, "こしかける") => &[entry!(
            &["腰掛ける", "腰かける"],
            &[IchidanLower],
            "おかけになる",
            "お掛けになる",
            GodanR,
            "椅子などに腰を下ろす"
        )],
        (Respectful, "しっている") => &[entry!(
            &["知っている"],
            &[IchidanUpper],
            "ごぞんじだ",
            "ご存じだ",
            Desu,
            "知識の状態"
        )],
        (Humble, "いう") => &[entry!(
            &["言う", "云う"],
            &[GodanW],
            "もうしあげる",
            "申し上げる",
            IchidanLower,
            "相手への発言"
        )],
        (Humble, "いく" | "ゆく" | "くる") => &[entry!(
            &["行く", "往く", "来る"],
            &[Iku, Yuku, GodanK, GodanKSokuon, Kuru],
            "うかがう",
            "伺う",
            GodanW,
            "相手のもとを訪ねる"
        )],
        (Humble, "たずねる") => &[entry!(
            &["訪ねる", "尋ねる", "訊ねる"],
            &[IchidanLower],
            "うかがう",
            "伺う",
            GodanW,
            "訪問・質問"
        )],
        (Humble, "きく") => &[
            entry!(
                &["聞く", "訊く"],
                &[GodanK],
                "うかがう",
                "伺う",
                GodanW,
                "質問する・相手の話を聞く"
            ),
            entry!(
                &["聞く", "聴く"],
                &[GodanK],
                "はいちょうする",
                "拝聴する",
                Suru,
                "演奏・講演などを聴く"
            ),
            entry!(
                &["聞く"],
                &[GodanK],
                "うけたまわる",
                "承る",
                GodanR,
                "依頼・意向を聞く"
            ),
        ],
        (Humble, "みる") => &[entry!(
            &["見る", "観る"],
            &[IchidanUpper],
            "はいけんする",
            "拝見する",
            Suru,
            "相手のものなどを見る"
        )],
        (Humble, "みせる") => &[entry!(
            &["見せる"],
            &[IchidanLower],
            "おめにかける",
            "お目にかける",
            IchidanLower,
            "相手に見せる"
        )],
        (Humble, "よむ") => &[entry!(
            &["読む"],
            &[GodanM],
            "はいどくする",
            "拝読する",
            Suru,
            "相手の文章を読む"
        )],
        (Humble, "かりる") => &[entry!(
            &["借りる"],
            &[IchidanUpper],
            "はいしゃくする",
            "拝借する",
            Suru,
            "相手から物などを借りる"
        )],
        (Humble, "しっている") => &[entry!(
            &["知っている"],
            &[IchidanUpper],
            "ぞんじあげている",
            "存じ上げている",
            IchidanUpper,
            "相手や立てるべき人を知っている"
        )],
        (Humble, "でんごんする") => &[entry!(
            &["伝言する"],
            &[Suru],
            "もうしつたえる",
            "申し伝える",
            IchidanLower,
            "伝言を受けて第三者に伝える"
        )],
        (Humble, "あう") => &[entry!(
            &["会う", "逢う"],
            &[GodanW],
            "おめにかかる",
            "お目にかかる",
            GodanR,
            "人に会う"
        )],
        (Humble, "もらう") => &[
            entry!(
                &["もらう", "貰う"],
                &[GodanW],
                "いただく",
                "いただく",
                GodanK,
                "相手から受け取る"
            ),
            entry!(
                &["もらう", "貰う"],
                &[GodanW],
                "ちょうだいする",
                "頂戴する",
                Suru,
                "相手から物などを受け取る"
            ),
        ],
        (Humble, "うけとる") => &[
            entry!(
                &["受け取る", "受取る"],
                &[GodanR],
                "ちょうだいする",
                "頂戴する",
                Suru,
                "相手から物などを受け取る"
            ),
            entry!(
                &["受け取る", "受取る"],
                &[GodanR],
                "はいじゅする",
                "拝受する",
                Suru,
                "相手から届いた書類や物を受け取る。改まった表現"
            ),
        ],
        (Humble, "たべる") => &[entry!(
            &["食べる"],
            &[IchidanLower],
            "いただく",
            "いただく",
            GodanK,
            "相手の出したものを食べる"
        )],
        (Humble, "のむ") => &[entry!(
            &["飲む", "呑む"],
            &[GodanM],
            "いただく",
            "いただく",
            GodanK,
            "相手の出したものを飲む"
        )],
        (Humble, "あたえる") => &[entry!(
            &["与える"],
            &[IchidanLower],
            "さしあげる",
            "差し上げる",
            IchidanLower,
            "人に物を与える"
        )],
        (Humble, "あげる") => &[entry!(
            &["あげる", "上げる"],
            &[IchidanLower],
            "さしあげる",
            "差し上げる",
            IchidanLower,
            "人に物を与える"
        )],
        (Courteous, "いう") => &[entry!(
            &["言う", "云う"],
            &[GodanW],
            "もうす",
            "申す",
            GodanS,
            "発言"
        )],
        (Courteous, "いく" | "ゆく" | "くる") => &[entry!(
            &["行く", "往く", "来る"],
            &[Iku, Yuku, GodanK, GodanKSokuon, Kuru],
            "まいる",
            "参る",
            GodanR,
            "自分側の移動"
        )],
        (Courteous, "いる") => &[entry!(
            &["居る", "いる"],
            &[IchidanUpper],
            "おる",
            "おる",
            GodanR,
            "自分側の所在"
        )],
        (Courteous, "ある") => &[entry!(
            &["有る", "在る", "ある"],
            &[Aru],
            "ござる",
            "ござる",
            GodanRHonorific,
            "ございますの接続"
        )],
        (Courteous, "しる") => &[entry!(
            &["知る"],
            &[GodanR],
            "ぞんじる",
            "存じる",
            IchidanUpper,
            "知る"
        )],
        (Courteous, "しっている") => &[entry!(
            &["知っている"],
            &[IchidanUpper],
            "ぞんじている",
            "存じている",
            IchidanUpper,
            "事実や事情を知っている"
        )],
        (Courteous, "おもう") => &[entry!(
            &["思う", "想う"],
            &[GodanW],
            "ぞんじる",
            "存じる",
            IchidanUpper,
            "思う"
        )],
        _ => &[],
    }
}
