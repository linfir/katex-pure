use std::collections::HashMap;

use super::{Macro, builtins};

/// Macro definitions, with TeX's scoping by groups.
#[derive(Debug, Default)]
pub struct Namespace<'a> {
    current: HashMap<&'a str, Macro<'a>>,
    /// For each open group, the definitions to restore at its end.
    undo: Vec<HashMap<&'a str, Option<Macro<'a>>>>,
}

impl<'a> Namespace<'a> {
    pub fn begin_group(&mut self) {
        self.undo.push(HashMap::new());
    }

    pub fn end_group(&mut self) {
        let undo = self.undo.pop().expect("unbalanced groups");
        for (name, value) in undo {
            self.assign(name, value);
        }
    }

    pub fn end_groups(&mut self) {
        while !self.undo.is_empty() {
            self.end_group();
        }
    }

    pub fn get(&self, name: &str) -> Option<Macro<'a>> {
        self.current
            .get(name)
            .copied()
            .or_else(|| builtins::find(name))
    }

    pub fn has(&self, name: &str) -> bool {
        self.get(name).is_some()
    }

    /// Define a macro until the end of the group.
    /// `None` removes the definition, and uncovers the built-in one if there is one.
    pub fn set(&mut self, name: &'a str, value: Option<Macro<'a>>) {
        if let Some(undo) = self.undo.last_mut() {
            let current = &self.current;
            undo.entry(name)
                .or_insert_with(|| current.get(name).copied());
        }
        self.assign(name, value);
    }

    /// Define a macro in all groups.
    pub fn set_global(&mut self, name: &'a str, value: Option<Macro<'a>>) {
        for undo in &mut self.undo {
            undo.remove(name);
        }
        // In case it gets redefined locally in this group.
        if let Some(undo) = self.undo.last_mut() {
            undo.insert(name, value);
        }
        self.assign(name, value);
    }

    fn assign(&mut self, name: &'a str, value: Option<Macro<'a>>) {
        match value {
            Some(value) => self.current.insert(name, value),
            None => self.current.remove(name),
        };
    }
}
