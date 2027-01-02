//! The kernel of Rukopys, Blank and Pechatka. It knows nothing of handwriting, forms or stamps.
//!
//! A [`Desk`] holds a [`State`] in slices, one for each [`Module`] that wants one, and a list of
//! [`Command`]s. A window, an agent and a test all do things the same way: with a [`Call`].
//! Modules never call each other; one reads what another has put in the state.
//!
//! The kernel keeps what every module needs: undo, a count of revisions, and a journal of who
//! changed what. Slow work is given back as a [`Job`], to be done after the desk is let go.
//!
//! A [`Host`] shares one desk between a window, through `desk.h`, and agents, through a socket.
mod abi;
pub mod fields;
pub mod files;
mod host;
pub use host::{ask, home, App, Host};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::{collections::BTreeMap, sync::Arc};

const MOST_UNDO: usize = 300;
const MOST_JOURNAL: usize = 200;
const KERNEL: &str = "desk";

/// What a command touches.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    /// Nothing.
    Read,
    /// The state; it can be undone.
    Change,
    /// Files.
    Outside,
}
/// What a module can do, described well enough for an agent that sees nothing else.
#[derive(Clone, Debug, Serialize)]
pub struct Command {
    /// Begins with the name of its module: `text_set`.
    pub name: &'static str,
    pub about: &'static str,
    /// A JSON Schema of its arguments.
    pub input: Value,
    pub effect: Effect,
}
/// Something to be done.
#[derive(Clone, Default, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Call {
    pub command: String,
    pub args: Value,
    /// Who asks: `person` or `agent`.
    pub by: String,
    /// Changes one after another in the same group are undone together, such as typing.
    pub group: Option<String>,
    /// Refuses a change if the desk has moved on from this revision.
    pub if_revision: Option<u64>,
}
#[derive(Clone, PartialEq, Debug)]
pub struct Picture {
    pub mime: &'static str,
    pub data: Vec<u8>,
}
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Reply {
    pub value: Value,
    pub pictures: Vec<Picture>,
}
impl From<Value> for Reply {
    fn from(value: Value) -> Self {
        Self {
            value,
            pictures: Vec::new(),
        }
    }
}
pub type Job = Box<dyn FnOnce() -> Result<Reply, String> + Send>;
pub enum Outcome {
    Now(Reply),
    /// Takes long and needs the desk no more.
    Later(Job),
}
impl Outcome {
    pub fn finish(self) -> Result<Reply, String> {
        match self {
            Self::Now(reply) => Ok(reply),
            Self::Later(job) => job(),
        }
    }
}
impl From<Value> for Outcome {
    fn from(value: Value) -> Self {
        Self::Now(value.into())
    }
}

/// The document: a slice for each module. Cheap to copy.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct State(BTreeMap<String, Arc<Value>>);
impl State {
    pub fn get(&self, slice: &str) -> &Value {
        self.0.get(slice).map_or(&Value::Null, |v| v)
    }
    /// A slice as the type its module keeps it in.
    pub fn read<T: for<'a> Deserialize<'a>>(&self, slice: &str) -> Result<T, String> {
        T::deserialize(self.get(slice)).map_err(|e| format!("{slice}: {e}"))
    }
    pub fn put(&mut self, slice: &str, value: impl Serialize) -> Result<(), String> {
        let value = serde_json::to_value(value).map_err(|e| e.to_string())?;
        self.0.insert(slice.into(), Arc::new(value));
        Ok(())
    }
    /// The whole document, for a file.
    pub fn to_json(&self) -> Value {
        let slices = self.0.iter();
        Value::Object(slices.map(|(k, v)| (k.clone(), (**v).clone())).collect())
    }
    /// Puts a document from a file in place of this one. Slices it does not have return to
    /// `clean`; slices of modules that are not here are kept as they are.
    pub fn replace(&mut self, slices: Map<String, Value>, clean: &State) {
        let mut next = clean.clone();
        for (name, value) in slices {
            next.0.insert(name, Arc::new(value));
        }
        *self = next;
    }
}

