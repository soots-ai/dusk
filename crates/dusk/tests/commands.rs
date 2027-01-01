//! What the commands that exist print and how they end. A new command needs no change here.

use std::process::Command;

const OPTIONS: &str = "\
Options:
      --listen <address:port>
          Where to serve HTTP
      --identity-provider <address:port>
          Where the identity provider listens for HTTP
      --database <url>
          The database, as postgres://user:password@host:port/name. Left out, it is the PostgreSQL of the image
  -h, --help
          Print help
";
const READY: &str = "Say whether the server, the database and the identity provider answer. \
    Exits 0 only when all do. Give it the settings of the server";
const INVITE: &str = "Invite the first administrator: print a one time link to set up the \
    account, and wait for the person. Exits 0 once the person has a passkey. No mail is sent. \
    Run it on the host of a running deployment";
/// Nothing answers on port 1.
const NOWHERE: [&str; 6] = [
    "--listen",
    "127.0.0.1:1",
    "--identity-provider",
    "127.0.0.1:1",
    "--database",
    "postgres://someone:kept-out@127.0.0.1:1/dusk",
];

/// The exit code, the standard output and the standard error, without any setting.
fn dusk(arguments: &[&str]) -> (Option<i32>, String, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_dusk"));
    for setting in ["DUSK_PUBLIC_URL", "DUSK_PORT", "DUSK_DATA_DIR"] {
        command.env_remove(setting);
    }
    let output = command.args(arguments).output().unwrap();
    (
        output.status.code(),
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

#[test]
fn help_describes_the_commands_and_their_arguments() {
    let (code, help, errors) = dusk(&["--help"]);
    assert_eq!((code, errors.as_str()), (Some(0), ""));
    for part in [
        "Usage: dusk [OPTIONS] [COMMAND]\n",
        &format!("\n  ready   {READY}\n"),
        &format!("\n  invite  {INVITE}\n"),
        &format!("\n{OPTIONS}  -V, --version\n          Print version\n"),
    ] {
        // The gap after a name grows when a longer command joins the list.
        let close = |text: &str| text.replace("  ", " ").replace("  ", " ");
        assert!(close(&help).contains(&close(part)), "no {part:?} in {help}");
    }

    let about = "The Dusk server. Without arguments it takes its settings from environment \
        variables and also runs PostgreSQL and the identity provider\n\n";
    assert!(help.starts_with(about), "{help}");
    let (ready, invite) = (help.find("\n  ready "), help.find("\n  invite "));
    assert!(ready < invite, "{help}");

    let version = concat!("dusk ", env!("CARGO_PKG_VERSION"), "\n");
    assert_eq!(
        dusk(&["--version"]),
        (Some(0), version.to_string(), String::new())
    );

    let ready = format!("{READY}\n\nUsage: dusk ready [OPTIONS]\n\n{OPTIONS}");
    assert_eq!(dusk(&["ready", "--help"]), (Some(0), ready, String::new()));
    let invite = format!(
        "{INVITE}\n\nUsage: dusk invite [OPTIONS] <EMAIL>\n\n\
         Arguments:\n  <EMAIL>  The email address of the person\n\n{OPTIONS}"
    );
    assert_eq!(
        dusk(&["invite", "--help"]),
        (Some(0), invite, String::new())
    );
}

#[test]
fn a_command_that_cannot_do_its_work_says_why_and_fails() {
    let served = |first: &[&'static str]| [first, &NOWHERE].concat();
    // The server and `ready` answer on standard output, the others on standard error.
    for (arguments, code, output, errors) in [
        (
            vec![],
            1,
            "dusk: DUSK_PUBLIC_URL is required, but it is not set or empty\n",
            "",
        ),
        (
            vec!["ready"],
            1,
            "dusk: DUSK_PORT must be a port number from 1 to 65535\n",
            "",
        ),
        (
            served(&["ready"]),
            1,
            "not ready: server, database, identity provider\n",
            "",
        ),
        (
            served(&["invite", "someone"]),
            1,
            "",
            "dusk: that is not an email address\n",
        ),
        (
            served(&["invite", "first@example.org"]),
            1,
            "",
            "dusk: DUSK_DATA_DIR is required, but it is not set or empty\n",
        ),
        (
            vec!["invite"],
            2,
            "",
            "error: the following required arguments were not provided:\n  <EMAIL>\n\n\
             Usage: dusk invite <EMAIL>\n\nFor more information, try '--help'.\n",
        ),
        (
            vec!["nothing"],
            2,
            "",
            "error: unrecognized subcommand 'nothing'\n\n\
             Usage: dusk [OPTIONS] [COMMAND]\n\nFor more information, try '--help'.\n",
        ),
    ] {
        assert_eq!(
            dusk(&arguments),
            (Some(code), output.to_string(), errors.to_string()),
            "dusk {arguments:?}"
        );
    }
}
