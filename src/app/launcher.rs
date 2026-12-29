/*
 * This file is part of Khipu.
 *
 * Copyright (C) 2026 Alex Palacios
 *
 * Khipu is free software: you can redistribute it and/or modify
 * it under the terms of the GNU General Public License as published by
 * the Free Software Foundation, either version 3 of the License, or
 * (at your option) any later version.
 *
 * Khipu is distributed in the hope that it will be useful,
 * but WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 * GNU General Public License for more details.
 *
 * You should have received a copy of the GNU General Public License
 * along with Khipu.  If not, see <https://www.gnu.org/licenses/>.
 */
//! One opening of the launcher, from the shortcut or a trigger with questions until it closes: what
//! is searched and chosen, what each choice leads to, and what is owed to the program it came from.
//!
//! The invariant: **whatever is not sent is dropped.** The reply channel and every answer live in
//! the [`Session`], so closing without inserting, for any reason, tells the worker that nothing is
//! coming and leaves the text where it was untouched.
//!
//! **Not here:** drawing it, and showing or closing the window (`crate::shell`); what a search finds
//! ([`super::search`]).

use std::sync::mpsc::Sender;

use super::search::{Hit, folder_named, hits, new_trigger, shared_prefix};
use super::words::in_lang;
use crate::i18n::Lang;
use crate::native_insert::Target;
use crate::typing_watch;
use crate::yaml::form::FormSpec;

/// The questions being answered.
#[derive(Default)]
pub struct Form {
    pub title: String,
    pub spec: FormSpec,
    pub answers: Vec<String>,
}

impl Form {
    fn new(title: String, spec: FormSpec) -> Self {
        let answers = spec.initial_answers();
        Self { title, spec, answers }
    }
}

#[derive(Default)]
pub struct Session {
    pub lang: Lang,
    /// A copy of the expansions, taken when it opened.
    pub entries: Vec<Hit>,
    /// What was found of them, in order: searched once for each query, and read all through a frame.
    found: Vec<usize>,
    pub query: String,
    /// The only one that is searched.
    folder: Option<String>,
    /// The one that what is typed names, which could be.
    offered: Option<String>,
    pub selected: usize,
    /// In place of the search.
    pub form: Option<Form>,
    /// In place of everything: why the choice cannot be written here.
    pub notice: Option<&'static str>,
    /// How tall what is in place of the search came out, once it has been drawn.
    pub tall: Option<f32>,
    /// The prefix a new trigger gets when what is typed has none.
    prefix: String,
    revision: usize,
    target: Option<Target>,
    reply: Option<Sender<(String, isize)>>,
    had_focus: bool,
    asked_for_front: bool,
}

/// What something done in the launcher leads to.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Stay,
    Dismiss,
    Pick(String),
    Create(String),
    Insert(String),
}

/// What is left to do once it is closed.
#[derive(Debug)]
pub enum After {
    /// Write into a native field, off the interface's thread: [`Target::insert_after_launcher`].
    Write { target: Target, text: String, launcher: isize, revision: usize },
    /// Make an expansion with this trigger, in the folder that was being searched.
    Create { trigger: String, folder: Option<String> },
}

/// What the window should do about where the keyboard is.
#[derive(Debug, PartialEq)]
pub enum Stance {
    Stay,
    TakeFront,
    Dismiss,
}

impl Session {
    /// Opened with the shortcut, over `target`. `reply` leads to the field there when it has no
    /// window of its own; without one, nothing can be written in it.
    pub fn search(
        lang: Lang,
        prefix: String,
        entries: Vec<Hit>,
        target: Option<Target>,
        reply: Option<Sender<(String, isize)>>,
        revision: usize,
    ) -> Self {
        let target = target.filter(|target| target.direct() || reply.is_some());
        let mut session = Self { lang, prefix, entries, target, reply, revision, ..Self::default() };
        session.look();
        session
    }

