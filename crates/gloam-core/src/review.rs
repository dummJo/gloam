// Copyright (c) 2026 dummJo / DummVinci. MIT licensed, see LICENSE and NOTICE.
//! Review of matches that are over, from the log the game writes itself.
//!
//! Underlords writes one record of the player's own match to `console.log` when that player is out or has won. It holds
//! nothing about a match that is still running, so this works for every kind of match without helping during one.

use std::collections::{BTreeMap, BTreeSet};

use crate::catalog::Catalog;
use crate::state::PLAYERS;

const RECORD: &str = "CMsgIndividualPostMatchStats:";
/// Gold left after a lost fight that is worth a remark. A judgment, not measured.
const MUCH_GOLD: i32 = 5;
/// Matches with a hero before its average place is shown. A judgment, not measured.
const ENOUGH: usize = 3;

/// How a fight ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Won.
    Won,
    /// Lost.
    Lost,
    /// No fight, or a value gloam does not know.
    None,
}

/// One round.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Round {
    result: i32,
    /// Health when the fight ended, before the damage.
    pub health: i32,
    /// Gold left.
    pub gold: i32,
    /// Interest received.
    pub interest: i32,
    /// Gold spent on heroes.
    pub heroes_gold: i32,
    /// Gold spent on rerolls.
    pub reroll_gold: i32,
    /// Level.
    pub level: i32,
    /// Hero and rank, as the game writes them.
    pub units: Vec<(i64, u32)>,
}

impl Round {
    /// How the fight ended.
    #[must_use]
    pub fn outcome(&self) -> Outcome {
        match self.result {
            1 => Outcome::Won,
            2 => Outcome::Lost,
            _ => Outcome::None,
        }
    }
}

/// One finished match.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Record {
    /// Month, day and time, as in the log. The game does not write the year.
    pub when: String,
    /// Like `Ranked`.
    pub kind: String,
    /// Like `Turbo`.
    pub mode: String,
    /// Final place.
    pub place: u32,
    /// Rating before and after, if the match counted.
    pub rating: Option<(i32, i32)>,
    /// Rounds, first one first.
    pub rounds: Vec<Round>,
}

impl Record {
    /// Rounds with a result, numbered from 1.
    pub fn fights(&self) -> impl Iterator<Item = (usize, &Round)> {
        self.rounds
            .iter()
            .filter(|r| r.outcome() != Outcome::None)
            .enumerate()
            .map(|(i, r)| (i + 1, r))
    }

    /// Fights won and lost.
    #[must_use]
    pub fn score(&self) -> (usize, usize) {
        let won = self
            .fights()
            .filter(|(_, r)| r.outcome() == Outcome::Won)
            .count();
        (won, self.fights().count() - won)
    }

    /// Remarks on this match. They describe what happened; they do not prove why.
    #[must_use]
    pub fn remarks(&self) -> Vec<String> {
        let mut all = Vec::new();
        let lost: Vec<_> = self
            .fights()
            .filter(|(_, r)| r.outcome() == Outcome::Lost)
            .collect();
        if !lost.is_empty() {
            all.push(format!(
                "Lost fights: {}",
                list(lost.iter().map(|(n, _)| *n))
            ));
        }
        // With interest, saving can be right. Without it, gold left after a loss did nothing in that fight.
        if self.rounds.iter().all(|r| r.interest == 0) {
            let idle: Vec<_> = lost.iter().filter(|(_, r)| r.gold >= MUCH_GOLD).collect();
            if let Some(most) = idle.iter().map(|(_, r)| r.gold).max() {
                all.push(format!(
                    "Gold left after lost fights {}: up to {most}. No interest was earned in this match.",
                    list(idle.iter().map(|(n, _)| *n))
                ));
            }
        }
        if let Some((_, last)) = lost.last() {
            let single = last.units.iter().filter(|(_, rank)| *rank == 1).count();
            if single * 2 >= last.units.len() && single > 0 {
                all.push(format!(
                    "In the last lost fight {single} of {} heroes were still 1-star",
                    last.units.len()
                ));
            }
        }
        all
    }
}