pub trait Module: Send {
    fn name(&self) -> &'static str;
    /// What its slice of a new document holds; none if it keeps nothing there.
    fn clean(&self) -> Option<Value> {
        None
    }
    /// Whether a slice, perhaps from a file by a stranger, is sound.
    fn check(&self, _slice: &Value) -> Result<(), String> {
        Ok(())
    }
    fn commands(&self) -> Vec<Command>;
    /// Anything a window may want to build its panels from.
    fn panel(&self) -> Value {
        Value::Null
    }
    fn call(&mut self, command: &str, args: Value, state: &mut State) -> Result<Outcome, String>;
}
/// Arguments of a command as its own type. Left out, they count as `{}`.
pub fn arguments<T: for<'a> Deserialize<'a>>(args: Value) -> Result<T, String> {
    let args = if args.is_null() { json!({}) } else { args };
    T::deserialize(args).map_err(|e| e.to_string())
}

#[derive(Clone, Debug, Serialize)]
pub struct Entry {
    pub revision: u64,
    pub by: String,
    pub command: String,
}
struct Past {
    state: State,
    group: Option<String>,
}
pub struct Desk {
    modules: Vec<Box<dyn Module>>,
    clean: State,
    state: State,
    undo: Vec<Past>,
    redo: Vec<State>,
    revision: u64,
    journal: Vec<Entry>,
}
impl Desk {
    /// Fails when modules are at odds: this is a fault of the program, not of its user.
    pub fn new(modules: Vec<Box<dyn Module>>) -> Result<Self, String> {
        let mut clean = State::default();
        let mut names = vec![KERNEL];
        let mut commands: Vec<&str> = Vec::new();
        for module in &modules {
            let name = module.name();
            if names.contains(&name) {
                return Err(format!("there are two modules called {name}"));
            }
            names.push(name);
            for command in module.commands() {
                let own = command.name.strip_prefix(name);
                if !own.is_some_and(|rest| rest.starts_with('_')) {
                    return Err(format!("{} must begin with {name}_", command.name));
                }
                if commands.contains(&command.name) {
                    return Err(format!("there are two commands called {}", command.name));
                }
                commands.push(command.name);
            }
            if let Some(slice) = module.clean() {
                module.check(&slice)?;
                clean.put(name, slice)?;
            }
        }
        Ok(Self {
            modules,
            state: clean.clone(),
            clean,
            undo: Vec::new(),
            redo: Vec::new(),
            revision: 0,
            journal: Vec::new(),
        })
    }
    pub fn state(&self) -> &State {
        &self.state
    }
    /// The state of a new document.
    pub fn clean(&self) -> &State {
        &self.clean
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    /// Every command there is, those of the kernel first.
    pub fn commands(&self) -> Vec<Command> {
        let nothing = json!({"type": "object", "properties": {}, "additionalProperties": false});
        let own = |name, about, input: &Value, effect| Command {
            name,
            about,
            input: input.clone(),
            effect,
        };
        let since = json!({"type": "object", "additionalProperties": false, "properties": {
            "since": {"type": "integer", "minimum": 0, "description": "Only changes after this revision"}}});
        let mut all = vec![
            own(
                "desk_state",
                "The whole document as JSON, its revision, and whether there is something to undo or redo.",
                &nothing,
                Effect::Read,
            ),
            own(
                "desk_journal",
                "Who changed what, oldest first: the person at the window or an agent. Look here before changing a document you have not touched for a while.",
                &since,
                Effect::Read,
            ),
            own("desk_undo", "Takes back the last change, whoever made it.", &nothing, Effect::Change),
            own("desk_redo", "Makes the change again that was taken back last.", &nothing, Effect::Change),
        ];
        all.extend(self.modules.iter().flat_map(|m| m.commands()));
        all
    }
    /// What windows build their panels from, by module.
    pub fn panels(&self) -> Value {
        let panels = self.modules.iter().map(|m| (m.name().into(), m.panel()));
        Value::Object(panels.filter(|(_, p)| !p.is_null()).collect())
    }
    /// Begins with a document from an earlier run; there is nothing before it to undo.
    pub fn begin(&mut self, slices: Map<String, Value>) -> Result<(), String> {
        let mut state = self.state.clone();
        state.replace(slices, &self.clean);
        self.check(&state)?;
        self.state = state;
        self.undo.clear();
        self.redo.clear();
        self.note("person", "begin");
        Ok(())
    }
    fn check(&self, state: &State) -> Result<(), String> {
        let mut keeps = self.modules.iter().filter(|m| m.clean().is_some());
        keeps.try_for_each(|m| m.check(state.get(m.name())))
    }
    fn commit(&mut self, state: State, group: Option<String>, by: &str, command: &str) {
        if state == self.state {
            return;
        }
        let old = std::mem::replace(&mut self.state, state);
        let goes_on = group.is_some()
            && self.redo.is_empty()
            && self.undo.last().is_some_and(|last| last.group == group);
        if !goes_on {
            self.undo.push(Past { state: old, group });
            if self.undo.len() > MOST_UNDO {
                self.undo.remove(0);
            }
        }
        self.redo.clear();
        self.note(by, command);
    }
    fn note(&mut self, by: &str, command: &str) {
        self.revision += 1;
        self.journal.push(Entry {
            revision: self.revision,
            by: if by.is_empty() { "person" } else { by }.into(),
            command: command.into(),
        });
        if self.journal.len() > MOST_JOURNAL {
            self.journal.remove(0);
        }
    }
    /// Does what is asked. A call that fails changes nothing.
    pub fn call(&mut self, call: Call) -> Result<Outcome, String> {
        let name = call.command.as_str();
        let Some(command) = self.commands().into_iter().find(|c| c.name == name) else {
            return Err(format!("there is no command \"{name}\""));
        };
        let moved = call.if_revision.filter(|&seen| seen != self.revision);
        if let (Some(seen), Effect::Change) = (moved, command.effect) {
            return Err(format!(
                "the document has changed since revision {seen}, it is at {}: read it again",
                self.revision
            ));
        }
        if name.starts_with("desk_") {
            return self.own(name, call.args, &call.by);
        }
        let mut state = self.state.clone();
        let module = self
            .modules
            .iter_mut()
            .find(|m| m.commands().iter().any(|c| c.name == name))
            .expect("listed");
        let outcome = module.call(name, call.args, &mut state)?;
        if command.effect == Effect::Change {
            self.check(&state)?;
            self.commit(state, call.group, &call.by, name);
        } else if state != self.state {
            return Err(format!("{name} changed the document without saying so"));
        }
        Ok(outcome)
    }
    fn own(&mut self, name: &str, args: Value, by: &str) -> Result<Outcome, String> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Since {
            #[serde(default)]
            since: u64,
        }
        match name {
            "desk_journal" => {
                let Since { since } = arguments(args)?;
                let new: Vec<_> = self.journal.iter().filter(|e| e.revision > since).collect();
                return Ok(json!({
                    "revision": self.revision,
                    "changes": new,
                    "can_undo": !self.undo.is_empty(),
                    "can_redo": !self.redo.is_empty(),
                })
                .into());
            }
            "desk_undo" => {
                let past = self.undo.pop().ok_or("there is nothing to undo")?;
                let now = std::mem::replace(&mut self.state, past.state);
                self.redo.push(now);
                self.note(by, name);
            }
            "desk_redo" => {
                let next = self.redo.pop().ok_or("there is nothing to redo")?;
                let state = std::mem::replace(&mut self.state, next);
                self.undo.push(Past { state, group: None });
                self.note(by, name);
            }
            _ => {
                return Ok(json!({
                    "revision": self.revision,
                    "document": self.state.to_json(),
                    "can_undo": !self.undo.is_empty(),
                    "can_redo": !self.redo.is_empty(),
                })
                .into())
            }
        }
        Ok(json!({"revision": self.revision}).into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A module that counts.
    struct Counter;
    impl Module for Counter {
        fn name(&self) -> &'static str {
            "count"
        }
        fn clean(&self) -> Option<Value> {
            Some(json!(0))
        }
        fn check(&self, slice: &Value) -> Result<(), String> {
            let small = slice.as_i64().is_some_and(|n| n < 10);
            small.then_some(()).ok_or("count is out of bounds".into())
        }
        fn commands(&self) -> Vec<Command> {
            let command = |name, effect| Command {
                name,
                about: "",
                input: json!({"type": "object"}),
                effect,
            };
            vec![
                command("count_add", Effect::Change),
                command("count_sly", Effect::Read),
            ]
        }
        fn call(&mut self, _: &str, args: Value, state: &mut State) -> Result<Outcome, String> {
            let sum = state.read::<i64>("count")? + args["n"].as_i64().unwrap_or(1);
            state.put("count", sum)?;
            Ok(json!(sum).into())
        }
    }
    fn desk() -> Desk {
        Desk::new(vec![Box::new(Counter)]).unwrap()
    }
    fn add(n: i64) -> Call {
        Call {
            command: "count_add".into(),
            args: json!({ "n": n }),
            ..Call::default()
        }
    }
    fn own(name: &str) -> Call {
        Call {
            command: name.into(),
            by: "agent".into(),
            ..Call::default()
        }
    }

    #[test]
    fn changes_are_undone_one_by_one_and_groups_together() {
        let mut desk = desk();
        desk.call(add(1)).unwrap();
        for _ in 0..3 {
            let group = Some("typing".into());
            desk.call(Call { group, ..add(2) }).unwrap();
        }
        assert_eq!(desk.state().get("count"), 7);
        desk.call(own("desk_undo")).unwrap();
        assert_eq!(desk.state().get("count"), 1);
        desk.call(own("desk_redo")).unwrap();
        assert_eq!(desk.state().get("count"), 7);
        desk.call(own("desk_undo")).unwrap();
        desk.call(own("desk_undo")).unwrap();
        assert_eq!(desk.state().get("count"), 0);
        assert!(desk.call(own("desk_undo")).is_err());
    }
    #[test]
    fn a_call_that_fails_changes_nothing() {
        let mut desk = desk();
        assert!(desk.call(add(50)).is_err());
        assert!(desk.call(own("count_sly")).is_err());
        assert!(desk.call(own("count_off")).is_err());
        assert_eq!((desk.revision(), desk.state().get("count")), (0, &json!(0)));
    }
    #[test]
    fn an_agent_sees_what_the_person_did_and_does_not_write_over_it() {
        let mut desk = desk();
        desk.call(add(1)).unwrap();
        let late = |if_revision| Call {
            if_revision: Some(if_revision),
            by: "agent".into(),
            ..add(1)
        };
        assert!(desk.call(late(0)).is_err());
        desk.call(late(1)).unwrap();
        let since = Call {
            args: json!({"since": 1}),
            ..own("desk_journal")
        };
        let journal = desk.call(since).and_then(Outcome::finish).unwrap().value;
        assert_eq!(journal["changes"].as_array().unwrap().len(), 1);
        assert_eq!(journal["changes"][0]["by"], "agent");
    }
    #[test]
    fn a_file_keeps_slices_of_modules_that_are_not_here() {
        let mut desk = desk();
        let file = json!({"count": 3, "stamps": ["a"]});
        desk.begin(file.as_object().unwrap().clone()).unwrap();
        assert_eq!(desk.state().to_json(), file);
        let bad = json!({"count": "many"});
        assert!(desk.begin(bad.as_object().unwrap().clone()).is_err());
        assert_eq!(desk.state().get("count"), 3);
    }
    #[test]
    fn modules_may_not_share_names() {
        assert!(Desk::new(vec![Box::new(Counter), Box::new(Counter)]).is_err());
    }
}