    /// Opened by a trigger that asks something. The trigger stays in the document until the worker
    /// has found it again. What is typed meanwhile is held for the window.
    pub fn questions(lang: Lang, asked: typing_watch::Questions) -> (Self, typing_watch::Hold) {
        let session = Self {
            lang,
            form: Some(Form::new(asked.title, asked.spec)),
            target: Some(asked.target),
            reply: Some(asked.reply),
            revision: asked.revision,
            ..Self::default()
        };
        (session, asked.hold)
    }

    pub fn hit_count(&self) -> usize {
        self.found.len()
    }

    pub fn hit(&self, row: usize) -> Option<&Hit> {
        self.entries.get(*self.found.get(row)?)
    }

    fn look(&mut self) {
        self.found = hits(&self.entries, self.folder.as_deref(), &self.query);
        self.offered = if self.folder.is_none() { folder_named(&self.entries, &self.query) } else { None };
        self.selected = 0;
    }

    /// The expansion a search that found nothing could become, with the prefix of its folder.
    pub fn new_trigger(&self) -> Option<String> {
        if !self.found.is_empty() {
            return None;
        }
        let own = self.folder.as_ref().and_then(|folder| shared_prefix(&self.entries, folder));
        new_trigger(&self.query, own.as_ref().unwrap_or(&self.prefix))
    }

    pub fn folder(&self) -> Option<&str> {
        self.folder.as_deref()
    }

    pub fn offered(&self) -> Option<&str> {
        self.offered.as_deref()
    }

    /// Searches only in the folder that is offered. What was typed was to find it.
    pub fn take_folder(&mut self) -> bool {
        let Some(folder) = self.offered.take() else { return false };
        self.folder = Some(folder);
        self.query.clear();
        self.look();
        true
    }

    /// Searches in all of them again, for what is typed.
    pub fn let_folder_go(&mut self) {
        self.folder = None;
        self.look();
    }

    /// A different query is a different list: it starts from the top.
    pub fn set_query(&mut self, query: &str) {
        if self.query != query {
            self.query = query.to_owned();
            self.look();
        }
    }

    /// One row down or up. `true` when it went round from one end to the other, which is a jump and
    /// not a glide: sliding across the whole list would show a journey nobody made.
    pub fn go(&mut self, down: bool) -> bool {
        let count = self.found.len();
        if count == 0 {
            return false;
        }
        let from = self.selected.min(count - 1);
        self.selected = if down { (from + 1) % count } else { from.checked_sub(1).unwrap_or(count - 1) };
        if down { self.selected == 0 } else { from == 0 }
    }

    /// Enter, or the button that stands for it.
    pub fn accept(&self) -> Outcome {
        if self.notice.is_some() {
            Outcome::Dismiss
        } else if let Some(form) = &self.form {
            Outcome::Insert(form.spec.answered(&form.answers))
        } else if let Some(hit) = self.hit(self.selected) {
            Outcome::Pick(hit.trigger.clone())
        } else {
            self.new_trigger().map_or(Outcome::Stay, Outcome::Create)
        }
    }

    /// Follows a choice as far as it goes without closing: an expansion that asks shows its
    /// questions, and one that cannot be written says so. `in_front` is whether the launcher has
    /// the foreground: with it gone, nobody is waiting for the text here.
    pub fn settle(&mut self, outcome: Outcome, in_front: bool) -> Outcome {
        self.tall = None;
        let outcome = match outcome {
            Outcome::Pick(trigger) => self.pick(&trigger),
            other => other,
        };
        match outcome {
            Outcome::Insert(_) if self.target.is_none() => {
                self.notice = Some(in_lang(
                    self.lang,
                    "Aquí todavía no se puede insertar texto.",
                    "Text cannot be inserted here yet.",
                    "Hindi pa maipasok ang teksto rito.",
                    "यहाँ अभी टेक्स्ट नहीं डाला जा सकता।",
                ));
                Outcome::Stay
            }
            Outcome::Insert(_) if !in_front => Outcome::Dismiss,
            other => other,
        }
    }