/// What several matches have in common.
#[derive(Debug, Clone, PartialEq)]
pub struct Summary {
    /// Matches.
    pub matches: usize,
    /// Average place.
    pub place: f64,
    /// Matches in the first four.
    pub top: usize,
    /// Sum of logged level-score changes, or absent when no record provides both values.
    pub rating: Option<i64>,
    /// Fight number, fights won, fights in all.
    pub fights: Vec<(usize, usize, usize)>,
    /// Hero in the last line-up, matches, average place. Best place first.
    pub heroes: Vec<(i64, usize, f64)>,
}

/// Sum up matches. `None` without any.
#[must_use]
pub fn sum_up(records: &[Record], catalog: &Catalog) -> Option<Summary> {
    if records.is_empty() {
        return None;
    }
    let mut fights: BTreeMap<usize, (usize, usize)> = BTreeMap::new();
    let mut heroes: BTreeMap<i64, Vec<u32>> = BTreeMap::new();
    for record in records {
        for (n, round) in record.fights() {
            let entry = fights.entry(n).or_default();
            entry.0 += usize::from(round.outcome() == Outcome::Won);
            entry.1 += 1;
        }
        let last: BTreeSet<_> = record
            .rounds
            .last()
            .into_iter()
            .flat_map(|r| r.units.iter().map(|u| u.0))
            .filter(|id| catalog.heroes.contains_key(id))
            .collect();
        for hero in last {
            heroes.entry(hero).or_default().push(record.place);
        }
    }
    let mut heroes: Vec<_> = heroes
        .into_iter()
        .filter(|(_, places)| places.len() >= ENOUGH)
        .map(|(id, places)| (id, places.len(), mean(&places)))
        .collect();
    heroes.sort_by(|a, b| a.2.total_cmp(&b.2).then(b.1.cmp(&a.1)));
    let places: Vec<_> = records.iter().map(|r| r.place).collect();
    Some(Summary {
        matches: records.len(),
        place: mean(&places),
        top: places.iter().filter(|p| **p <= 4).count(),
        rating: records
            .iter()
            .filter_map(|r| r.rating)
            .map(|(before, after)| i64::from(after) - i64::from(before))
            .fold(None, |total: Option<i64>, change| {
                Some(total.unwrap_or(0) + change)
            }),
        fights: fights
            .into_iter()
            .map(|(n, (w, all))| (n, w, all))
            .collect(),
        heroes,
    })
}

fn mean(places: &[u32]) -> f64 {
    let count = u32::try_from(places.len()).unwrap_or(u32::MAX).max(1);
    f64::from(places.iter().sum::<u32>()) / f64::from(count)
}

