//! The studio bridge: how `rlab mcp`, which AGY starts, reaches the studio.
//!
//! Claude Code and Codex hand Assay's studio tools (`ask_user` and the lead's
//! `message_substep`, `start_substep`, `stop_substep`) to the studio themselves, with
//! the answer travelling back in the tool input. ACP cannot carry an answer back in a
//! permission reply, so for AGY the driver listens on a private Unix socket instead and
//! passes its path to `rlab mcp` in [`STUDIO_SOCKET_ENV`]. A studio tool call connects,
//! sends one [`BridgeRequest`] line, and waits for one [`BridgeReply`] line, which the
//! driver writes once the researcher (or the studio, for the lead's tools) has answered
//! the matching permission request.

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Environment variable naming the bridge socket for `rlab mcp`.
pub const STUDIO_SOCKET_ENV: &str = "RLAB_STUDIO_SOCKET";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BridgeRequest {
    /// Bare tool name, e.g. `ask_user`.
    pub tool: String,
    pub arguments: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "lowercase")]
pub enum BridgeReply {
    /// The studio allowed the call; `input` is the tool input with the studio's
    /// `answer` or `result` filled in.
    Allowed {
        input: Value,
    },
    Denied {
        message: String,
    },
}

/// What the listening side reports to the driver.
pub enum BridgeEvent {
    Call {
        request: BridgeRequest,
        call: StudioCall,
    },
    Failed(String),
}

#[cfg(unix)]
pub use unix::{StudioBridge, StudioCall, ask_studio};

#[cfg(not(unix))]
pub use fallback::{StudioBridge, StudioCall, ask_studio};

#[cfg(unix)]
mod unix {
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::fs::DirBuilderExt;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::time::Duration;

    use super::*;

    /// How long a connecting `rlab mcp` may take to send its request line.
    const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

    /// Ask the studio through the bridge and wait for its answer. Used by `rlab mcp`.
    pub fn ask_studio(socket: &Path, tool: &str, arguments: &Value) -> io::Result<BridgeReply> {
        let mut stream = UnixStream::connect(socket)?;
        let request = BridgeRequest {
            tool: tool.to_string(),
            arguments: arguments.clone(),
        };
        let line = serde_json::to_string(&request).map_err(io::Error::other)?;
        writeln!(stream, "{line}")?;
        stream.flush()?;
        let mut reply = String::new();
        BufReader::new(stream).read_line(&mut reply)?;
        if reply.trim().is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "the studio closed the bridge without answering",
            ));
        }
        serde_json::from_str(&reply).map_err(io::Error::other)
    }

    /// One studio tool call waiting for the studio's answer.
    pub struct StudioCall {
        stream: UnixStream,
    }

    impl StudioCall {
        pub fn answer(mut self, reply: &BridgeReply) -> io::Result<()> {
            let line = serde_json::to_string(reply).map_err(io::Error::other)?;
            writeln!(self.stream, "{line}")?;
            self.stream.flush()
        }
    }

    /// The listening end, owned by one AGY session. Dropping it stops listening and
    /// removes the socket and its private directory.
    pub struct StudioBridge {
        dir: PathBuf,
        socket: PathBuf,
        stop: Arc<AtomicBool>,
    }

    impl StudioBridge {
        pub fn listen(on_event: impl Fn(BridgeEvent) + Send + 'static) -> io::Result<StudioBridge> {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!("rlab-agy-{}-{n}", std::process::id()));
            // Only this user may connect: the directory is private.
            std::fs::DirBuilder::new().mode(0o700).create(&dir)?;
            let socket = dir.join("studio.sock");
            let listener = UnixListener::bind(&socket)?;
            let stop = Arc::new(AtomicBool::new(false));
            let stopping = Arc::clone(&stop);
            std::thread::spawn(move || accept_calls(&listener, &stopping, &on_event));
            Ok(StudioBridge { dir, socket, stop })
        }

        pub fn socket(&self) -> &Path {
            &self.socket
        }
    }

    impl Drop for StudioBridge {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            // Wake the accept loop so it sees `stop`; failing to connect means it is gone.
            let _ = UnixStream::connect(&self.socket);
            // Nothing is left to report a cleanup failure to while dropping.
            let _ = std::fs::remove_file(&self.socket);
            let _ = std::fs::remove_dir(&self.dir);
        }
    }

    fn accept_calls(listener: &UnixListener, stop: &AtomicBool, on_event: &dyn Fn(BridgeEvent)) {
        for stream in listener.incoming() {
            if stop.load(Ordering::SeqCst) {
                return;
            }
            match stream {
                Ok(stream) => on_event(read_call(stream)),
                Err(err) => on_event(BridgeEvent::Failed(format!("accept failed: {err}"))),
            }
        }
    }

    fn read_call(stream: UnixStream) -> BridgeEvent {
        let request = read_request(&stream);
        let call = StudioCall { stream };
        match request {
            Ok(request) => BridgeEvent::Call { request, call },
            Err(err) => {
                let message = format!("unreadable studio tool call: {err}");
                let reply = BridgeReply::Denied {
                    message: message.clone(),
                };
                match call.answer(&reply) {
                    Ok(()) => BridgeEvent::Failed(message),
                    Err(answer_err) => {
                        BridgeEvent::Failed(format!("{message}; replying failed too: {answer_err}"))
                    }
                }
            }
        }
    }

    fn read_request(stream: &UnixStream) -> io::Result<BridgeRequest> {
        stream.set_read_timeout(Some(REQUEST_TIMEOUT))?;
        let mut line = String::new();
        BufReader::new(stream).read_line(&mut line)?;
        stream.set_read_timeout(None)?;
        serde_json::from_str(&line).map_err(io::Error::other)
    }
}