    fn pick(&mut self, trigger: &str) -> Outcome {
        let entry = self.entries.iter().find(|hit| hit.trigger == trigger).and_then(|hit| hit.entry.as_ref());
        if let Some(spec) = entry.and_then(crate::native_insert::form) {
            let title = entry.and_then(|m| m.label.clone()).filter(|name| !name.trim().is_empty());
            self.form = Some(Form::new(title.unwrap_or_else(|| trigger.to_owned()), spec));
        } else if let Some(text) = entry.and_then(|m| m.literal_text()) {
            return Outcome::Insert(text);
        } else {
            self.notice = Some(in_lang(
                self.lang,
                "Esta expansión aún no se puede insertar.",
                "This expansion cannot be inserted yet.",
                "Hindi pa maipasok ang expansion na ito.",
                "यह विस्तार अभी नहीं डाला जा सकता।",
            ));
        }
        Outcome::Stay
    }

    /// Whether to stay up. A click somewhere else dismisses it, but only once it has had the
    /// keyboard: the moment between asking for it and getting it is not somebody leaving. Opened
    /// for a field, it asks for the front once more, unless the person has gone from there.
    pub fn stance(&mut self, focused: bool, in_front: bool) -> Stance {
        let left = self.target.is_none_or(Target::left);
        self.stance_with(focused, in_front, typing_watch::still_active(self.revision), left)
    }

    fn stance_with(&mut self, focused: bool, in_front: bool, active: bool, left: bool) -> Stance {
        if !active {
            return Stance::Dismiss;
        }
        if focused {
            self.had_focus = true;
            return Stance::Stay;
        }
        if self.had_focus {
            return Stance::Dismiss;
        }
        if in_front {
            return Stance::Stay;
        }
        if self.reply.is_some() && left {
            return Stance::Dismiss;
        }
        if std::mem::replace(&mut self.asked_for_front, true) { Stance::Stay } else { Stance::TakeFront }
    }

