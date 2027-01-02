//! What the signed in person may do, as the server says it. The client only uses it to decide what
//! to draw: the server asks again for every action. See `docs/components.md`.

use leptos::prelude::*;

/// A capability that a control can take. A control for a new action adds the server's one here.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Capability {
    InvitePerson,
    ReadSecurityEvents,
    ManagePacks,
    EditRecords,
    ManageSecurity,
    ReadProcedureHistory,
    ManageProcedure,
    ManagePeople,
    AskManagement,
    AcceptRisk,
}

impl Capability {
    /// The one with the server's `key`. `None`: no control takes it.
    fn from_key(key: &str) -> Option<Self> {
        match key {
            "invite_person" => Some(Self::InvitePerson),
            "read_security_events" => Some(Self::ReadSecurityEvents),
            "manage_packs" => Some(Self::ManagePacks),
            "edit_records" => Some(Self::EditRecords),
            "manage_security" => Some(Self::ManageSecurity),
            "read_procedure_history" => Some(Self::ReadProcedureHistory),
            "manage_procedure" => Some(Self::ManageProcedure),
            "manage_people" => Some(Self::ManagePeople),
            "ask_management" => Some(Self::AskManagement),
            "accept_risk" => Some(Self::AcceptRisk),
            _ => None,
        }
    }
}

/// The capabilities of the signed in person, once the server has said them.
#[derive(Clone, Copy)]
pub struct Capabilities(RwSignal<Option<Vec<Capability>>>);

impl Capabilities {
    pub fn new() -> Self {
        Self(RwSignal::new(None))
    }

    /// Takes the keys of the server's answer. `None`: there is no answer.
    pub fn answered(self, keys: Option<&[String]>) {
        self.0.set(keys.map(|keys| {
            keys.iter()
                .filter_map(|key| Capability::from_key(key))
                .collect()
        }));
    }

    /// Whether the server has said what the person may do.
    pub fn known(self) -> bool {
        self.0.with(Option::is_some)
    }

    /// Whether the person may do what takes `needed`, which may be nothing. `None`: the server
    /// has not said.
    pub fn allows(self, needed: Option<Capability>) -> Option<bool> {
        match needed {
            None => Some(true),
            Some(needed) => self
                .0
                .with(|held| held.as_ref().map(|held| held.contains(&needed))),
        }
    }
}

/// Whether a control that takes `needed` is rendered: it takes nothing, or the server has said
/// that the person has it.
pub fn permitted(needed: Option<Capability>) -> Memo<bool> {
    let person = use_context::<Capabilities>();
    Memo::new(move |_| {
        needed.is_none() || person.is_some_and(|person| person.allows(needed) == Some(true))
    })
}
