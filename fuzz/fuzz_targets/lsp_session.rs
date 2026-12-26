//! A whole language-server session through `rinx_lsp::run`: the handshake,
//! any sequence of document edits, unsupported requests, unknown
//! notifications and stray responses, then a clean shutdown. The server must
//! neither panic nor fail, and must still shut down cleanly at the end.

#![no_main]

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use arbitrary::Arbitrary;
use libfuzzer_sys::fuzz_target;
use lsp_server::{Connection, Message, Notification, Request, RequestId, Response};
use serde_json::{Value, json};

/// The documents a session has, by the name of their file in [`project`]. The
/// last is in none.
const FILES: [(&str, &str); 3] = [
    ("index.rst", "restructuredtext"),
    ("page.md", "markdown"),
    ("", "restructuredtext"),
];

/// The characters whose typing asks for a completion.
const TRIGGERS: &str = "`</.: {(#";

#[derive(Arbitrary, Debug)]
enum Step {
    Open {
        document: u8,
        text: String,
    },
    Change {
        document: u8,
        version: i32,
        text: String,
    },
    Close {
        document: u8,
    },
    Complete {
        document: u8,
        line: u8,
        character: u8,
        trigger: Option<u8>,
    },
    Request {
        method: String,
        params: String,
    },
    Notify {
        method: String,
        params: String,
    },
    Respond {
        id: i32,
    },
}

#[derive(Arbitrary, Debug)]
struct Session {
    utf32: bool,
    steps: Vec<Step>,
}

/// `text` as JSON when it is some, else as a JSON string.
fn json_or_string(text: String) -> Value {
    serde_json::from_str(&text).unwrap_or(Value::String(text))
}

/// The file and the language of the document `document` stands for.
fn document_of(document: u8) -> (&'static str, &'static str) {
    FILES[usize::from(document) % FILES.len()]
}

fn uri(document: u8) -> String {
    match document_of(document).0 {
        "" => "untitled:Untitled-1".to_string(),
        file => format!("file://{}/{file}", project().display()),
    }
}

/// A project of both formats on the disk, written once: only a document in one
/// has an index to be completed from.
fn project() -> &'static Path {
    static PROJECT: OnceLock<PathBuf> = OnceLock::new();
    PROJECT.get_or_init(|| {
        let folder = std::env::temp_dir().join("rinx-lsp-session");
        std::fs::create_dir_all(&folder).expect("a temporary directory");
        let conf = "extensions = ['myst_parser']\nmyst_heading_anchors = 3\n\
                    myst_enable_extensions = ['colon_fence', 'substitution', 'dollarmath']\n\
                    myst_substitutions = {'name': 'value'}\n";
        let files = [
            ("conf.py", conf),
            (
                "index.rst",
                ".. _label:\n\nTitle\n=====\n\n.. py:function:: run()\n",
            ),
            ("page.md", "(target)=\n# Title\n\n## Part\n"),
        ];
        for (name, text) in files {
            std::fs::write(folder.join(name), text).expect("a file");
        }
        folder
    })
}

fn message(step: Step, id: i32) -> Option<Message> {
    let notification =
        |method: &str, params: Value| Some(Notification::new(method.to_string(), params).into());
    match step {
        Step::Open { document, text } => notification(
            "textDocument/didOpen",
            json!({ "textDocument": {
                "uri": uri(document), "languageId": document_of(document).1,
                "version": 1, "text": text,
            }}),
        ),
        Step::Change {
            document,
            version,
            text,
        } => notification(
            "textDocument/didChange",
            json!({
                "textDocument": { "uri": uri(document), "version": version },
                "contentChanges": [{ "text": text }],
            }),
        ),
        Step::Close { document } => notification(
            "textDocument/didClose",
            json!({ "textDocument": { "uri": uri(document) } }),
        ),
        Step::Complete {
            document,
            line,
            character,
            trigger,
        } => {
            let typed = trigger.and_then(|at| TRIGGERS.chars().nth(usize::from(at)));
            let context = typed.map_or_else(
                || json!({ "triggerKind": 1 }),
                |typed| json!({ "triggerKind": 2, "triggerCharacter": typed }),
            );
            let params = json!({
                "textDocument": { "uri": uri(document) },
                "position": { "line": line, "character": character },
                "context": context,
            });
            let method = "textDocument/completion".to_string();
            Some(Request::new(RequestId::from(id), method, params).into())
        }
        // `shutdown` and `exit` end the session, which the end of the input
        // does; `exit` without `shutdown` is a failure by design.
        Step::Request { method, .. } if method == "shutdown" => None,
        Step::Notify { method, .. } if method == "exit" => None,
        Step::Request { method, params } => {
            Some(Request::new(RequestId::from(id), method, json_or_string(params)).into())
        }
        Step::Notify { method, params } => notification(&method, json_or_string(params)),
        Step::Respond { id } => Some(Response::new_ok(RequestId::from(id), Value::Null).into()),
    }
}

fuzz_target!(|session: Session| {
    let (server, client) = Connection::memory();
    let handle = std::thread::spawn(move || rinx_lsp::run(&server));
    let encodings = if session.utf32 {
        json!(["utf-32"])
    } else {
        json!(["utf-16"])
    };
    // Scanning a project takes most of a session, and only a completion needs one.
    let completes = |step: &Step| matches!(step, Step::Complete { .. });
    let folders = if session.steps.iter().any(completes) {
        json!([{ "uri": format!("file://{}", project().display()), "name": "project" }])
    } else {
        json!([])
    };
    let initialize = json!({
        "capabilities": { "general": { "positionEncodings": encodings } },
        "workspaceFolders": folders,
    });
    let send = |message: Message| {
        client
            .sender
            .send(message)
            .expect("the server is listening");
    };

    send(Request::new(RequestId::from(0), "initialize".to_string(), initialize).into());
    send(Notification::new("initialized".to_string(), json!({})).into());
    for (id, step) in (1..).zip(session.steps) {
        if let Some(message) = message(step, id) {
            send(message);
        }
    }
    send(Request::new(RequestId::from(-1), "shutdown".to_string(), Value::Null).into());
    send(Notification::new("exit".to_string(), Value::Null).into());

    // A panic in the server re-raises here, where libFuzzer sees it.
    let outcome = handle.join().expect("the server does not panic");
    assert!(
        outcome.is_ok(),
        "the session did not end cleanly: {outcome:?}"
    );
});
