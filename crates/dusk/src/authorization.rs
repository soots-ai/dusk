//! The one place that decides whether an action is allowed. The server asks [`Authorization`];
//! the engine behind it can be swapped. Everything that goes wrong is a deny.
//!
//! An action is a capability, such as `view` or `invite_person`, never the name of a role. Which
//! role has which capability is in [`roles`].

mod cedar;
pub(crate) mod roles;

use std::{
    collections::{BTreeMap, HashSet},
    fmt,
    sync::Arc,
    time::Duration,
};

use anyhow::{bail, Context};
use sha2::{Digest, Sha256};

/// How long the engine has for one decision.
const LIMIT: Duration = Duration::from_secs(2);

/// Names one entity: its kind, as the schema names it, and its id.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct EntityRef {
    pub(crate) kind: String,
    pub(crate) id: String,
}

impl EntityRef {
    pub(crate) fn new(kind: impl Into<String>, id: impl Into<String>) -> Self {
        Self {
            kind: kind.into(),
            id: id.into(),
        }
    }
}

impl fmt::Display for EntityRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}::{:?}", self.kind, self.id)
    }
}

/// The value of an attribute, or of a part of the context.
#[derive(Clone, Debug)]
pub(crate) enum Value {
    Bool(bool),
    Long(i64),
    String(String),
    Entity(EntityRef),
    Set(Vec<Value>),
    Record(BTreeMap<String, Value>),
}

/// An entity as it is now: what it belongs to and its attributes.
#[derive(Clone, Debug)]
pub(crate) struct Entity {
    pub(crate) uid: EntityRef,
    pub(crate) parents: Vec<EntityRef>,
    pub(crate) attributes: BTreeMap<String, Value>,
}

/// Whether `principal` may do `action` on `resource`.
#[derive(Clone, Debug)]
pub(crate) struct Question {
    pub(crate) principal: EntityRef,
    pub(crate) action: String,
    pub(crate) resource: EntityRef,
    pub(crate) context: BTreeMap<String, Value>,
    /// Every entity named above, and every entity those name in turn, loaded before asking.
    pub(crate) entities: Vec<Entity>,
}

impl Question {
    /// The first entity that is named but not given. The engine would decide as if it belonged
    /// to nothing, and a rule that forbids could stop matching.
    fn missing(&self) -> Option<&EntityRef> {
        let given: HashSet<&EntityRef> = self.entities.iter().map(|entity| &entity.uid).collect();
        let mut named = vec![&self.principal, &self.resource];
        let mut values: Vec<&Value> = self.context.values().collect();
        for entity in &self.entities {
            named.extend(&entity.parents);
            values.extend(entity.attributes.values());
        }
        while let Some(value) = values.pop() {
            match value {
                Value::Entity(entity) => named.push(entity),
                Value::Set(inner) => values.extend(inner),
                Value::Record(inner) => values.extend(inner.values()),
                Value::Bool(_) | Value::Long(_) | Value::String(_) => {}
            }
        }
        named.into_iter().find(|entity| !given.contains(entity))
    }
}

/// The answer to a [`Question`], with the version of the policies that gave it.
#[derive(Clone, Debug)]
pub(crate) struct Decision {
    allowed: bool,
    policy_version: String,
}

impl Decision {
    pub(crate) fn is_allowed(&self) -> bool {
        self.allowed
    }

    pub(crate) fn policy_version(&self) -> &str {
        &self.policy_version
    }
}

/// What decides behind the interface. `Ok(true)` alone allows.
pub(crate) trait Engine: Send + Sync + 'static {
    fn decide(&self, question: &Question) -> anyhow::Result<bool>;
}

/// The policy interface.
pub(crate) struct Authorization {
    engine: Arc<dyn Engine>,
    policy_version: String,
}

impl Authorization {
    /// Loads Cedar policies, each named by an `@id`, and checks them strictly against the
    /// schema, both in Cedar's own syntax. The version follows from the two texts.
    pub(crate) fn load(schema: &str, policies: &str) -> anyhow::Result<Self> {
        let engine = cedar::Cedar::load(schema, policies)?;
        Ok(Self::with_engine(engine, version(schema, policies)))
    }

    /// Puts another engine behind the interface.
    pub(crate) fn with_engine(engine: impl Engine, policy_version: impl Into<String>) -> Self {
        Self {
            engine: Arc::new(engine),
            policy_version: policy_version.into(),
        }
    }

    /// The version of the loaded policies, which every decision names.
    pub(crate) fn policy_version(&self) -> &str {
        &self.policy_version
    }

