//! Search and filters over 200 events on a PostgreSQL of its own.

use uuid::Uuid;

use super::*;
use crate::{registry::tests::Postgres17, security_events};

const PEOPLE: [&str; 4] = [
    "ann@example.test",
    "ben@example.test",
    "cas@example.test",
    "dee@example.test",
];
/// Two keys that the program records, and the denial of a capability.
const KEYS: [&str; 3] = [
    security_events::INVITATION_SENT,
    security_events::PERSON_SIGNED_IN,
    "read_security_events",
];

/// Event n of 1 to 200: the person is n mod 4, the action n mod 3, and each day of 1 to 20
/// November 2026 has ten.
async fn insert(connection: &mut PgConnection) {
    let mut ids = Vec::new();
    for email in PEOPLE {
        let id: Uuid = sqlx::query_scalar(
            "INSERT INTO person (email, status) VALUES ($1, 'active') RETURNING id",
        )
        .bind(email)
        .fetch_one(&mut *connection)
        .await
        .unwrap();
        ids.push(id);
    }
    for n in 1..=200_i64 {
        let key = KEYS[n as usize % 3];
        let named = match n % 25 {
            0 => format!("item-{n} Blue Harbor"),
            _ => format!("item-{n}"),
        };
        let content = match key {
            "read_security_events" => format!(r#"{{"item":"{named}","outcome":"denied"}}"#),
            _ => format!(r#"{{"item":"{named}"}}"#),
        };
        sqlx::query(
            "INSERT INTO security_event VALUES ($1, \
             timestamptz '2026-11-01 12:00Z' + make_interval(days => $2, mins => $3), \
             $4, NULL, $5, '', '', '', int8send($1))",
        )
        .bind(n)
        .bind((n as i32 - 1) / 10)
        .bind((n as i32 - 1) % 10)
        .bind(ids[n as usize % 4])
        .bind(key)
        .execute(&mut *connection)
        .await
        .unwrap();
        sqlx::query("INSERT INTO security_event_payload VALUES ($1, $2)")
            .bind(n)
            .bind(content)
            .execute(&mut *connection)
            .await
            .unwrap();
    }
}

/// The numbers of the events that `query` gives, in its order.
fn numbers(all: &[Entry], query: &str) -> Vec<i64> {
    let listed = list_of(all.to_vec(), &Wanted::parse(query).expect(query));
    assert_eq!(listed.total, 200, "{query}");
    listed.events.iter().map(|entry| entry.sequence).collect()
}

/// The numbers from 200 down that `keep` takes: newest first.
fn newest(keep: impl Fn(i64) -> bool) -> Vec<i64> {
    (1..=200).rev().filter(|&n| keep(n)).collect()
}

#[tokio::test]
async fn search_and_filters_return_exactly_the_matching_events_of_200() {
    let postgres = Postgres17::start().await;
    let mut connection = postgres.connect().await;
    insert(&mut connection).await;
    let all = read(&mut connection).await.unwrap();

    assert_eq!(numbers(&all, ""), newest(|_| true));
    assert_eq!(
        numbers(&all, "person=ann%40example.test"),
        newest(|n| n % 4 == 0)
    );
    for (action, rest) in [("invitation.sent", 0), ("person.signed_in", 1), (DENIED, 2)] {
        let query = format!("action={action}");
        assert_eq!(numbers(&all, &query), newest(|n| n % 3 == rest), "{query}");
    }
    assert_eq!(
        numbers(&all, "from=2026-11-05&to=2026-11-07"),
        newest(|n| (41..=70).contains(&n))
    );
    assert_eq!(numbers(&all, "from=2026-11-20"), newest(|n| n >= 191));
    assert_eq!(numbers(&all, "to=2026-11-01"), newest(|n| n <= 10));

    assert_eq!(numbers(&all, "search=bLUE+harBOR"), newest(|n| n % 25 == 0));
    assert_eq!(numbers(&all, "search=item-137"), [137]);
    for literal in ["search=%25", "search=_", "search=%5C", "search=no-such"] {
        assert_eq!(numbers(&all, literal), Vec::<i64>::new(), "{literal}");
    }
    // The words that show are found, in the language of the page, and keys are not.
    assert_eq!(
        numbers(&all, "search=action+denied"),
        newest(|n| n % 3 == 2)
    );
    assert_eq!(
        numbers(&all, "search=actie+geweigerd&lang=nl"),
        newest(|n| n % 3 == 2)
    );
    assert_eq!(numbers(&all, "search=signed_in"), Vec::<i64>::new());

    assert_eq!(
        numbers(
            &all,
            "person=ann%40example.test&action=invitation.sent&from=2026-11-05&to=2026-11-07"
        ),
        [60, 48]
    );
    assert_eq!(
        numbers(&all, "person=ann%40example.test&search=blue+harbor"),
        [200, 100]
    );

    // By who, both ways, with the newest first among those of one person.
    let by_person = |people: [i64; 4]| -> Vec<i64> {
        people
            .into_iter()
            .flat_map(|rest| newest(|n| n % 4 == rest))
            .collect()
    };
    assert_eq!(numbers(&all, "sort=who&order=asc"), by_person([0, 1, 2, 3]));
    assert_eq!(
        numbers(&all, "sort=who&order=desc"),
        by_person([3, 2, 1, 0])
    );
    assert_eq!(
        numbers(&all, "sort=when&order=asc"),
        (1..=200).collect::<Vec<_>>()
    );
}

#[test]
fn a_parameter_that_cannot_be_used_is_refused() {
    for query in ["from=today", "to=2026-02-30", "sort=sequence", "order=up"] {
        assert!(Wanted::parse(query).is_err(), "{query}");
    }
}

#[test]
fn every_capability_has_words_in_both_languages() {
    for language in ["en", "nl"] {
        for capability in crate::authorization::roles::capabilities() {
            let key = format!("events.capability.{capability}");
            assert!(
                !Words::of(language).get(&key).is_empty(),
                "{language} {key}"
            );
        }
    }
}
