//! The embedded Cedar engine behind the authorization interface.

use std::{collections::BTreeMap, str::FromStr};

use anyhow::{anyhow, bail, Context as _};
use cedar_policy::{
    Authorizer, Context, Decision, Entities, Entity, EntityId, EntityTypeName, EntityUid, PolicyId,
    PolicySet, Request, RestrictedExpression, Schema, ValidationMode, Validator,
};

use super::{Engine, EntityRef, Question, Value};

/// A schema and the policies that are strictly valid against it.
pub(super) struct Cedar {
    schema: Schema,
    policies: PolicySet,
}

impl Cedar {
    /// Refuses the whole set when anything in it is wrong: a policy that is left out could be the
    /// one that forbids.
    pub(super) fn load(schema: &str, policies: &str) -> anyhow::Result<Self> {
        let (schema, _warnings) =
            Schema::from_cedarschema_str(schema).context("the schema cannot be read")?;
        let parsed = PolicySet::from_str(policies).context("the policies cannot be read")?;
        if parsed.templates().next().is_some() {
            bail!("policy templates are not supported");
        }
        // The engine numbers the policies it reads. Each one is named by its @id instead.
        let mut named = PolicySet::new();
        for policy in parsed.policies() {
            let Some(id) = policy.annotation("id").filter(|id| !id.is_empty()) else {
                bail!("a policy has no @id: {policy}");
            };
            named
                .add(policy.new_id(PolicyId::new(id)))
                .with_context(|| format!("two policies have the @id \"{id}\""))?;
        }
        let result = Validator::new(schema.clone()).validate(&named, ValidationMode::Strict);
        if !result.validation_passed() {
            let errors: Vec<String> = result
                .validation_errors()
                .map(ToString::to_string)
                .collect();
            bail!("the policies are not valid: {}", errors.join("; "));
        }
        Ok(Self {
            schema,
            policies: named,
        })
    }
}

impl Engine for Cedar {
    fn decide(&self, question: &Question) -> anyhow::Result<bool> {
        let action = EntityRef::new("Action", &question.action);
        let context = Context::from_pairs(pairs(&question.context)?)?;
        // With the schema, an unknown action or a wrong kind of principal or resource is an error.
        let request = Request::new(
            uid(&question.principal)?,
            uid(&action)?,
            uid(&question.resource)?,
            context,
            Some(&self.schema),
        )?;
        let entities = question
            .entities
            .iter()
            .map(|entity| {
                Ok(Entity::new(
                    uid(&entity.uid)?,
                    pairs(&entity.attributes)?.into_iter().collect(),
                    entity.parents.iter().map(uid).collect::<Result<_, _>>()?,
                )?)
            })
            .collect::<anyhow::Result<Vec<_>>>()?;
        let entities = Entities::from_entities(entities, Some(&self.schema))?;

        let response = Authorizer::new().is_authorized(&request, &self.policies, &entities);
        // The engine skips a policy that fails and decides without it.
        if let Some(error) = response.diagnostics().errors().next() {
            return Err(anyhow!("a policy failed: {error}"));
        }
        Ok(response.decision() == Decision::Allow)
    }
}

fn uid(entity: &EntityRef) -> anyhow::Result<EntityUid> {
    let kind = EntityTypeName::from_str(&entity.kind)
        .with_context(|| format!("\"{}\" is not a kind of entity", entity.kind))?;
    Ok(EntityUid::from_type_name_and_id(
        kind,
        EntityId::new(&entity.id),
    ))
}

fn pairs(values: &BTreeMap<String, Value>) -> anyhow::Result<Vec<(String, RestrictedExpression)>> {
    values
        .iter()
        .map(|(name, value)| Ok((name.clone(), expression(value)?)))
        .collect()
}

fn expression(value: &Value) -> anyhow::Result<RestrictedExpression> {
    Ok(match value {
        Value::Bool(value) => RestrictedExpression::new_bool(*value),
        Value::Long(value) => RestrictedExpression::new_long(*value),
        Value::String(value) => RestrictedExpression::new_string(value.clone()),
        Value::Entity(entity) => RestrictedExpression::new_entity_uid(uid(entity)?),
        Value::Set(values) => RestrictedExpression::new_set(
            values
                .iter()
                .map(expression)
                .collect::<anyhow::Result<Vec<_>>>()?,
        ),
        Value::Record(values) => RestrictedExpression::new_record(pairs(values)?)?,
    })
}