    pub(crate) async fn decide(&self, question: Question) -> Decision {
        let allowed = self.ask(question).await.unwrap_or_else(|error| {
            tracing::warn!(policy_version = %self.policy_version, "denied: {error:#}");
            false
        });
        Decision {
            allowed,
            policy_version: self.policy_version.clone(),
        }
    }

    async fn ask(&self, question: Question) -> anyhow::Result<bool> {
        if let Some(missing) = question.missing() {
            bail!("the entity {missing} is named but not given");
        }
        let engine = Arc::clone(&self.engine);
        // The engine cannot be interrupted: it runs aside, and a late answer is dropped.
        let answer = tokio::task::spawn_blocking(move || engine.decide(&question));
        tokio::time::timeout(LIMIT, answer)
            .await
            .context("the engine took too long")?
            .context("the engine stopped")?
    }
}

fn version(schema: &str, policies: &str) -> String {
    let mut hash = Sha256::new();
    // The length keeps text from moving between the two without a new version.
    hash.update((schema.len() as u64).to_be_bytes());
    hash.update(schema);
    hash.update(policies);
    hash.finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::sync::{mpsc, Mutex};
    use std::time::Instant;

    use super::*;

    const SCHEMA: &str = r#"
        entity Group in [Group];
        entity Person in [Group] { level: Long };
        entity Folder { locked: Bool };
        entity Record { owner: Person, folder: Folder };
        action view, edit_records, delete_records, invite_person
          appliesTo { principal: Person, resource: Record, context: { mfa: Bool } };
    "#;

    const POLICIES: &str = r#"
        @id("staff-view")
        permit(principal in Group::"staff", action == Action::"view", resource);
        @id("staff-edit")
        permit(principal in Group::"staff", action == Action::"edit_records", resource);
        @id("edit-owner-only")
        forbid(principal, action == Action::"edit_records", resource)
        unless { resource.owner == principal };
        @id("staff-delete")
        permit(principal in Group::"staff", action == Action::"delete_records", resource);
        @id("never-delete")
        forbid(principal, action == Action::"delete_records", resource);
    "#;

    const ALL: &str = r#"@id("all") permit(principal, action, resource);"#;

    fn entity(
        kind: &str,
        id: &str,
        parents: &[&str],
        attributes: impl IntoIterator<Item = (&'static str, Value)>,
    ) -> Entity {
        Entity {
            uid: EntityRef::new(kind, id),
            parents: parents
                .iter()
                .map(|p| EntityRef::new("Group", *p))
                .collect(),
            attributes: attributes
                .into_iter()
                .map(|(name, value)| (name.to_string(), value))
                .collect(),
        }
    }

    /// `person` asks to do `action` on the record `r`, which ann owns.
    fn question(person: &str, action: &str) -> Question {
        let ann = EntityRef::new("Person", "ann");
        let folder = EntityRef::new("Folder", "f");
        Question {
            principal: EntityRef::new("Person", person),
            action: action.to_string(),
            resource: EntityRef::new("Record", "r"),
            context: BTreeMap::from([("mfa".to_string(), Value::Bool(true))]),
            entities: vec![
                entity("Group", "staff", &[], []),
                entity("Group", "team", &["staff"], []),
                entity("Person", "ann", &["team"], [("level", Value::Long(1))]),
                entity("Person", "bob", &["team"], [("level", Value::Long(1))]),
                entity("Folder", "f", &[], [("locked", Value::Bool(false))]),
                entity(
                    "Record",
                    "r",
                    &[],
                    [
                        ("owner", Value::Entity(ann)),
                        ("folder", Value::Entity(folder)),
                    ],
                ),
            ],
        }
    }

    fn without(kind: &str, id: &str) -> Question {
        let mut question = question("ann", "view");
        let left_out = EntityRef::new(kind, id);
        question.entities.retain(|entity| entity.uid != left_out);
        question
    }

    async fn allows(policies: &str, question: Question) -> bool {
        let authorization = Authorization::load(SCHEMA, policies).expect("valid policies");
        authorization.decide(question).await.is_allowed()
    }

    fn refusal(policy: &str) -> String {
        match Authorization::load(SCHEMA, &format!("{POLICIES}\n{policy}")) {
            Ok(_) => panic!("loaded: {policy}"),
            Err(error) => format!("{error:#}"),
        }
    }

    #[tokio::test]
    async fn a_permitted_action_is_allowed() {
        assert!(allows(POLICIES, question("ann", "view")).await);
    }

    #[tokio::test]
    async fn a_forbidden_action_is_denied() {
        assert!(!allows(POLICIES, question("ann", "delete_records")).await);
    }

    #[tokio::test]
    async fn an_action_no_policy_matches_is_denied() {
        assert!(!allows(POLICIES, question("ann", "invite_person")).await);
    }

    #[tokio::test]
    async fn a_forbid_overrides_a_permit_unless_its_clause_holds() {
        assert!(allows(POLICIES, question("ann", "edit_records")).await);
        assert!(!allows(POLICIES, question("bob", "edit_records")).await);
    }

    #[test]
    fn a_policy_that_cannot_be_read_is_refused() {
        refusal(r#"@id("bad") permit(principal, action, resource"#);
    }

    #[test]
    fn a_policy_that_does_not_fit_the_schema_is_refused() {
        for condition in ["principal.nope", r#"principal.level == "high""#] {
            refusal(&format!(
                r#"@id("bad") permit(principal, action, resource) when {{ {condition} }};"#
            ));
        }
    }

    #[test]
    fn a_policy_with_an_unknown_action_is_refused() {
        refusal(r#"@id("bad") permit(principal, action == Action::"fly", resource);"#);
    }

    #[test]
    fn a_policy_without_an_id_of_its_own_is_refused() {
        for policy in [
            "permit(principal, action, resource);",
            r#"@id("") permit(principal, action, resource);"#,
            r#"@id("staff-view") permit(principal, action, resource);"#,
            r#"@id("slot") permit(principal == ?principal, action, resource);"#,
        ] {
            refusal(policy);
        }
    }

    #[tokio::test]
    async fn an_unknown_action_is_denied() {
        assert!(allows(ALL, question("ann", "view")).await);
        assert!(!allows(ALL, question("ann", "fly")).await);
    }

    #[tokio::test]
    async fn a_missing_entity_is_denied() {
        for (kind, id) in [
            ("Person", "ann"),
            ("Record", "r"),
            ("Group", "team"),
            ("Group", "staff"),
            ("Folder", "f"),
        ] {
            assert!(!allows(ALL, without(kind, id)).await, "{kind} {id}");
        }
    }

    #[tokio::test]
    async fn an_entity_or_context_that_does_not_fit_the_schema_is_denied() {
        let mut no_context = question("ann", "view");
        no_context.context.clear();
        assert!(!allows(ALL, no_context).await);
        let mut no_attribute = question("ann", "view");
        no_attribute.entities[2].attributes.clear();
        assert!(!allows(ALL, no_attribute).await);
    }

    #[tokio::test]
    async fn an_engine_error_is_denied() {
        let overflow = r#"@id("overflow") forbid(principal, action, resource)
            when { principal.level + 9223372036854775807 > 0 };"#;
        assert!(!allows(&format!("{ALL}{overflow}"), question("ann", "view")).await);

        struct Fails;
        impl Engine for Fails {
            fn decide(&self, _: &Question) -> anyhow::Result<bool> {
                bail!("broken")
            }
        }
        let authorization = Authorization::with_engine(Fails, "test");
        assert!(!authorization
            .decide(question("ann", "view"))
            .await
            .is_allowed());
    }

    #[tokio::test]
    async fn a_decision_that_times_out_is_denied() {
        /// Allows, but only after the test lets go.
        struct Slow(Mutex<mpsc::Receiver<()>>);
        impl Engine for Slow {
            fn decide(&self, _: &Question) -> anyhow::Result<bool> {
                let held = self.0.lock().expect("one question");
                let _ = held.recv_timeout(Duration::from_secs(30));
                Ok(true)
            }
        }
        let (hold, held) = mpsc::channel();
        let authorization = Authorization::with_engine(Slow(Mutex::new(held)), "test");
        let asked = Instant::now();
        let decision = authorization.decide(question("ann", "view")).await;
        assert!(!decision.is_allowed());
        assert!(asked.elapsed() < Duration::from_secs(5));
        drop(hold);
    }

    #[tokio::test]
    async fn every_decision_names_the_version_of_its_policies() {
        let authorization = Authorization::load(SCHEMA, POLICIES).expect("valid policies");
        let allow = authorization.decide(question("ann", "view")).await;
        assert_eq!(allow.policy_version(), authorization.policy_version());
        let deny = authorization
            .decide(question("ann", "delete_records"))
            .await;
        let failed = authorization.decide(without("Person", "ann")).await;
        assert!(!allow.policy_version().is_empty());
        assert_eq!(allow.policy_version(), deny.policy_version());
        assert_eq!(allow.policy_version(), failed.policy_version());

        let other = Authorization::load(SCHEMA, ALL).expect("valid policies");
        let decision = other.decide(question("ann", "view")).await;
        assert_ne!(allow.policy_version(), decision.policy_version());
    }
}