    /// Ends it, in the order Windows needs: the program it came from is given the keyboard back
    /// while this window still has the right to, then the text goes; the window closes after.
    pub fn leave(self, outcome: Outcome, launcher: isize) -> Option<After> {
        if let Outcome::Create(trigger) = outcome {
            return Some(After::Create { trigger, folder: self.folder });
        }
        // Also with nothing chosen: whoever pressed Escape goes on writing where they were.
        if let Some(target) = self.target {
            target.request_return(launcher);
        }
        let Outcome::Insert(text) = outcome else { return None };
        match self.reply {
            Some(reply) => {
                let _ = reply.send((text, launcher));
                None
            }
            None => self.target.map(|target| After::Write { target, text, launcher, revision: self.revision }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::yaml::model::SimpleMatch;
    use std::sync::mpsc::{Receiver, TryRecvError, channel};

    fn hit(trigger: &str, text: &str) -> Hit {
        let entry = SimpleMatch { trigger: trigger.into(), replace: text.into(), vars: vec![], label: None };
        Hit { entry: Some(entry), trigger: trigger.into(), name: None, preview: text.into(), live: false, folder: None }
    }

    #[test]
    fn a_folder_is_taken_and_what_is_made_there_is_its_own() {
        let mut entries = vec![hit("/a", "uno"), hit(";b", "dos")];
        entries[0].folder = Some("Clientes".into());
        let mut session = Session::search(Lang::Es, ";".into(), entries, None, None, 0);
        assert!(!session.take_folder());
        session.set_query("clien");
        assert_eq!((session.offered(), session.hit_count()), (Some("Clientes"), 0));
        assert!(session.take_folder());
        assert_eq!((session.folder(), session.offered(), session.query.as_str()), (Some("Clientes"), None, ""));
        assert_eq!(session.accept(), Outcome::Pick("/a".into()));
        session.set_query("dos");
        let chosen = session.accept();
        assert_eq!(chosen, Outcome::Create("/dos".into()), "with the prefix of the folder");
        session.let_folder_go();
        assert_eq!(session.accept(), Outcome::Pick(";b".into()), "what was typed stays");
        session.set_query("clien");
        session.take_folder();
        assert!(matches!(session.leave(chosen, 0), Some(After::Create { folder: Some(folder), .. }) if folder == "Clientes"));
    }

    fn over_a_field() -> (Session, Receiver<(String, isize)>) {
        let (reply, receive) = channel();
        let entries = vec![hit(";a", "uno"), hit(";b", "dos"), hit(";c", "tres")];
        (Session::search(Lang::Es, ";".into(), entries, Some(Target::nowhere()), Some(reply), 0), receive)
    }

    #[test]
    fn cancelling_or_leaving_a_form_discards_its_answers() {
        for escape in [true, false] {
            let (mut session, receive) = over_a_field();
            session.form = Some(Form { answers: vec!["demo".into()], ..Default::default() });
            session.had_focus = true;
            if !escape {
                assert_eq!(session.stance_with(false, false, true, false), Stance::Dismiss);
            }
            assert!(session.leave(Outcome::Dismiss, 0).is_none());
            assert_eq!(receive.try_recv(), Err(TryRecvError::Disconnected));
        }
    }

    #[test]
    fn what_is_chosen_goes_to_the_field_it_came_from_once() {
        let (mut session, receive) = over_a_field();
        assert!(session.go(false), "up from the first goes round to the last");
        assert!(session.go(true));
        assert!(!session.go(true));
        let chosen = session.accept();
        let chosen = session.settle(chosen, true);
        assert_eq!(chosen, Outcome::Insert("dos".into()));
        assert!(session.leave(chosen, 7).is_none());
        assert_eq!(receive.try_recv(), Ok(("dos".into(), 7)));
        assert_eq!(receive.try_recv(), Err(TryRecvError::Disconnected));
    }

    #[test]
    fn with_nowhere_to_write_it_says_so_and_stays() {
        let mut session = Session::search(Lang::Es, ";".into(), vec![hit(";a", "uno")], None, None, 0);
        let chosen = session.accept();
        assert_eq!(session.settle(chosen, true), Outcome::Stay);
        assert!(session.notice.is_some());
        assert_eq!(session.accept(), Outcome::Dismiss, "Enter closes the message");
        // A field that could not be tied to an answer is nowhere to write either.
        assert!(Session::search(Lang::Es, ";".into(), vec![], Some(Target::nowhere()), None, 0).target.is_none());
    }

    #[test]
    fn nothing_is_written_for_somebody_who_has_gone() {
        let (mut session, _receive) = over_a_field();
        assert_eq!(session.settle(Outcome::Insert("uno".into()), false), Outcome::Dismiss);
    }

    #[test]
    fn a_search_that_found_nothing_makes_its_trigger() {
        let (mut session, receive) = over_a_field();
        session.selected = 2;
        session.set_query("nada");
        assert_eq!(session.selected, 0);
        let chosen = session.accept();
        assert_eq!(chosen, Outcome::Create(";nada".into()));
        assert!(matches!(session.leave(chosen, 0), Some(After::Create { trigger, folder: None }) if trigger == ";nada"));
        assert_eq!(receive.try_recv(), Err(TryRecvError::Disconnected));
    }

    #[test]
    fn it_waits_for_the_keyboard_and_leaves_when_it_is_lost() {
        let (mut session, _receive) = over_a_field();
        assert_eq!(session.stance_with(false, false, true, false), Stance::TakeFront);
        assert_eq!(session.stance_with(false, false, true, false), Stance::Stay, "asked for once");
        assert_eq!(session.stance_with(true, true, true, false), Stance::Stay);
        assert_eq!(session.stance_with(false, false, true, false), Stance::Dismiss);

        let (mut session, _receive) = over_a_field();
        assert_eq!(session.stance_with(false, false, true, true), Stance::Dismiss, "gone from the field");
        let (mut session, _receive) = over_a_field();
        assert_eq!(session.stance_with(true, true, false, false), Stance::Dismiss, "paused meanwhile");
    }
}