#[cfg(not(unix))]
mod fallback {
    use super::*;

    fn unsupported() -> io::Error {
        io::Error::new(
            io::ErrorKind::Unsupported,
            "the studio bridge needs Unix sockets",
        )
    }

    pub fn ask_studio(_socket: &Path, _tool: &str, _arguments: &Value) -> io::Result<BridgeReply> {
        Err(unsupported())
    }

    pub struct StudioCall;

    impl StudioCall {
        pub fn answer(self, _reply: &BridgeReply) -> io::Result<()> {
            Err(unsupported())
        }
    }

    pub struct StudioBridge {
        socket: PathBuf,
    }

    impl StudioBridge {
        pub fn listen(
            _on_event: impl Fn(BridgeEvent) + Send + 'static,
        ) -> io::Result<StudioBridge> {
            Err(unsupported())
        }

        pub fn socket(&self) -> &Path {
            &self.socket
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::sync::mpsc;

    use serde_json::json;

    use super::*;

    #[test]
    fn studio_answer_reaches_the_tool_call() {
        let (calls, received) = mpsc::channel();
        let bridge = StudioBridge::listen(move |event| {
            if let BridgeEvent::Call { request, call } = event {
                calls.send((request, call)).unwrap();
            }
        })
        .unwrap();
        let socket = bridge.socket().to_path_buf();
        let asker = std::thread::spawn(move || {
            ask_studio(&socket, "ask_user", &json!({ "question": "Red or blue?" }))
        });
        let (request, call) = received.recv().unwrap();
        assert_eq!(request.tool, "ask_user");
        let input = json!({ "question": "Red or blue?", "answer": "blue" });
        call.answer(&BridgeReply::Allowed {
            input: input.clone(),
        })
        .unwrap();
        assert_eq!(
            asker.join().unwrap().unwrap(),
            BridgeReply::Allowed { input }
        );
    }

    #[test]
    fn dropping_the_bridge_removes_its_socket() {
        let bridge = StudioBridge::listen(|_| {}).unwrap();
        let socket = bridge.socket().to_path_buf();
        assert!(socket.exists());
        drop(bridge);
        assert!(!socket.exists());
        assert!(!socket.parent().unwrap().exists());
    }
}
