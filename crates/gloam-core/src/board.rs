// Copyright (c) 2026 dummJo / DummVinci. All rights reserved. See LICENSE and NOTICE.
//! Where every hero should stand. Cells are named like on a chess board: columns A to H from the left, rows 1 (back) to
//! 4 (facing the opponent).
//!
//! The search moves or swaps one hero at a time as long as that helps. The points are rules of thumb.

use std::collections::BTreeSet;

use crate::catalog::{Catalog, Hero, Style};
use crate::feed::{Player, Unit};

/// Columns.
pub const COLUMNS: i32 = 8;
/// Rows.
pub const ROWS: i32 = 4;
/// Heroes of one alliance an opponent needs before it changes the plan.
const MANY: usize = 2;

/// Column from the left and row from the back, both from 0.
pub type Cell = (i32, i32);

/// A hero and its place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spot {
    /// Hero.
    pub hero: i64,
    /// Where it stands now; `None` on the bench.
    pub from: Option<Cell>,
    /// Where it should stand.
    pub to: Cell,
}

impl Spot {
    /// It has to be moved.
    #[must_use]
    pub fn moves(&self) -> bool {
        self.from != Some(self.to)
    }
}

/// Name of a cell, such as `C1`.
#[must_use]
pub fn name((x, y): Cell) -> String {
    let column = u8::try_from(x)
        .ok()
        .filter(|x| *x < 26)
        .map_or('?', |x| char::from(b'A' + x));
    format!("{column}{}", y + 1)
}

/// What matters about the next opponent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Danger {
    /// Assassins jump to the back row.
    Assassins,
    /// Abilities that hit an area.
    Areas,
    /// Nothing special.
    Plain,
}

struct Piece<'a> {
    hero: &'a Hero,
    from: Option<Cell>,
    knight: bool,
    worth: i32,
}

/// The best places found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    /// All heroes on the board.
    pub spots: Vec<Spot>,
    /// Points gained by moving.
    pub gain: i32,
    /// Explanations, one per kind of change.
    pub why: Vec<String>,
}

struct Planner<'a> {
    pieces: Vec<Piece<'a>>,
    blocked: BTreeSet<Cell>,
    danger: Danger,
    /// Column, as we see it, where the opponent's front line is.
    push: Option<i32>,
}

/// Plan the places of `units`; those on the bench are to be put on the board.
#[must_use]
pub fn plan(catalog: &Catalog, units: &[&Unit], next: Option<&Player>) -> Option<Plan> {
    let alliance = |name: &str| {
        catalog
            .alliances
            .values()
            .find(|a| a.name == name)
            .map(|a| a.id)
    };
    let member = |hero: &Hero, id: Option<u32>| id.is_some_and(|id| hero.alliances.contains(&id));
    let (knight, assassin) = (alliance("Knight"), alliance("Assassin"));
    let mut planner = Planner {
        pieces: Vec::new(),
        blocked: BTreeSet::new(),
        danger: Danger::Plain,
        push: None,
    };
    for unit in units {
        let from = (unit.position.y >= 0).then_some((unit.position.x, unit.position.y));
        match (catalog.heroes.get(&unit.unit_id), from) {
            (Some(hero), _) => planner.pieces.push(Piece {
                hero,
                from,
                knight: member(hero, knight),
                worth: hero.cost * unit.copies(),
            }),
            // Barricades and the like stay where they are.
            (None, Some(cell)) => {
                planner.blocked.insert(cell);
            }
            (None, None) => {}
        }
    }
    if let Some(next) = next {
        let theirs: Vec<_> = next
            .board()
            .filter_map(|u| Some((catalog.heroes.get(&u.unit_id)?, u.position.x)))
            .collect();
        let count = |want: &dyn Fn(&Hero) -> bool| theirs.iter().filter(|(h, _)| want(h)).count();
        if count(&|h| member(h, assassin)) >= MANY {
            planner.danger = Danger::Assassins;
        } else if count(&|h| catalog.deals(h, Style::Magic)) > MANY {
            planner.danger = Danger::Areas;
        }
        // The opponent sees the board from the other side.
        let front: Vec<_> = theirs
            .iter()
            .filter(|(h, _)| h.melee())
            .map(|(_, x)| COLUMNS - 1 - x)
            .collect();
        planner.push = i32::try_from(front.len())
            .ok()
            .filter(|n| *n > 0)
            .map(|n| front.iter().sum::<i32>() / n);
    }
    planner.solve()
}

