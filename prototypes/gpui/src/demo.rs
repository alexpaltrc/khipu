//! The made-up expansions the prototype shows: `demo.json`, the same ones the egui window is given
//! when the two are compared. Nothing here reads anybody's real library.

use gpui::SharedString;
use serde::Deserialize;

#[derive(Deserialize)]
struct Raw {
    trigger: String,
    name: Option<String>,
    text: Option<String>,
    date: Option<String>,
    folder: Option<String>,
    #[serde(default)]
    favorite: bool,
    #[serde(default)]
    off: bool,
}

#[derive(Clone)]
pub enum Body {
    /// Plain text, questions and all: `Hola [[nombre]]`.
    Text(String),
    /// A date, by its format.
    Date(String),
}

#[derive(Clone)]
pub struct Expansion {
    pub trigger: SharedString,
    pub name: Option<SharedString>,
    pub body: Body,
    pub folder: Option<SharedString>,
    pub favorite: bool,
    pub off: bool,
}

impl Expansion {
    pub fn asks(&self) -> bool {
        matches!(&self.body, Body::Text(t) if t.contains("[["))
    }

    /// Whether `needle`, already in lower case, is anywhere in it.
    pub fn matches(&self, needle: &str) -> bool {
        let has = |s: &str| s.to_lowercase().contains(needle);
        has(&self.trigger)
            || self.name.as_ref().is_some_and(|n| has(n))
            || matches!(&self.body, Body::Text(t) if has(t))
    }
}

/// The demo library, repeated with other triggers until there are `count` when more are asked for.
pub fn library(count: usize) -> Vec<Expansion> {
    let base: Vec<Raw> = serde_json::from_str(include_str!("../demo.json")).unwrap_or_default();
    let all = count.max(base.len());
    let n = base.len().max(1);
    (0..all)
        .filter_map(|i| base.get(i % n).map(|raw| (i, raw)))
        .map(|(i, raw)| {
            let first = i < n;
            Expansion {
                trigger: if first { raw.trigger.clone().into() } else { format!("{}{i}", raw.trigger).into() },
                name: raw.name.clone().map(Into::into),
                body: match (&raw.date, &raw.text) {
                    (Some(date), _) => Body::Date(date.clone()),
                    (None, text) => Body::Text(text.clone().unwrap_or_default()),
                },
                folder: raw.folder.clone().map(Into::into),
                favorite: raw.favorite && first,
                off: raw.off,
            }
        })
        .collect()
}
