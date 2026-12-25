// Copyright (c) 2026 dummJo / DummVinci. All rights reserved. See LICENSE and NOTICE.
//! Mini icons of the heroes and Underlords: original drawings, kept as a few strokes each in `data/icons.toml`.

use std::collections::BTreeMap;

use eframe::egui::{Color32, Painter, Pos2, Shape, Stroke, pos2};
use serde::Deserialize;

use crate::Error;

/// Size of the drawing grid.
const GRID: f32 = 24.0;
const INK: Color32 = Color32::from_rgb(0xF2, 0xE6, 0xCA);
/// Medallion colours, dark enough for the ink on both themes.
const GROUNDS: [Color32; 6] = [
    Color32::from_rgb(0x2A, 0x5E, 0x90),
    Color32::from_rgb(0x9C, 0x43, 0x25),
    Color32::from_rgb(0x4F, 0x6B, 0x3A),
    Color32::from_rgb(0x6B, 0x3F, 0x6E),
    Color32::from_rgb(0x7A, 0x5A, 0x1E),
    Color32::from_rgb(0x2F, 0x6B, 0x68),
];

#[derive(Debug, Clone, PartialEq)]
enum Mark {
    Line(Vec<Pos2>),
    Area(Vec<Pos2>),
    Erase(Vec<Pos2>),
    Ring(Pos2, f32),
    Disc(Pos2, f32),
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Icon {
    id: i64,
    #[serde(rename = "name")]
    _name: String,
    draw: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    icons: Vec<Icon>,
}

/// All icons by hero number.
#[derive(Debug, Clone)]
pub struct Icons(BTreeMap<i64, Vec<Mark>>);

impl Icons {
    /// The icons gloam ships.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Window`] if the shipped file is wrong, which the tests rule out.
    pub fn shipped() -> Result<Self, Error> {
        Self::parse(include_str!("../data/icons.toml"))
    }

    fn parse(text: &str) -> Result<Self, Error> {
        let bad = |what: &dyn std::fmt::Display| Error::Window(format!("icons: {what}"));
        let file: File = toml::from_str(text).map_err(|e| bad(&e))?;
        file.icons
            .into_iter()
            .map(|icon| {
                let marks = icon.draw.split(';').map(|m| mark(m.trim()));
                let marks = marks
                    .collect::<Option<Vec<_>>>()
                    .ok_or_else(|| bad(&format!("cannot read number {}", icon.id)))?;
                Ok((icon.id, marks))
            })
            .collect::<Result<_, _>>()
            .map(Self)
    }

    /// Paint the medallion of a hero. One without an icon gets the empty medallion.
    pub fn paint(&self, painter: &Painter, id: i64, center: Pos2, radius: f32) {
        let ground = usize::try_from(id).map_or(GROUNDS[0], |i| GROUNDS[i % GROUNDS.len()]);
        painter.circle_filled(center, radius, ground);
        // The circle of radius 11 on the grid touches the edge.
        let scale = radius / 11.0;
        let at = |p: &Pos2| center + (*p - pos2(GRID / 2.0, GRID / 2.0)) * scale;
        let pen = Stroke::new((1.8 * scale).max(1.0), INK);
        let area = |points: &[Pos2], color| {
            Shape::convex_polygon(points.iter().map(at).collect(), color, Stroke::NONE)
        };
        for mark in self.0.get(&id).into_iter().flatten() {
            painter.add(match mark {
                Mark::Line(points) => Shape::line(points.iter().map(at).collect(), pen),
                Mark::Area(points) => area(points, INK),
                Mark::Erase(points) => area(points, ground),
                Mark::Ring(p, r) => Shape::circle_stroke(at(p), r * scale, pen),
                Mark::Disc(p, r) => Shape::circle_filled(at(p), r * scale, INK),
            });
        }
    }
}

fn mark(text: &str) -> Option<Mark> {
    let mut words = text.split_whitespace();
    let kind = words.next()?;
    let numbers: Vec<f32> = words.map(|w| w.parse().ok()).collect::<Option<_>>()?;
    if !numbers.iter().all(|n| (0.0..=GRID).contains(n)) {
        return None;
    }
    let points = |least: usize| {
        let whole = numbers.len().is_multiple_of(2) && numbers.len() >= 2 * least;
        whole.then(|| {
            numbers
                .as_chunks()
                .0
                .iter()
                .map(|[x, y]| pos2(*x, *y))
                .collect()
        })
    };
    let circle = || match numbers[..] {
        [x, y, r] => Some((pos2(x, y), r)),
        _ => None,
    };
    match kind {
        "L" => points(2).map(Mark::Line),
        "P" => points(3).map(Mark::Area),
        "E" => points(3).map(Mark::Erase),
        "C" => circle().map(|(p, r)| Mark::Ring(p, r)),
        "D" => circle().map(|(p, r)| Mark::Disc(p, r)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gloam_core::catalog::Catalog;

    #[test]
    fn every_hero_and_underlord_has_its_own_icon() {
        let icons = Icons::shipped().unwrap();
        let catalog = Catalog::shipped().unwrap();
        let lords = catalog
            .underlords
            .values()
            .map(gloam_core::catalog::Underlord::unit);
        for id in catalog.heroes.keys().copied().chain(lords) {
            assert!(icons.0.contains_key(&id), "no icon for {id}");
        }
        let all: Vec<_> = icons.0.values().collect();
        for (i, a) in all.iter().enumerate() {
            assert!(!all[i + 1..].contains(a), "two icons are the same");
        }
    }

    #[test]
    fn broken_drawings_are_refused() {
        let file = |draw| format!("[[icons]]\nid = 1\nname = \"x\"\ndraw = \"{draw}\"\n");
        assert!(Icons::parse(&file("L 1 2 3 4; D 5 5 2")).is_ok());
        for draw in [
            "",
            "L 1 2",
            "P 1 2 3 4",
            "C 1 2",
            "L 1 2 3 99",
            "X 1 2 3",
            "L 1 2 a 4",
        ] {
            assert!(Icons::parse(&file(draw)).is_err(), "{draw}");
        }
    }
}