fn near(a: Cell, b: Cell) -> bool {
    a != b && (a.0 - b.0).abs() <= 1 && (a.1 - b.1).abs() <= 1
}

impl Planner<'_> {
    fn start(&self) -> Option<Vec<Cell>> {
        let mut taken: BTreeSet<Cell> = self
            .blocked
            .iter()
            .copied()
            .chain(self.pieces.iter().filter_map(|p| p.from))
            .collect();
        self.pieces
            .iter()
            .map(|p| {
                p.from.or_else(|| {
                    let free = (0..ROWS)
                        .flat_map(|y| (0..COLUMNS).map(move |x| (x, y)))
                        .find(|c| !taken.contains(c))?;
                    taken.insert(free);
                    Some(free)
                })
            })
            .collect()
    }

    fn solve(&self) -> Option<Plan> {
        let start = self.start().filter(|s| !s.is_empty())?;
        let mut cells = start.clone();
        let mut best = self.points(&cells);
        // Every round improves the points, so this ends; the limit is only a guard.
        for _ in 0..64 {
            let mut better = None;
            for i in 0..cells.len() {
                for to in (0..ROWS).flat_map(|y| (0..COLUMNS).map(move |x| (x, y))) {
                    if to == cells[i] || self.blocked.contains(&to) {
                        continue;
                    }
                    let mut other = cells.clone();
                    if let Some(j) = cells.iter().position(|c| *c == to) {
                        other[j] = cells[i];
                    }
                    other[i] = to;
                    let points = self.points(&other);
                    if points > best {
                        best = points;
                        better = Some(other);
                    }
                }
            }
            match better {
                Some(other) => cells = other,
                None => break,
            }
        }
        let gain = best - self.points(&start);
        Some(Plan {
            why: self.why(&cells),
            spots: self
                .pieces
                .iter()
                .zip(cells)
                .map(|(p, to)| Spot {
                    hero: p.hero.id,
                    from: p.from,
                    to,
                })
                .collect(),
            gain,
        })
    }

    /// Points of a line-up, in tenths so that small preferences only break ties.
    fn points(&self, cells: &[Cell]) -> i32 {
        let mut sum = 0;
        for (i, (piece, cell)) in self.pieces.iter().zip(cells).enumerate() {
            let (x, y) = *cell;
            let others = || {
                self.pieces
                    .iter()
                    .zip(cells)
                    .enumerate()
                    .filter(move |(j, _)| *j != i)
                    .map(|(_, other)| other)
            };
            let row = usize::try_from(y).unwrap_or(0).min(3);
            let from_middle = (2 * x - (COLUMNS - 1)).abs() / 2;
            if piece.hero.melee() {
                sum += [-60, 0, 40, 60][row];
                // The strongest take the middle, where most of the fight is.
                sum -= from_middle * (6 + piece.worth.min(9));
            } else if piece.hero.range == 2 {
                sum += [20, 40, 30, -20][row] - from_middle;
            } else {
                sum += [60, 40, -10, -60][row];
                let covered =
                    others().any(|(p, c)| p.hero.melee() && c.1 > y && (c.0 - x).abs() <= 1);
                sum += if covered { 15 } else { 0 };
                if let Some(push) = self.push {
                    sum += (x - push).abs();
                }
            }
            let neighbours = others().filter(|(_, c)| near(*cell, **c)).count().min(3);
            let neighbours = i32::try_from(neighbours).unwrap_or(0);
            sum += match self.danger {
                Danger::Assassins if !piece.hero.melee() => 6 * neighbours,
                Danger::Areas => -6 * neighbours,
                _ => 0,
            };
            if piece.knight && others().any(|(p, c)| p.knight && near(*cell, *c)) {
                sum += 20;
            }
            if piece.from.is_some_and(|f| f != *cell) {
                sum -= 9;
            }
        }
        sum
    }

    fn why(&self, cells: &[Cell]) -> Vec<String> {
        let moved = |want: &dyn Fn(&Piece<'_>, Cell) -> bool| {
            self.pieces
                .iter()
                .zip(cells)
                .filter(|(p, c)| p.from != Some(**c) && want(p, **c))
                .map(|(p, c)| format!("{} ke {}", p.hero.name, name(*c)))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let mut out = Vec::new();
        for (text, list) in [
            (
                "menahan di depan",
                moved(&|p, c| p.hero.melee() && c.1 >= 2),
            ),
            (
                "menyerang aman dari belakang",
                moved(&|p, c| !p.hero.melee() && c.1 < 2),
            ),
            (
                "mengisi sisa tempat",
                moved(&|p, c| p.hero.melee() == (c.1 < 2)),
            ),
        ] {
            if !list.is_empty() {
                out.push(format!("{list}: {text}"));
            }
        }
        if out.is_empty() {
            return out;
        }
        let knights = self.pieces.iter().zip(cells).filter(|(p, _)| p.knight);
        let knights: Vec<_> = knights.map(|(_, c)| *c).collect();
        if knights.iter().any(|a| knights.iter().any(|b| near(*a, *b))) {
            out.push("Knight berdampingan, tambah tahan damage".into());
        }
        match self.danger {
            Danger::Assassins => out.push("Lawan punya Assassin: baris belakang dirapatkan".into()),
            Danger::Areas => out.push("Lawan banyak sihir area: jangan bergerombol".into()),
            Danger::Plain => {}
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::feed::Position;

    fn unit(id: i64, x: i32, y: i32) -> Unit {
        Unit {
            entindex: id,
            unit_id: id,
            position: Position { x, y },
            rank: 1,
        }
    }

    fn foe(ids: &[i64]) -> Player {
        Player {
            units: (0..).zip(ids).map(|(x, id)| unit(*id, x, 3)).collect(),
            ..Player::default()
        }
    }

    fn solve(units: &[Unit], next: Option<&Player>) -> Plan {
        let catalog = Catalog::shipped().unwrap();
        plan(&catalog, &units.iter().collect::<Vec<_>>(), next).unwrap()
    }

    fn at(plan: &Plan, hero: i64) -> Cell {
        plan.spots.iter().find(|s| s.hero == hero).unwrap().to
    }

    #[test]
    fn cells_are_named_like_on_a_chess_board() {
        assert_eq!((name((0, 0)), name((7, 3))), ("A1".into(), "H4".into()));
    }

    #[test]
    fn melee_goes_to_the_front_ranged_to_the_back_and_nobody_shares_a_cell() {
        // Crystal Maiden in front, Tusk at the back, Axe on the bench, a barricade in the middle.
        let units = [
            unit(13, 3, 3),
            unit(4, 3, 0),
            unit(1, 0, -1),
            unit(9999, 4, 3),
        ];
        let plan = solve(&units, None);
        assert!(at(&plan, 13).1 <= 1 && at(&plan, 4).1 >= 2 && at(&plan, 1).1 >= 2);
        let cells: BTreeSet<_> = plan.spots.iter().map(|s| s.to).collect();
        assert_eq!(cells.len(), 3);
        assert!(!cells.contains(&(4, 3)));
        assert!(
            cells
                .iter()
                .all(|c| (0..COLUMNS).contains(&c.0) && (0..ROWS).contains(&c.1))
        );
        assert!(plan.gain > 0);
    }

    #[test]
    fn a_good_line_up_is_left_alone() {
        let units = [unit(13, 3, 3), unit(4, 3, 0), unit(5, 1, 2), unit(81, 6, 1)];
        let mut better = units.clone();
        for (unit, spot) in better.iter_mut().zip(solve(&units, None).spots) {
            (unit.position.x, unit.position.y) = spot.to;
        }
        let again = solve(&better, None);
        assert_eq!(again.gain, 0);
        assert!(again.spots.iter().all(|s| !s.moves()));
        assert_eq!(again.why, Vec::<String>::new());
    }

    #[test]
    fn the_next_opponent_decides_between_close_and_spread() {
        let ranged = [unit(13, 0, 0), unit(5, 4, 0), unit(43, 7, 0)];
        let pairs = |plan: &Plan| {
            let cells: Vec<_> = plan.spots.iter().map(|s| s.to).collect();
            cells
                .iter()
                .flat_map(|a| cells.iter().filter(|b| near(*a, **b)))
                .count()
        };
        let assassins = solve(&ranged, Some(&foe(&[6, 31, 34])));
        let mages = solve(&ranged, Some(&foe(&[13, 52, 43])));
        assert!(pairs(&assassins) > pairs(&mages));
        assert_eq!(pairs(&mages), 0);
    }

    #[test]
    fn knights_stand_together() {
        let plan = solve(&[unit(32, 0, 3), unit(28, 7, 3)], None);
        assert!(near(at(&plan, 32), at(&plan, 28)));
    }
}
