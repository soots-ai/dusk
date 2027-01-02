//! The registry on a PostgreSQL of its own, with two types of record that only exist here.

use std::{
    fs,
    net::TcpListener,
    path::Path,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

use sqlx::Connection;

use super::*;
use crate::{authorization::Engine, migrations, ready::Database};

const NOTE: RecordType = RecordType {
    name: "note",
    table: "note",
};
const FOLDER: RecordType = RecordType {
    name: "folder",
    table: "folder",
};

const SCHEMA: &str = r#"
    entity Person;
    entity Record {
        type: String, workspace: String, owner: Person, parent?: Record, shared?: Bool
    };
    action view appliesTo { principal: Person, resource: Record };
"#;
const OWNER: &str = r#"
    @id("owner") permit(principal, action == Action::"view", resource)
    when { resource.owner == principal };
"#;
const PARENT_OWNER: &str = r#"
    @id("parent-owner") permit(principal, action == Action::"view", resource)
    when { resource has parent && resource.parent.owner == principal };
"#;

const ANN: Uuid = Uuid::from_u128(1);
const BOB: Uuid = Uuid::from_u128(2);
const CAROL: Uuid = Uuid::from_u128(3);
const WORKSPACE: Uuid = Uuid::from_u128(10);

/// A PostgreSQL in a folder of its own, on 127.0.0.1, until it is dropped.
pub(crate) struct Postgres17 {
    folder: tempfile::TempDir,
    server: Child,
    database: Database,
}

/// A program of PostgreSQL: where Debian puts those of version 17, or else on the PATH.
fn program(name: &str) -> Command {
    let debian = Path::new("/usr/lib/postgresql/17/bin").join(name);
    Command::new(if debian.is_file() {
        debian
    } else {
        name.into()
    })
}

/// Runs `postgres` on a free port. Another program can take the port before it has it.
fn serve(data: &Path, log: &Path) -> (Child, Database) {
    let port = TcpListener::bind("127.0.0.1:0")
        .and_then(|listener| listener.local_addr())
        .expect("a free port")
        .port();
    let server = program("postgres")
        .arg("-D")
        .arg(data)
        .args(["-p", &port.to_string()])
        .args(["-c", "listen_addresses=127.0.0.1"])
        .args(["-c", "unix_socket_directories=", "-c", "fsync=off"])
        .stdout(Stdio::null())
        .stderr(fs::File::create(log).expect("a log file"))
        .spawn()
        .expect("postgres runs");
    let url = format!("postgres://postgres@127.0.0.1:{port}/postgres");
    (server, Database::from_url(&url).expect("an address"))
}

impl Postgres17 {
    /// Starts one with the migrations of the program and the tables of the two record types.
    pub(crate) async fn start() -> Self {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let data = folder.path().join("data");
        let initdb = program("initdb")
            .arg("-D")
            .arg(&data)
            .args(["--username=postgres", "--auth=trust", "--encoding=UTF8"])
            .args(["--locale=C", "--no-sync"])
            .output()
            .expect("these tests need PostgreSQL 17: initdb runs");
        assert!(
            initdb.status.success(),
            "initdb failed: {}",
            String::from_utf8_lossy(&initdb.stderr)
        );
        let log = folder.path().join("log");
        let (server, database) = serve(&data, &log);
        let mut postgres = Self {
            folder,
            server,
            database,
        };
        let mut attempts = 1;
        while !postgres.wait(&log).await {
            assert!(attempts < 5, "each of {attempts} free ports was taken");
            attempts += 1;
            (postgres.server, postgres.database) = serve(&data, &log);
        }
        tokio::time::timeout(
            Duration::from_secs(60),
            migrations::run(postgres.database.clone()),
        )
        .await
        .expect("the migrations end");
        let mut connection = postgres.connect().await;
        assert!(migrations::all_applied(&mut connection).await);
        for table in [NOTE.table, FOLDER.table] {
            let statement =
                format!("CREATE TABLE {table} (id uuid PRIMARY KEY, title text NOT NULL)");
            sqlx::query(AssertSqlSafe(statement))
                .execute(&mut connection)
                .await
                .expect("a table");
        }
        postgres
    }

    /// Waits until it answers. False when it ended because another program had its port.
    async fn wait(&mut self, log: &Path) -> bool {
        let started = Instant::now();
        let read = || fs::read_to_string(log).unwrap_or_default();
        loop {
            // Its own log first: another PostgreSQL that took the port would answer too.
            if read().contains("ready to accept connections")
                && self.database.connect().await.is_ok()
            {
                return true;
            }
            let ended = self.server.try_wait().expect("a child");
            if ended.is_some() && read().contains("could not create any TCP/IP sockets") {
                return false;
            }
            assert!(
                ended.is_none() && started.elapsed() < Duration::from_secs(60),
                "postgres does not answer: {}",
                read()
            );
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    pub(crate) async fn connect(&self) -> PgConnection {
        self.database.connect().await.expect("a connection")
    }
}

impl Drop for Postgres17 {
    fn drop(&mut self) {
        // A fast shutdown, so that no shared memory is left behind.
        let stopped = program("pg_ctl")
            .args(["stop", "-m", "fast", "-D"])
            .arg(self.folder.path().join("data"))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if !stopped.is_ok_and(|status| status.success()) {
            let _ = self.server.kill();
        }
        let _ = self.server.wait();
    }
}

fn policies(text: &str) -> Authorization {
    Authorization::load(SCHEMA, text).expect("valid policies")
}

fn registration(record_type: &RecordType, id: u128, owner: Uuid) -> Registration {
    Registration {
        record: RecordRef::new(record_type.name, Uuid::from_u128(id)),
        workspace: WORKSPACE,
        parent: None,
        owner,
        attributes: BTreeMap::new(),
    }
}

fn inside(mut registration: Registration, record_type: &RecordType, id: u128) -> Registration {
    registration.parent = Some(RecordRef::new(record_type.name, Uuid::from_u128(id)));
    registration
}

async fn insert(
    transaction: &mut Transaction<'_, Postgres>,
    record: &RecordRef,
    title: Option<&str>,
) -> Result<(), sqlx::Error> {
    let statement = format!("INSERT INTO {} VALUES ($1, $2)", record.record_type);
    sqlx::query(AssertSqlSafe(statement))
        .bind(record.id)
        .bind(title)
        .execute(&mut **transaction)
        .await?;
    Ok(())
}

/// Writes a record and registers it, in one transaction.
async fn create(connection: &mut PgConnection, registration: &Registration, title: &str) {
    let mut transaction = connection.begin().await.unwrap();
    insert(&mut transaction, &registration.record, Some(title))
        .await
        .unwrap();
    register(&mut transaction, registration).await.unwrap();
    transaction.commit().await.unwrap();
}

/// How many rows the record has in its own table and in the registry.
async fn rows(connection: &mut PgConnection, record: &RecordRef) -> (i64, i64) {
    let statement = format!(
        "SELECT (SELECT count(*) FROM {} WHERE id = $1), \
                (SELECT count(*) FROM resource_registry WHERE record_type = $2 AND record_id = $1)",
        record.record_type
    );
    sqlx::query_as(AssertSqlSafe(statement))
        .bind(record.id)
        .bind(&record.record_type)
        .fetch_one(connection)
        .await
        .unwrap()
}

async fn title(
    connection: &mut PgConnection,
    authorization: &Authorization,
    person: Uuid,
    record_type: &RecordType,
    id: u128,
) -> Option<String> {
    let id = Uuid::from_u128(id);
    let link = resolve(connection, authorization, person, record_type, id)
        .await
        .unwrap();
    link.map(|link| link.title)
}

#[tokio::test]
async fn a_record_and_its_row_are_committed_together() {
    let postgres = Postgres17::start().await;
    let (mut writer, mut reader) = (postgres.connect().await, postgres.connect().await);
    let mut note = inside(registration(&NOTE, 100, ANN), &FOLDER, 7);
    note.attributes
        .insert("shared".to_string(), Attribute::Bool(true));

    let mut transaction = writer.begin().await.unwrap();
    insert(&mut transaction, &note.record, Some("one"))
        .await
        .unwrap();
    register(&mut transaction, &note).await.unwrap();
    assert_eq!(rows(&mut reader, &note.record).await, (0, 0));
    transaction.commit().await.unwrap();
    assert_eq!(rows(&mut reader, &note.record).await, (1, 1));

    let row: (Uuid, String, Uuid, Uuid, Json<serde_json::Value>) = sqlx::query_as(
        "SELECT workspace_id, parent_type, parent_id, owner_id, attributes FROM resource_registry",
    )
    .fetch_one(&mut reader)
    .await
    .unwrap();
    assert_eq!(
        (row.0, row.1.as_str(), row.2, row.3),
        (WORKSPACE, "folder", Uuid::from_u128(7), ANN)
    );
    assert_eq!(row.4 .0, serde_json::json!({ "shared": true }));
}

#[tokio::test]
async fn a_failed_transaction_leaves_no_registry_row() {
    let postgres = Postgres17::start().await;
    let mut connection = postgres.connect().await;
    let note = registration(&NOTE, 100, ANN);

    let mut transaction = connection.begin().await.unwrap();
    insert(&mut transaction, &note.record, Some("one"))
        .await
        .unwrap();
    register(&mut transaction, &note).await.unwrap();
    transaction.rollback().await.unwrap();
    assert_eq!(rows(&mut connection, &note.record).await, (0, 0));

    let mut transaction = connection.begin().await.unwrap();
    register(&mut transaction, &note).await.unwrap();
    assert!(insert(&mut transaction, &note.record, None).await.is_err());
    // PostgreSQL rolls back a failed transaction, also at a commit.
    let _ = transaction.commit().await;
    assert_eq!(rows(&mut connection, &note.record).await, (0, 0));

    let mut transaction = connection.begin().await.unwrap();
    insert(&mut transaction, &note.record, Some("one"))
        .await
        .unwrap();
    register(&mut transaction, &note).await.unwrap();
    drop(transaction);
    assert_eq!(rows(&mut connection, &note.record).await, (0, 0));
}

#[tokio::test]
async fn a_record_is_registered_once_for_its_type() {
    let postgres = Postgres17::start().await;
    let mut connection = postgres.connect().await;
    let note = registration(&NOTE, 100, ANN);
    create(&mut connection, &note, "one").await;

    let mut transaction = connection.begin().await.unwrap();
    assert!(matches!(
        register(&mut transaction, &registration(&NOTE, 100, BOB)).await,
        Err(Error::AlreadyRegistered)
    ));
    let mut reserved = registration(&NOTE, 101, ANN);
    reserved
        .attributes
        .insert("owner".to_string(), Attribute::String("x".to_string()));
    assert!(matches!(
        register(&mut transaction, &reserved).await,
        Err(Error::ReservedAttribute(_))
    ));
    transaction.commit().await.unwrap();

    let folder = registration(&FOLDER, 100, BOB);
    create(&mut connection, &folder, "two").await;
    assert_eq!(rows(&mut connection, &note.record).await, (1, 1));
    assert_eq!(rows(&mut connection, &folder.record).await, (1, 1));
    let owner = policies(OWNER);
    let found = title(&mut connection, &owner, ANN, &NOTE, 100).await;
    assert_eq!(found.as_deref(), Some("one"));
}

#[tokio::test]
async fn the_registry_follows_a_change_and_a_removal() {
    let postgres = Postgres17::start().await;
    let mut connection = postgres.connect().await;
    let owner = policies(OWNER);
    create(&mut connection, &registration(&NOTE, 100, ANN), "one").await;
    let bobs = registration(&NOTE, 100, BOB);

    for commit in [false, true] {
        let mut transaction = connection.begin().await.unwrap();
        change(&mut transaction, &bobs).await.unwrap();
        if commit {
            transaction.commit().await.unwrap();
        } else {
            transaction.rollback().await.unwrap();
        }
        let ann = title(&mut connection, &owner, ANN, &NOTE, 100).await;
        let bob = title(&mut connection, &owner, BOB, &NOTE, 100).await;
        assert_eq!((ann.is_some(), bob.is_some()), (!commit, commit));
    }

    let mut transaction = connection.begin().await.unwrap();
    sqlx::query("DELETE FROM note")
        .execute(&mut *transaction)
        .await
        .unwrap();
    remove(&mut transaction, &bobs.record).await.unwrap();
    assert!(matches!(
        remove(&mut transaction, &bobs.record).await,
        Err(Error::NotRegistered)
    ));
    assert!(matches!(
        change(&mut transaction, &bobs).await,
        Err(Error::NotRegistered)
    ));
    transaction.commit().await.unwrap();
    assert_eq!(rows(&mut connection, &bobs.record).await, (0, 0));
    assert_eq!(title(&mut connection, &owner, BOB, &NOTE, 100).await, None);
}

#[tokio::test]
async fn a_reader_without_view_gets_the_answer_for_a_record_that_does_not_exist() {
    struct Fails;
    impl Engine for Fails {
        fn decide(&self, _: &Question) -> anyhow::Result<bool> {
            anyhow::bail!("broken")
        }
    }

    let postgres = Postgres17::start().await;
    let mut connection = postgres.connect().await;
    let owner = policies(OWNER);
    create(&mut connection, &registration(&NOTE, 100, ANN), "marker").await;
    let (there, never) = (Uuid::from_u128(100), Uuid::from_u128(999));

    let seen = resolve(&mut connection, &owner, ANN, &NOTE, there)
        .await
        .unwrap();
    assert_eq!(seen.map(|link| link.title).as_deref(), Some("marker"));

    let hidden = resolve(&mut connection, &owner, BOB, &NOTE, there)
        .await
        .unwrap();
    let unknown = resolve(&mut connection, &owner, BOB, &NOTE, never)
        .await
        .unwrap();
    let failing = Authorization::with_engine(Fails, "fails");
    let failed = resolve(&mut connection, &failing, ANN, &NOTE, there)
        .await
        .unwrap();
    assert_eq!(hidden, unknown);
    assert_eq!(failed, unknown);
    assert_eq!(unknown, None);
}

#[tokio::test]
async fn a_list_and_a_count_hold_only_what_the_person_may_see() {
    let postgres = Postgres17::start().await;
    let mut connection = postgres.connect().await;
    let owner = policies(OWNER);
    for (id, person) in [(100, ANN), (101, BOB), (102, ANN), (103, BOB), (104, ANN)] {
        create(&mut connection, &registration(&NOTE, id, person), "one").await;
    }
    let mut elsewhere = registration(&NOTE, 105, ANN);
    elsewhere.workspace = Uuid::from_u128(11);
    create(&mut connection, &elsewhere, "elsewhere").await;
    create(&mut connection, &registration(&FOLDER, 200, ANN), "folder").await;

    for (person, ids) in [
        (ANN, vec![100, 102, 104]),
        (BOB, vec![101, 103]),
        (CAROL, vec![]),
    ] {
        let links = list(&mut connection, &owner, person, &NOTE, WORKSPACE)
            .await
            .unwrap();
        let listed: Vec<u128> = links.iter().map(|link| link.id.as_u128()).collect();
        assert_eq!(listed, ids);
        let counted = count(&mut connection, &owner, person, &NOTE, WORKSPACE)
            .await
            .unwrap();
        assert_eq!(counted, ids.len());
    }
}

#[tokio::test]
async fn a_record_with_a_parent_is_decided_through_its_parent() {
    let postgres = Postgres17::start().await;
    let mut connection = postgres.connect().await;
    let parents = policies(PARENT_OWNER);
    create(&mut connection, &registration(&FOLDER, 1, ANN), "f1").await;
    create(&mut connection, &registration(&FOLDER, 2, ANN), "f2").await;
    let f3 = inside(registration(&FOLDER, 3, BOB), &FOLDER, 2);
    create(&mut connection, &f3, "f3").await;
    let first = inside(registration(&NOTE, 100, BOB), &FOLDER, 1);
    create(&mut connection, &first, "first").await;
    let deep = inside(registration(&NOTE, 101, BOB), &FOLDER, 3);
    create(&mut connection, &deep, "deep").await;

    let ann = title(&mut connection, &parents, ANN, &NOTE, 100).await;
    assert_eq!(ann.as_deref(), Some("first"));
    let bob = title(&mut connection, &parents, BOB, &NOTE, 100).await;
    assert_eq!(bob, None);
    let bob = title(&mut connection, &parents, BOB, &NOTE, 101).await;
    assert_eq!(bob.as_deref(), Some("deep"));
    // The folders of the same type that come along as parents are not listed twice.
    let folders = count(&mut connection, &parents, ANN, &FOLDER, WORKSPACE)
        .await
        .unwrap();
    assert_eq!(folders, 1);

    let mut transaction = connection.begin().await.unwrap();
    change(&mut transaction, &registration(&FOLDER, 1, CAROL))
        .await
        .unwrap();
    transaction.commit().await.unwrap();
    assert_eq!(
        title(&mut connection, &parents, ANN, &NOTE, 100).await,
        None
    );
    let carol = title(&mut connection, &parents, CAROL, &NOTE, 100).await;
    assert_eq!(carol.as_deref(), Some("first"));
}

#[tokio::test]
async fn a_broken_or_circular_chain_of_parents_is_denied() {
    let postgres = Postgres17::start().await;
    let mut connection = postgres.connect().await;
    let all = policies(r#"@id("all") permit(principal, action, resource);"#);
    let orphan = inside(registration(&NOTE, 100, ANN), &FOLDER, 9);
    create(&mut connection, &orphan, "orphan").await;
    let one = inside(registration(&FOLDER, 1, ANN), &FOLDER, 2);
    create(&mut connection, &one, "one").await;
    let two = inside(registration(&FOLDER, 2, ANN), &FOLDER, 1);
    create(&mut connection, &two, "two").await;
    let within = inside(registration(&NOTE, 101, ANN), &FOLDER, 1);
    create(&mut connection, &within, "within").await;

    for (record_type, id) in [(&NOTE, 100), (&NOTE, 101), (&FOLDER, 1)] {
        let found = title(&mut connection, &all, ANN, record_type, id).await;
        assert_eq!(found, None);
    }
    let listed = list(&mut connection, &all, ANN, &NOTE, WORKSPACE)
        .await
        .unwrap();
    assert_eq!(listed, Vec::new());
}

#[tokio::test]
async fn the_shipped_policies_link_a_record_for_a_person_with_a_role_only() {
    let postgres = Postgres17::start().await;
    let mut connection = postgres.connect().await;
    let shipped = roles::authorization().expect("the shipped policies load");
    sqlx::query("INSERT INTO person (id, email, status) VALUES ($1, 'bob@example.test', 'active')")
        .bind(BOB)
        .execute(&mut connection)
        .await
        .unwrap();
    sqlx::query("INSERT INTO role_assignment (person_id, role) VALUES ($1, 'viewer')")
        .bind(BOB)
        .execute(&mut connection)
        .await
        .unwrap();
    create(&mut connection, &registration(&FOLDER, 1, BOB), "folder").await;
    let note = inside(registration(&NOTE, 100, ANN), &FOLDER, 1);
    create(&mut connection, &note, "one").await;

    for (person, seen) in [(BOB, Some("one")), (CAROL, None)] {
        let found = title(&mut connection, &shipped, person, &NOTE, 100).await;
        assert_eq!(found.as_deref(), seen);
        let counted = count(&mut connection, &shipped, person, &NOTE, WORKSPACE)
            .await
            .unwrap();
        assert_eq!(counted, usize::from(seen.is_some()));
    }
}
