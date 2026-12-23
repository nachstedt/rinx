//! A client for the `rinx lsp` process, shared by the tests that speak to it:
//! it spawns the server, frames messages with lsp-server's own `Message`, and
//! bounds every wait so a hung server fails a test rather than stalling it.
//!
//! The server volunteers notifications from the workspace scan and from
//! renders whenever those get done, in no order relative to its answers to
//! the client. So a wait for one kind of message passes over notifications of
//! another. It does not pass over a request, which the client would have to
//! answer: a test expecting one waits for it by name.

use std::io::BufReader;
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use lsp_server::{Message, Notification, Request, RequestId, Response};
use serde_json::{Value, json};

/// How long any one reply may take before the test fails rather than hangs.
pub(crate) const TIMEOUT: Duration = Duration::from_secs(20);

/// A running `rinx lsp`, killed when dropped so a failing test leaves no
/// process behind.
pub(crate) struct Server {
    child: Child,
    stdin: Option<ChildStdin>,
    messages: Receiver<Message>,
}

impl Server {
    pub(crate) fn spawn() -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_rinx"))
            .args(["lsp", "--stdio"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("rinx lsp starts");
        let stdin = child.stdin.take();
        let mut stdout = BufReader::new(child.stdout.take().expect("piped stdout"));
        // A reader thread, so that a server which never answers times out
        // instead of blocking the test on a read.
        let (sender, messages) = mpsc::channel();
        thread::spawn(move || {
            while let Ok(Some(message)) = Message::read(&mut stdout) {
                if sender.send(message).is_err() {
                    break;
                }
            }
        });
        Self {
            child,
            stdin,
            messages,
        }
    }

    pub(crate) fn send(&mut self, message: impl Into<Message>) {
        let stdin = self.stdin.as_mut().expect("stdin still open");
        message.into().write(stdin).expect("message written");
    }

    pub(crate) fn receive(&self) -> Message {
        self.messages
            .recv_timeout(TIMEOUT)
            .expect("the server answers in time")
    }

    pub(crate) fn request(&mut self, id: i32, method: &str, params: Value) {
        self.send(Request::new(
            RequestId::from(id),
            method.to_string(),
            params,
        ));
    }

    pub(crate) fn notify(&mut self, method: &str, params: Value) {
        self.send(Notification::new(method.to_string(), params));
    }

    /// Performs the `initialize` handshake for a client announcing
    /// `capabilities`, returning the server's answer.
    pub(crate) fn initialize(&mut self, capabilities: &Value) -> Response {
        self.initialize_with(json!({ "capabilities": capabilities }))
    }

    /// [`Self::initialize`], with whole initialize `params`.
    pub(crate) fn initialize_with(&mut self, params: Value) -> Response {
        self.request(1, "initialize", params);
        let Message::Response(response) = self.receive() else {
            panic!("expected the initialize response");
        };
        self.notify("initialized", json!({}));
        response
    }

    /// The parameters of the next `publishDiagnostics`.
    pub(crate) fn published(&self) -> Value {
        next_published(std::iter::repeat_with(|| self.receive()))
    }

    /// The server's next response.
    pub(crate) fn response(&self) -> Response {
        next_response(std::iter::repeat_with(|| self.receive()))
    }

    /// The parameters of every `publishDiagnostics` up to and including the
    /// one for `uri`.
    ///
    /// A change to one document can publish for several files — the fragments
    /// it includes, or its includers — and the server publishes the changed
    /// document itself last, so this collects exactly what one change caused.
    pub(crate) fn published_until(&self, uri: &str) -> Vec<Value> {
        let mut found = Vec::new();
        loop {
            let published = self.published();
            let done = published["uri"] == uri;
            found.push(published);
            if done {
                return found;
            }
        }
    }

    /// Closes the server's input and waits for it to exit.
    pub(crate) fn wait(&mut self) -> ExitStatus {
        self.stdin = None;
        let deadline = Instant::now() + TIMEOUT;
        loop {
            if let Some(status) = self.child.try_wait().expect("process status") {
                return status;
            }
            assert!(Instant::now() < deadline, "rinx lsp did not exit");
            thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The parameters of the first `publishDiagnostics` among `messages`, which
/// only other notifications may precede.
fn next_published(messages: impl IntoIterator<Item = Message>) -> Value {
    for message in messages {
        match message {
            Message::Notification(notification)
                if notification.method == "textDocument/publishDiagnostics" =>
            {
                return notification.params;
            }
            Message::Notification(_) => {}
            other => panic!("expected publishDiagnostics, got {other:?}"),
        }
    }
    panic!("the messages ended without publishDiagnostics");
}

/// The first response among `messages`, which only notifications may precede.
fn next_response(messages: impl IntoIterator<Item = Message>) -> Response {
    for message in messages {
        match message {
            Message::Response(response) => return response,
            Message::Notification(_) => {}
            Message::Request(request) => panic!("expected a response, got {request:?}"),
        }
    }
    panic!("the messages ended without a response");
}

fn status() -> Message {
    Notification::new("rinx/status".to_string(), json!({ "state": "ready" })).into()
}

fn publish(uri: &str) -> Message {
    Notification::new(
        "textDocument/publishDiagnostics".to_string(),
        json!({ "uri": uri, "diagnostics": [] }),
    )
    .into()
}

fn server_request() -> Message {
    Request::new(
        RequestId::from(1),
        "client/registerCapability".to_string(),
        json!({}),
    )
    .into()
}

#[test]
fn test_next_published_passes_over_a_status_sent_first() {
    // Given — the scan finishing just before the document is diagnosed
    let messages = [status(), publish("file:///a.rst"), publish("file:///b.rst")];

    // When
    let published = next_published(messages);

    // Then
    assert_eq!(published["uri"], "file:///a.rst");
}

#[test]
#[should_panic(expected = "expected publishDiagnostics")]
fn test_next_published_refuses_a_request() {
    // Given
    let messages = [server_request(), publish("file:///a.rst")];

    // When / Then
    next_published(messages);
}

#[test]
#[should_panic(expected = "expected publishDiagnostics")]
fn test_next_published_refuses_a_response() {
    // Given
    let messages = [
        Response::new_ok(RequestId::from(2), json!(null)).into(),
        publish("file:///a.rst"),
    ];

    // When / Then
    next_published(messages);
}

#[test]
fn test_next_response_passes_over_what_a_render_publishes_first() {
    // Given — a render finishing just before the request is answered
    let answer = Response::new_ok(RequestId::from(2), json!("answer"));
    let messages = [status(), publish("file:///a.rst"), answer.into()];

    // When
    let response = next_response(messages);

    // Then
    assert_eq!(response.id, RequestId::from(2));
}

#[test]
#[should_panic(expected = "expected a response")]
fn test_next_response_refuses_a_request() {
    // Given
    let messages = [
        server_request(),
        Response::new_ok(RequestId::from(2), json!(null)).into(),
    ];

    // When / Then
    next_response(messages);
}
