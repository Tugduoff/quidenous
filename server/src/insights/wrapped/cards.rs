use crate::platform::ids::{MemberId, RoomId, RoundId, UserId};
use std::collections::{HashMap, HashSet};

use crate::{
    AppState,
    insights::streaks::{self, DAY, Day, Days},
    platform::error::AppResult,
    platform::i18n::Lang,
};

use super::{Card, LINE_MAX, MIN_CARDS, MascotRef, Person, days_from_civil, first_name};

pub(super) fn card(
    key: &'static str,
    icon: &'static str,
    mascot: (&'static str, &'static str),
    title: String,
    big: String,
    line: String,
    people: Vec<Person>,
) -> Card {
    Card {
        key,
        icon,
        mascot: Some(MascotRef {
            who: mascot.0,
            mood: mascot.1,
        }),
        title,
        big,
        line,
        people,
        question: None,
        shareable: true,
    }
}

pub(super) fn pick(seed: i64, lines: impl AsRef<[String]>) -> String {
    let lines = lines.as_ref();
    let n = lines.len();
    if n == 0 {
        return String::new();
    }
    let start = seed.unsigned_abs() as usize;
    for i in 0..n {
        let l = &lines[(start + i) % n];
        if l.chars().count() <= LINE_MAX {
            return l.clone();
        }
    }
    let mut out = String::new();
    for word in lines[start % n].split(' ') {
        if out.chars().count() + word.chars().count() + 2 > LINE_MAX {
            break;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    out.push('…');
    out
}

pub(super) fn percent(pc: i64, lang: Lang) -> String {
    lang.pick(format!("{pc} %"), format!("{pc}%"))
}

pub(super) fn days_text(n: i64, lang: Lang) -> String {
    lang.pick(format!("{n} jours"), format!("{n} days"))
}

pub(super) type Forms = (&'static str, &'static str);

pub(super) fn count(n: i64, lang: Lang, fr: Forms, en: Forms) -> String {
    let singular = lang.pick(n.abs() < 2, n == 1);
    let (one, many) = lang.pick(fr, en);
    format!("{n} {}", if singular { one } else { many })
}

pub(super) fn questions(n: i64, lang: Lang) -> String {
    let forms = ("question", "questions");
    count(n, lang, forms, forms)
}

pub(super) fn votes(n: i64, lang: Lang) -> String {
    let forms = ("vote", "votes");
    count(n, lang, forms, forms)
}

pub(super) fn messages(n: i64, lang: Lang) -> String {
    let forms = ("message", "messages");
    count(n, lang, forms, forms)
}

pub(super) fn wins(n: i64, lang: Lang) -> String {
    count(n, lang, ("victoire", "victoires"), ("win", "wins"))
}

pub(super) fn questions_won(n: i64, lang: Lang) -> String {
    count(
        n,
        lang,
        ("question gagnée", "questions gagnées"),
        ("question won", "questions won"),
    )
}

pub(super) fn times(n: i64) -> String {
    if n == 1 {
        "once".into()
    } else {
        format!("{n} times")
    }
}

pub(super) fn outro(year: i64, lang: Lang, room: Option<&str>) -> Card {
    let next = year + 1;
    Card {
        key: "outro",
        icon: "party-popper",
        mascot: Some(MascotRef {
            who: "roupi",
            mood: "sleepy",
        }),
        title: lang.pick("Et maintenant ?", "What now?").into(),
        big: lang.pick(
            format!("On remet ça en {next} ?"),
            format!("Same again in {next}?"),
        ),
        line: match room {
            Some(r) => lang.pick(
                format!("Merci « {r} ». À l'année prochaine."),
                format!("Thanks, “{r}”. See you next year."),
            ),
            None => lang
                .pick(
                    "Merci d'avoir joué. La bande t'attend.",
                    "Thanks for playing. The gang is waiting.",
                )
                .into(),
        },
        people: Vec::new(),
        question: None,
        shareable: false,
    }
}

pub(super) fn assemble(intro: Option<Card>, data: Vec<Card>, outro: Card) -> Vec<Card> {
    match intro {
        Some(mut intro) if data.len() >= MIN_CARDS => {
            intro.shareable = false;
            let mut out = vec![intro];
            out.extend(data);
            out.push(outro);
            out
        }
        _ => Vec::new(),
    }
}

pub(super) fn year_range(year: i64, tz: i64) -> (i64, i64) {
    (
        days_from_civil(year, 1, 1) * DAY - tz * 60,
        days_from_civil(year + 1, 1, 1) * DAY - tz * 60,
    )
}

pub(super) fn best_in_year(days: &Days, first: i64, last: i64, today: i64) -> i64 {
    let year: Days = days.range(first..=last).map(|(d, s)| (*d, *s)).collect();
    if year.values().all(|s| *s != Day::Voted) {
        return 0;
    }
    streaks::streak(&year, today.min(last)).best
}

pub(super) struct Seat {
    pub(crate) user: Option<UserId>,
    pub(crate) name: String,
    pub(crate) color: String,
    pub(crate) photo: Option<String>,
    pub(crate) avatar: Option<String>,
    pub(crate) current: bool,
}

impl Seat {
    pub(crate) fn person(&self, id: MemberId) -> Person {
        Person {
            name: first_name(&self.name),
            color: self.color.clone(),
            photo_url: self.photo.as_ref().map(|p| format!("/photos/{p}")),
            avatar: self.avatar.clone(),
            member_id: id,
        }
    }
}

pub(super) struct YearRound {
    pub(crate) id: RoundId,
    pub(crate) group: RoomId,
    pub(crate) text: String,
    pub(crate) kind: String,
    pub(crate) anonymous: bool,
    pub(crate) votes: Vec<(MemberId, MemberId, f64)>,
    pub(crate) points: HashMap<MemberId, i64>,
    pub(crate) messages: i64,
}

impl YearRound {
    pub(crate) fn tally(&self) -> HashMap<MemberId, i64> {
        let mut t = HashMap::new();
        for v in &self.votes {
            *t.entry(v.1).or_insert(0) += 1;
        }
        t
    }

    pub(crate) fn winners(&self) -> HashSet<MemberId> {
        let scores = if self.kind == "rank" {
            self.points.clone()
        } else {
            self.tally()
        };
        let best = scores.values().copied().max().unwrap_or(0);
        if best <= 0 {
            return HashSet::new();
        }
        scores
            .into_iter()
            .filter(|(_, v)| *v == best)
            .map(|(m, _)| m)
            .collect()
    }
}

pub(super) fn top<K: Ord + Copy + std::hash::Hash>(
    counts: &HashMap<K, i64>,
    min: i64,
) -> Option<(K, i64)> {
    counts
        .iter()
        .filter(|(_, v)| **v >= min)
        .max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0)))
        .map(|(k, v)| (*k, *v))
}

