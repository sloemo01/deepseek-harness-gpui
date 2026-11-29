use std::{collections::BTreeMap, rc::Rc};

use super::catalog::BuiltinCommand;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    Cold,
    Pending,
    Ready,
    Failed,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Pull {
    pub session_id: String,
    epoch: u64,
}

struct Entry<C, E> {
    status: Status,
    epoch: u64,
    commands: Rc<[C]>,
    failure: Option<E>,
}

impl<C, E> Default for Entry<C, E> {
    fn default() -> Self {
        Self {
            status: Status::Cold,
            epoch: 0,
            commands: Rc::from([]),
            failure: None,
        }
    }
}

pub trait Descriptor {
    fn name(&self) -> &str;
    fn definition_id(&self) -> Option<&str>;
}

impl<T: Descriptor + ?Sized> Descriptor for &T {
    fn name(&self) -> &str {
        (*self).name()
    }

    fn definition_id(&self) -> Option<&str> {
        (*self).definition_id()
    }
}

impl<T: Descriptor + ?Sized> Descriptor for Rc<T> {
    fn name(&self) -> &str {
        self.as_ref().name()
    }

    fn definition_id(&self) -> Option<&str> {
        self.as_ref().definition_id()
    }
}

pub struct Directory<C, E> {
    entries: BTreeMap<String, Entry<C, E>>,
}

impl<C, E> Default for Directory<C, E> {
    fn default() -> Self {
        Self {
            entries: BTreeMap::new(),
        }
    }
}

impl<C, E> Directory<C, E> {
    pub fn status(&self, session: &str) -> Status {
        self.entries
            .get(session)
            .map_or(Status::Cold, |entry| entry.status)
    }

    pub fn snapshot(&self, session: &str) -> Option<Rc<[C]>> {
        let entry = self.entries.get(session)?;
        (entry.status == Status::Ready).then(|| entry.commands.clone())
    }

    pub fn last_error(&self, session: &str) -> Option<&E> {
        self.entries.get(session)?.failure.as_ref()
    }

    pub fn warm(&mut self, session: &str) -> Option<Pull> {
        matches!(self.status(session), Status::Cold | Status::Failed).then(|| self.refresh(session))
    }

    pub fn refresh(&mut self, session: &str) -> Pull {
        self.begin(session, false)
    }

    pub fn reset_session(&mut self, session: &str) -> Pull {
        self.begin(session, true)
    }

    pub fn invalidate_all(&mut self) -> Vec<Pull> {
        self.refresh_all(false)
    }

    pub fn reset_connected(&mut self) -> Vec<Pull> {
        self.refresh_all(true)
    }

    pub fn settle(&mut self, pull: Pull, result: Result<Vec<C>, E>) -> bool {
        let Some(entry) = self.entries.get_mut(&pull.session_id) else {
            return false;
        };
        if pull.epoch != entry.epoch {
            return false;
        }
        match result {
            Ok(commands) => {
                entry.commands = commands.into();
                entry.status = Status::Ready;
                entry.failure = None;
            }
            Err(error) => {
                entry.commands = Rc::from([]);
                entry.status = Status::Failed;
                entry.failure = Some(error);
            }
        }
        true
    }

    fn begin(&mut self, session: &str, hard: bool) -> Pull {
        let entry = self.entries.entry(session.into()).or_default();
        if hard {
            entry.commands = Rc::from([]);
            entry.failure = None;
        }
        if hard || entry.status != Status::Ready {
            entry.status = Status::Pending;
        }
        entry.epoch += 1;
        Pull {
            session_id: session.into(),
            epoch: entry.epoch,
        }
    }

    fn refresh_all(&mut self, hard: bool) -> Vec<Pull> {
        let sessions: Vec<_> = self.entries.keys().cloned().collect();
        sessions
            .iter()
            .map(|session| self.begin(session, hard))
            .collect()
    }
}

/// Oracle `resolveCommand`: exact registered spellings win first, then the
/// English and Simplified Chinese first-party aliases select their stable
/// definition ids. Aliases never override an exact scoped command name.
pub fn resolve_command<'a, C: Descriptor>(spelling: &str, commands: &'a [C]) -> Option<&'a C> {
    if let Some(exact) = commands.iter().find(|row| row.name() == spelling) {
        return Some(exact);
    }
    let builtin = BuiltinCommand::ALL
        .into_iter()
        .find(|command| command.resolver_tokens().contains(&spelling))?;
    commands
        .iter()
        .find(|row| row.definition_id() == Some(builtin.definition_id()))
}

impl<C: Descriptor, E> Directory<C, E> {
    /// Synchronous oracle lookup over one session's ready catalog.
    pub fn resolve<'a>(&'a self, session: &str, spelling: &str) -> Option<&'a C> {
        let entry = self.entries.get(session)?;
        if entry.status != Status::Ready {
            return None;
        }
        resolve_command(spelling, &entry.commands)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn soft_refresh_serves_ready_catalog_but_hard_refresh_fences_old_pulls() {
        let mut dir = Directory::<&str, &str>::default();
        let first = dir.warm("first").unwrap();
        assert!(dir.warm("first").is_none());
        assert!(dir.settle(first, Ok(vec!["initial"])));
        let refresh = dir.invalidate_all().pop().unwrap();
        assert_eq!(&*dir.snapshot("first").unwrap(), ["initial"]);
        let replacement = dir.reset_session("first");
        assert!(dir.snapshot("first").is_none());
        assert!(!dir.settle(refresh, Ok(vec!["stale"])));
        assert!(dir.settle(replacement, Err("offline")));
        assert_eq!(dir.status("first"), Status::Failed);
        assert_eq!(dir.last_error("first"), Some(&"offline"));
        assert_eq!(dir.status("second"), Status::Cold);
    }

    struct TestDescriptor {
        name: &'static str,
        definition_id: Option<&'static str>,
    }

    impl Descriptor for TestDescriptor {
        fn name(&self) -> &str {
            self.name
        }

        fn definition_id(&self) -> Option<&str> {
            self.definition_id
        }
    }

    #[test]
    fn resolve_command_exact_names_precede_localized_builtin_aliases() {
        let rows = vec![
            TestDescriptor {
                name: "目标",
                definition_id: None,
            },
            TestDescriptor {
                name: "renamed-goal",
                definition_id: Some("@deepseek-ai/dsh-command-goal"),
            },
        ];
        assert_eq!(resolve_command("目标", &rows).unwrap().name, "目标");
        assert_eq!(resolve_command("goal", &rows).unwrap().name, "renamed-goal");
        assert!(resolve_command("objectif", &rows).is_none());
        let unshadowed = vec![TestDescriptor {
            name: "renamed-goal",
            definition_id: Some("@deepseek-ai/dsh-command-goal"),
        }];
        assert_eq!(
            resolve_command("目标", &unshadowed).unwrap().name,
            "renamed-goal"
        );
    }
}