fn list(numbers: impl Iterator<Item = usize>) -> String {
    numbers
        .map(|n| n.to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

/// Finished matches in the text of a log, oldest first. A record that is cut off is left out.
///
/// Names, account numbers and the opponents are not read.
#[must_use]
pub fn read(log: &str) -> Vec<Record> {
    let mut done = Vec::new();
    let mut open: Option<Reader> = None;
    for raw in log.split_inclusive('\n') {
        if !raw.ends_with('\n') {
            break; // The writer may still be finishing this line.
        }
        let line = raw.trim_end_matches(['\r', '\n']);
        let Some((when, text)) = line.split_once("[Client] ") else {
            done.extend(open.take().and_then(Reader::finish));
            continue;
        };
        if text.trim_end().ends_with(RECORD) {
            done.extend(open.take().and_then(Reader::finish));
            open = Some(Reader::new(when.trim()));
        } else if text.starts_with("  ") {
            if let Some(reader) = &mut open {
                reader.take(text.trim());
            }
        } else {
            done.extend(open.take().and_then(Reader::finish));
        }
    }
    done.extend(open.and_then(Reader::finish));
    done
}

#[derive(Debug, Default)]
struct Reader {
    record: Record,
    before: Option<i32>,
    after: Option<i32>,
    blocks: Vec<String>,
}

impl Reader {
    fn new(when: &str) -> Self {
        Self {
            record: Record {
                when: when.to_owned(),
                ..Record::default()
            },
            ..Self::default()
        }
    }

    fn take(&mut self, text: &str) {
        if let Some(name) = text.strip_suffix(" {") {
            self.blocks.push(name.to_owned());
            match self.path().as_slice() {
                ["rounds"] => self.record.rounds.push(Round::default()),
                ["rounds", "units"] => {
                    if let Some(round) = self.record.rounds.last_mut() {
                        round.units.push((0, 0));
                    }
                }
                _ => {}
            }
        } else if text == "}" {
            self.blocks.pop();
        } else if let Some((key, value)) = text.split_once(": ") {
            self.field(key, value);
        }
    }

    fn path(&self) -> Vec<&str> {
        self.blocks.iter().map(String::as_str).collect()
    }

    fn field(&mut self, key: &str, value: &str) {
        let number = value.parse::<i32>().unwrap_or_default();
        match self.path().as_slice() {
            [] => match key {
                "position" => self.record.place = value.parse().unwrap_or_default(),
                "match_mode" => self.record.kind = short(value, "k_EDACMatchMode_"),
                "game_mode" => self.record.mode = short(value, "k_EDACGameMode_"),
                _ => {}
            },
            ["individual_rank_update"] => match key {
                "initial_level_score" => self.before = value.parse().ok(),
                "final_level_score" => self.after = value.parse().ok(),
                _ => {}
            },
            ["rounds"] => {
                let Some(round) = self.record.rounds.last_mut() else {
                    return;
                };
                match key {
                    "victory" => round.result = number,
                    "health" => round.health = number,
                    "gold" => round.gold = number,
                    "interest_gold_earned" => round.interest = number,
                    "gold_spent_on_units" => round.heroes_gold = number,
                    "gold_spent_on_rerolls" => round.reroll_gold = number,
                    "level" => round.level = number,
                    _ => {}
                }
            }
            ["rounds", "units"] => {
                let unit = self
                    .record
                    .rounds
                    .last_mut()
                    .and_then(|r| r.units.last_mut());
                match (key, unit) {
                    ("unit_id", Some(unit)) => unit.0 = value.parse().unwrap_or_default(),
                    ("rank", Some(unit)) => unit.1 = value.parse().unwrap_or_default(),
                    _ => {}
                }
            }
            _ => {}
        }
    }

    fn finish(mut self) -> Option<Record> {
        // Numbers that no match can have mean that the log is damaged or has another format.
        let rating = self.before.zip(self.after);
        self.record.rating =
            rating.filter(|(b, a)| [b, a].iter().all(|n| n.abs_diff(0) < 1_000_000));
        let place = (1..=PLAYERS).contains(&usize::try_from(self.record.place).unwrap_or(0));
        (self.blocks.is_empty()
            && place
            && !self.record.rounds.is_empty()
            && !self.record.kind.is_empty()
            && !self.record.mode.is_empty())
        .then_some(self.record)
    }
}

/// `k_EDACMatchMode_Ranked` is `Ranked`.
fn short(value: &str, prefix: &str) -> String {
    value
        .strip_prefix(prefix)
        .filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric()))
        .unwrap_or_default()
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up round.
    fn round(result: i32, gold: i32, interest: i32, units: &[(i64, u32)]) -> String {
        use std::fmt::Write as _;
        let mut text = String::from("  rounds {\n");
        for (id, rank) in units {
            let _ = write!(
                text,
                "    units {{\n      entindex: 9\n      unit_id: {id}\n      rank: {rank}\n    }}\n"
            );
        }
        let _ = write!(
            text,
            "    interest_gold_earned: {interest}\n    victory: {result}\n    health: 3\n    gold: {gold}\n    level: 5\n  }}\n"
        );
        text
    }

    /// A made-up log with one match.
    fn log(rounds: &str, place: u32) -> String {
        let body = format!(
            "----------------- {RECORD}\n{rounds}  player_slot: 1\n  position: {place}\n  events {{\n    challenges {{\n      \
             progress: 7\n    }}\n  }}\n  individual_rank_update {{\n    initial_level_score: 100\n    final_level_score: 130\n  \
             }}\n  game_mode: k_EDACGameMode_Turbo\n  match_mode: k_EDACMatchMode_Ranked\n"
        );
        let mut text = String::from("01/02 03:04:00 [Other] noise\n");
        for line in body.lines() {
            text.push_str("01/02 03:04:05 [Client] ");
            text.push_str(line);
            text.push('\n');
        }
        text + "01/02 03:04:06 [Client] Something else\n"
    }

    #[test]
    fn a_match_is_read() {
        let rounds = round(0, 0, 0, &[]) + &round(1, 2, 0, &[(7, 2)]) + &round(2, 9, 0, &[(7, 1)]);
        let found = read(&log(&rounds, 3));
        let [one] = found.as_slice() else {
            panic!("{found:?}")
        };
        assert_eq!((one.kind.as_str(), one.mode.as_str()), ("Ranked", "Turbo"));
        assert_eq!((one.place, one.rating), (3, Some((100, 130))));
        assert_eq!(one.when, "01/02 03:04:05");
        assert_eq!(one.score(), (1, 1));
        assert_eq!(one.rounds[1].units, [(7, 2)]);
        assert_eq!(one.fights().map(|(n, _)| n).collect::<Vec<_>>(), [1, 2]);
    }

    #[test]
    fn numbers_that_make_no_sense_do_not_stop_the_program() {
        let odd = log(&round(1, i32::MIN, i32::MAX, &[(-1, u32::MAX)]), u32::MAX).replace(
            "initial_level_score: 100",
            "initial_level_score: -2147483648",
        );
        assert_eq!(read(&odd), []);
        let odd = log(&round(1, 0, 0, &[]), 8).replace(
            "initial_level_score: 100",
            "initial_level_score: -2147483648",
        );
        assert_eq!(read(&odd)[0].rating, None);
        let mut all = read(&odd);
        all.extend(read(&odd));
        assert!(sum_up(&all, &Catalog::shipped().unwrap()).is_some());
    }

    #[test]
    fn unused_gold_counts_only_without_interest() {
        let gold = |interest| {
            let rounds = round(2, 9, interest, &[(7, 2)]);
            read(&log(&rounds, 8))[0]
                .remarks()
                .iter()
                .any(|r| r.contains("Gold left"))
        };
        assert!(gold(0));
        assert!(!gold(1));
    }

    #[test]
    fn a_match_that_is_cut_off_or_still_running_gives_nothing() {
        let whole = log(&round(1, 0, 0, &[]), 1);
        let cut = whole.split("  position").next().unwrap();
        assert_eq!(read(cut), []);
        assert_eq!(
            read("01/02 03:04:05 [Client] CDACCS_CombatGlobal: Created\n"),
            []
        );
        assert_eq!(read(&(cut.to_owned() + "\n" + &whole)).len(), 1);
    }

    #[test]
    fn a_record_without_both_mode_fields_is_not_a_finished_match() {
        let complete = log(&round(1, 0, 0, &[]), 1);
        assert_eq!(read(&complete).len(), 1);
        let missing_mode = complete
            .lines()
            .filter(|line| !line.contains("game_mode:"))
            .collect::<Vec<_>>()
            .join("\n")
            + "\n";
        assert_eq!(read(&missing_mode), []);
        let empty_mode = complete.replace("k_EDACMatchMode_Ranked", "k_EDACMatchMode_");
        assert_eq!(read(&empty_mode), []);
        let after_place = complete.split("  events {").next().unwrap();
        assert_eq!(read(after_place), []);
        let truncated_mode = complete.split("k_EDACMatchMode_Ranked").next().unwrap();
        assert_eq!(
            read(&(truncated_mode.to_owned() + "k_EDACMatchMode_Rank")),
            []
        );
    }

    #[test]
    fn matches_are_summed_up() {
        let catalog = Catalog::shipped().unwrap();
        let hero = *catalog.heroes.keys().next().unwrap();
        let text: String = [1, 2, 6]
            .map(|place| log(&round(1, 0, 0, &[(hero, 1), (-5, 1)]), place))
            .concat();
        let sum = sum_up(&read(&text), &catalog).unwrap();
        assert_eq!((sum.matches, sum.top, sum.rating), (3, 2, Some(90)));
        assert_eq!(sum.fights, [(1, 3, 3)]);
        assert_eq!(sum.heroes, [(hero, 3, 3.0)]);
        assert!(sum_up(&[], &catalog).is_none());
        let mut no_score = read(&text);
        for record in &mut no_score {
            record.rating = None;
        }
        assert_eq!(sum_up(&no_score, &catalog).unwrap().rating, None);
    }
}