pub(super) async fn title_card(
    state: &AppState,
    user: UserId,
    year: i64,
    lang: Lang,
) -> AppResult<Option<Card>> {
    let earned: Vec<(String, i64)> = sqlx::query_as(
        "SELECT key, MAX(tier) FROM user_badges WHERE user_id = ? AND earned_at >= ? AND earned_at < ? \
         GROUP BY key",
    )
    .bind(user)
    .bind(format!("{year:04}-01-01"))
    .bind(format!("{:04}-01-01", year + 1))
    .fetch_all(&state.db)
    .await?;
    let in_year = crate::insights::badges::CATALOGUE
        .iter()
        .filter_map(|def| {
            let tier = earned.iter().find(|(k, _)| k == def.key)?.1;
            Some((def, tier))
        })
        .min_by_key(|(_, tier)| -tier);
    let (def, tier, of_year) = if let Some((def, tier)) = in_year {
        (def, tier, true)
    } else {
        let shown: Option<(String, i64)> = sqlx::query_as(
            "SELECT u.title, (SELECT MAX(tier) FROM user_badges b WHERE b.user_id = u.id AND b.key = u.title) \
             FROM users u WHERE u.id = ? AND u.title IS NOT NULL",
        )
        .bind(user)
        .fetch_optional(&state.db)
        .await?
        .and_then(|(k, t): (String, Option<i64>)| Some((k, t?)));
        let Some((key, tier)) = shown else {
            return Ok(None);
        };
        let Some(def) = crate::insights::badges::find(&key) else {
            return Ok(None);
        };
        (def, tier, false)
    };
    let level = crate::insights::badges::tier_name(tier, lang);
    let lines = if of_year {
        lang.pick(
            vec![
                format!("Niveau {level}, décroché en {year}. Tu l'as bien mérité."),
                format!("Décroché en {year}, niveau {level}. Porte-le fièrement."),
            ],
            vec![
                format!("{level} level, earned in {year}. Well deserved."),
                format!("Earned in {year}, {level} level. Wear it proudly."),
            ],
        )
    } else {
        lang.pick(
            vec![format!(
                "Le titre que tu affiches, niveau {level}. Il te va bien."
            )],
            vec![format!("The title you wear, {level} level. It suits you.")],
        )
    };
    Ok(Some(card(
        "title",
        def.icon,
        (def.mascot, "celebrate"),
        lang.pick("Ton titre de l'année", "Your title of the year")
            .into(),
        def.name(lang).into(),
        pick(tier + year, lines),
        Vec::new(),
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn french_counts_zero_and_one_as_singular_and_english_only_one() {
        let shown = |lang| [0, 1, 2].map(|n| questions_won(n, lang));
        assert_eq!(
            shown(Lang::Fr),
            [
                "0 question gagnée",
                "1 question gagnée",
                "2 questions gagnées"
            ]
        );
        assert_eq!(
            shown(Lang::En),
            ["0 questions won", "1 question won", "2 questions won"]
        );
    }

    #[test]
    fn english_says_once() {
        assert_eq!([1, 2].map(times), ["once", "2 times"]);
    }
}
