//! The catalog: every key that a procedure pack may name. A record type, rule, work area kind or
//! variable exists by being listed here, and the capabilities are those of the table of roles.
//! See docs/catalog.md.

use std::collections::BTreeSet;

use serde::Serialize;

use crate::authorization::roles;

/// The second number grows when a key is added. A published key is only taken out, or changes its
/// meaning, with a new first number.
const VERSION: &str = "1.0.0";

#[derive(Serialize)]
pub(crate) struct Catalog {
    version: &'static str,
    record_types: &'static [RecordType],
    rules: &'static [Rule],
    work_area_kinds: &'static [WorkAreaKind],
    variables: &'static [Value],
    capabilities: BTreeSet<&'static str>,
}

pub(crate) fn catalog() -> Catalog {
    Catalog {
        version: VERSION,
        record_types: RECORD_TYPES,
        rules: RULES,
        work_area_kinds: WORK_AREA_KINDS,
        variables: VARIABLES,
        capabilities: roles::capabilities(),
    }
}

#[derive(Serialize)]
struct RecordType {
    name: &'static str,
    prefill: bool,
    /// Whether the database has a table for records of this type.
    table: bool,
    fields: &'static [Value],
    relations: &'static [Relation],
}

#[derive(Serialize)]
struct Relation {
    name: &'static str,
    record_type: &'static str,
}

#[derive(Serialize)]
struct Rule {
    name: &'static str,
    settings: &'static [Value],
}

#[derive(Serialize)]
struct WorkAreaKind {
    name: &'static str,
}

