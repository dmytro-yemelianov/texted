//! The pen while a text is being typed: it writes what is new and leaves the rest alone.
use crate::ink::{Page, Part, Stroke};
use std::collections::HashMap;

/// A pen that has more than this many seconds of work hurries, so it never falls far behind
/// the fingers.
const BEHIND: f64 = 0.8;

type Key = (u32, Part, usize);
#[derive(Default)]
pub(crate) struct Pen {
    /// When each stroke begins and how long it takes.
    plan: HashMap<Key, (f64, f64)>,
    /// Strokes seen since the last frame, in the order they are written.
    new: Vec<(Key, f64)>,
}
impl Pen {
    /// Takes note of a changed page.
    pub fn see(&mut self, page: &Page) {
        let mut old = std::mem::take(&mut self.plan);
        self.new.clear();
        for Stroke { key, seconds, .. } in &page.strokes {
            match old.remove(key) {
                Some(plan) => {
                    self.plan.insert(*key, plan);
                }
                None => self.new.push((*key, *seconds)),
            }
        }
    }
    pub fn frame(&mut self, page: &Page, now: f64) -> (String, bool) {
        if !self.new.is_empty() {
            let end = |plan: &HashMap<Key, (f64, f64)>| {
                plan.values().map(|p| p.0 + p.1).fold(now, f64::max)
            };
            let mut at = end(&self.plan);
            let work = self.new.iter().map(|n| n.1).sum::<f64>();
            let pace = ((BEHIND - (at - now)) / work).clamp(0.03, 1.);
            for (key, seconds) in self.new.drain(..) {
                self.plan.insert(key, (at, seconds * pace));
                at += seconds * pace;
            }
        }
        let share = |s: &Stroke| {
            let (start, seconds) = self.plan[&s.key];
            (now - start) / seconds
        };
        let moving = page.strokes.iter().any(|s| share(s) < 1.);
        (page.drawn(share), moving)
    }
}