/// A field of a record, a setting of a rule or a variable of a template.
#[derive(Serialize)]
struct Value {
    name: &'static str,
    #[serde(rename = "type")]
    kind: Type,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
enum Type {
    Text,
    LongText,
    Number,
    Date,
    Boolean,
    Choice,
    Person,
    /// The name of a record type of this catalog.
    #[serde(rename = "record_type")]
    Record,
    /// The name of a field of that record type.
    Field,
    FieldList,
    /// A key that the pack gives to something of its own.
    Key,
    KeyList,
    RuleList,
}

const fn value(name: &'static str, kind: Type) -> Value {
    Value { name, kind }
}

const fn to(name: &'static str, record_type: &'static str) -> Relation {
    Relation { name, record_type }
}

/// A record type whose table does not exist yet, and that cannot be prefilled.
const fn planned(
    name: &'static str,
    fields: &'static [Value],
    relations: &'static [Relation],
) -> RecordType {
    RecordType {
        name,
        prefill: false,
        table: false,
        fields,
        relations,
    }
}

/// The inventory records have these fields, whatever their type.
const INVENTORY: &[Value] = &[
    value("name", Type::Text),
    value("responsible_person", Type::Person),
    value("criticality", Type::Choice),
    value("note", Type::LongText),
];

const RECORD_TYPES: &[RecordType] = &[
    RecordType {
        prefill: true,
        ..planned(
            "supplier",
            &[
                value("name", Type::Text),
                value("service", Type::Text),
                value("responsible_person", Type::Person),
                value("criticality", Type::Choice),
                value("accounts_and_rights", Type::LongText),
                value("second_step", Type::Choice),
                value("incident_contact", Type::Text),
                value("notice_hours", Type::Number),
                value("last_confirmed", Type::Date),
                value("note", Type::LongText),
            ],
            &[
                to("contracts", "contract"),
                to("access_accounts", "access_account"),
                to("risks", "risk"),
                to("evidence", "evidence"),
            ],
        )
    },
    planned(
        "system",
        INVENTORY,
        &[
            to("suppliers", "supplier"),
            to("data_items", "data_item"),
            to("data_map_entry", "data_map_entry"),
            to("ops_profile", "ops_profile"),
            to("access_accounts", "access_account"),
            to("risks", "risk"),
        ],
    ),
    planned(
        "operation",
        INVENTORY,
        &[
            to("systems", "system"),
            to("suppliers", "supplier"),
            to("data_items", "data_item"),
            to("risks", "risk"),
        ],
    ),
    planned(
        "data_item",
        INVENTORY,
        &[to("systems", "system"), to("risks", "risk")],
    ),
    planned(
        "data_map_entry",
        &[
            value("personal_data", Type::Text),
            value("data_subjects", Type::Choice),
            value("volume", Type::Text),
            value("access", Type::Text),
            value("recipients", Type::Text),
            value("checked_on", Type::Date),
            value("retention_period", Type::Choice),
            value("retention_reason", Type::Text),
            value("cleanup_method", Type::Choice),
            value("retention_set_by", Type::Text),
            value("real_data_in_tests", Type::Choice),
            value("test_data_cleanup", Type::Choice),
        ],
        &[to("system", "system")],
    ),
    planned(
        "ops_profile",
        &[
            value("logs_kept", Type::Choice),
            value("logs_obtainable", Type::Choice),
            value("warning_recipient", Type::Text),
            value("watched_outside_hours", Type::Choice),
            value("max_downtime", Type::Choice),
            value("backup_frequency", Type::Choice),
            value("erase_proof_copy", Type::Choice),
            value("restore_tested_on", Type::Date),
            value("restore_hours", Type::Number),
        ],
        &[to("system", "system")],
    ),
    planned(
        "contract",
        &[
            value("party_name", Type::Text),
            value("notice_hours", Type::Number),
            value("source", Type::Text),
        ],
        &[to("supplier", "supplier")],
    ),
    planned(
        "access_account",
        &[
            value("name", Type::Text),
            value("kind", Type::Choice),
            value("responsible_person", Type::Person),
            value("status", Type::Choice),
            value("status_changed_by", Type::Person),
            value("status_changed_on", Type::Date),
            value("note", Type::LongText),
        ],
        &[to("supplier", "supplier"), to("system", "system")],
    ),
    RecordType {
        table: true,
        ..planned(
            "risk",
            &[
                value("title", Type::Text),
                value("responsible_person", Type::Person),
                value("likelihood", Type::Choice),
                value("impact", Type::Choice),
                value("reason", Type::LongText),
                value("treatment", Type::Choice),
            ],
            &[
                to("suppliers", "supplier"),
                to("systems", "system"),
                to("operations", "operation"),
                to("data_items", "data_item"),
                to("safeguards", "safeguard"),
            ],
        )
    },
    planned(
        "safeguard",
        &[
            value("title", Type::Text),
            value("area", Type::Choice),
            value("criterion", Type::LongText),
        ],
        &[to("risks", "risk"), to("evidence", "evidence")],
    ),
    planned(
        "evidence",
        &[
            value("title", Type::Text),
            value("kind", Type::Choice),
            value("link", Type::Text),
            value("source", Type::Text),
            value("recorded_on", Type::Date),
            value("recorded_by", Type::Person),
            value("verification", Type::Choice),
        ],
        &[
            to("supplier", "supplier"),
            to("system", "system"),
            to("safeguards", "safeguard"),
        ],
    ),
    planned(
        "exercise",
        &[
            value("kind", Type::Choice),
            value("run_on", Type::Date),
            value("participants", Type::Text),
            value("findings", Type::LongText),
        ],
        &[to("risks", "risk")],
    ),
    planned(
        "call_list_entry",
        &[
            value("contact_for", Type::Text),
            value("name", Type::Text),
            value("phone", Type::Text),
            value("also_reachable_via", Type::Text),
            value("customer_number", Type::Text),
        ],
        &[to("supplier", "supplier")],
    ),
    planned(
        "incident_role",
        &[
            value("title", Type::Text),
            value("person_name", Type::Text),
            value("deputy_name", Type::Text),
        ],
        &[],
    ),
    planned(
        "outside_help",
        &[
            value("party", Type::Text),
            value("purpose", Type::Text),
            value("contact", Type::Text),
            value("response_time", Type::Text),
            value("costs", Type::Text),
        ],
        &[to("supplier", "supplier")],
    ),
    planned(
        "insurance_policy",
        &[
            value("has_insurance", Type::Choice),
            value("call_first", Type::Text),
            value("covered", Type::Text),
            value("conditions", Type::LongText),
        ],
        &[],
    ),
    planned(
        "legal_memo",
        &[
            value("gdpr_role", Type::LongText),
            value("security_act_reason", Type::LongText),
            value("security_act_conclusion", Type::Choice),
            value("other_requirements", Type::LongText),
            value("breach_reporter", Type::Text),
            value("checked_by", Type::Text),
        ],
        &[],
    ),
    planned(
        "security_owner",
        &[value("responsible_person", Type::Person)],
        &[],
    ),
    planned(
        "playbook_adaptation",
        &[
            value("playbook", Type::Choice),
            value("adapted", Type::Boolean),
        ],
        &[to("systems", "system")],
    ),
];

const RULES: &[Rule] = &[
    Rule {
        name: "manual",
        settings: &[],
    },
    Rule {
        name: "record_count",
        settings: &[
            value("record_type", Type::Record),
            value("minimum", Type::Number),
        ],
    },
    Rule {
        name: "records_complete",
        settings: &[
            value("record_type", Type::Record),
            value("fields", Type::FieldList),
        ],
    },
    Rule {
        name: "records_confirmed",
        settings: &[
            value("record_type", Type::Record),
            value("within_months", Type::Number),
        ],
    },
    Rule {
        name: "field_date_within",
        settings: &[
            value("record_type", Type::Record),
            value("field", Type::Field),
            value("months", Type::Number),
        ],
    },
    Rule {
        name: "questions_answered",
        settings: &[value("questions", Type::KeyList)],
    },
    Rule {
        name: "confirmation_given",
        settings: &[value("confirmation", Type::Key)],
    },
    Rule {
        name: "decision_agreed",
        settings: &[value("decision", Type::Key)],
    },
    Rule {
        name: "all_of",
        settings: &[value("rules", Type::RuleList)],
    },
    Rule {
        name: "any_of",
        settings: &[value("rules", Type::RuleList)],
    },
];

const fn area(name: &'static str) -> WorkAreaKind {
    WorkAreaKind { name }
}

const WORK_AREA_KINDS: &[WorkAreaKind] = &[
    area("call_list"),
    area("questions"),
    area("data_map"),
    area("supplier_sheet"),
    area("account_cleanup"),
    area("notification_deadlines"),
    area("legal_memo"),
    area("incident_roles"),
    area("outside_help"),
    area("insurance"),
    area("playbooks"),
    area("exercises"),
    area("improvement_points"),
    area("retention"),
    area("operations"),
    area("security_owner"),
    area("risk_register"),
    area("rhythm"),
    area("note"),
];

const VARIABLES: &[Value] = &[
    value("organization_name", Type::Text),
    value("sponsor_name", Type::Text),
    value("current_person_name", Type::Text),
    value("today", Type::Date),
    value("started_on", Type::Date),
    value("report_due_on", Type::Date),
    value("pack_version", Type::Text),
];

#[cfg(test)]
mod tests;
