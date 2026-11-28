//! The workspace's own thread. `Workspace` holds agent processes and project state and is
//! changed in one place only: here. Commands send it a job and await the answer; agent
//! output wakes it; a one-second tick covers runs, checks and elapsed times. After anything
//! that may have changed what the screens show, it announces a new revision and the screens
//! fetch what they draw again.
//!
//! Slow work (ssh, git over the network, reading a cluster) must not run as a job: it would
//! stall every screen. Commands do that on a blocking task and only touch the workspace for
//! the quick parts.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use rlab_app::Waker;
use rlab_app::workspace::Workspace;
use serde::{Deserialize, Serialize};
use tauri_specta::Event;

type Job = Box<dyn FnOnce(&mut Workspace) + Send>;
type ReadJob = Box<dyn FnOnce(&Workspace) + Send>;

enum Message {
    /// Read workspace state without announcing a change to the screens.
    Read(ReadJob),
    /// Mutate workspace state (or explicitly announce a change) and notify the screens.
    Job(Job),
    /// Agent output arrived.
    Wake,
    /// Open another project in place of the current one.
    Open(PathBuf),
}

/// Sent to the window whenever the workspace may have changed.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type, Event)]
pub struct Changed {
    pub revision: u32,
}

/// How the engine tells the window about a new revision.
pub type Emit = Arc<dyn Fn(u32) + Send + Sync>;

pub fn emit_to(app: tauri::AppHandle) -> Emit {
    Arc::new(move |revision| {
        if let Err(err) = (Changed { revision }).emit(&app) {
            eprintln!("rlab: could not tell the window about a change: {err}");
        }
    })
}

pub struct Engine {
    messages: Sender<Message>,
}

const TICK: Duration = Duration::from_secs(1);

/// Screens fetch everything they show after each announcement, so a streaming agent
/// (output many times a second) must not announce every piece: at most one announcement
/// per `MIN_GAP`, and the last change is always announced.
const MIN_GAP: Duration = Duration::from_millis(300);

/// The workspace thread's loop: run messages, tick once a second, announce changes.
fn run(mut workspace: Workspace, inbox: &Receiver<Message>, waker: &Waker, emit: &Emit) {
    let mut revision = 0u32;
    let mut last_tick = Instant::now();
    let mut last_emit: Option<Instant> = None;
    let mut owed = false;
    loop {
        let until_tick = TICK.saturating_sub(last_tick.elapsed());
        let until_emit = match (owed, last_emit) {
            (true, Some(at)) => MIN_GAP.saturating_sub(at.elapsed()),
            (true, None) => Duration::ZERO,
            (false, _) => until_tick,
        };
        let changed = match inbox.recv_timeout(until_tick.min(until_emit)) {
            Ok(message) => handle(&mut workspace, message, inbox, waker),
            Err(RecvTimeoutError::Timeout) => false,
            Err(RecvTimeoutError::Disconnected) => break,
        };
        owed |= changed;
        if last_tick.elapsed() >= TICK {
            last_tick = Instant::now();
            owed |= workspace.tick();
        }
        if owed && last_emit.is_none_or(|at| at.elapsed() >= MIN_GAP) {
            revision = revision.wrapping_add(1);
            emit(revision);
            last_emit = Some(Instant::now());
            owed = false;
        }
    }
}

/// Carry out one message (and, for agent output, everything already waiting); returns
/// whether the screens should fetch again.
fn handle(
    workspace: &mut Workspace,
    message: Message,
    inbox: &Receiver<Message>,
    waker: &Waker,
) -> bool {
    match message {
        Message::Read(job) => {
            job(workspace);
            false
        }
        Message::Job(job) => {
            job(workspace);
            true
        }
        Message::Wake => {
            // A burst of output becomes one tick.
            while let Ok(next) = inbox.try_recv() {
                match next {
                    Message::Wake => {}
                    other => {
                        handle(workspace, other, inbox, waker);
                    }
                }
            }
            workspace.tick();
            true
        }
        Message::Open(root) => {
            *workspace = Workspace::open(&root, waker.clone());
            true
        }
    }
}

impl Engine {
    pub fn start(root: PathBuf, emit: Emit) -> Engine {
        let (messages, inbox) = mpsc::channel::<Message>();
        let wake = messages.clone();
        let waker: Waker = Arc::new(move || {
            let _ = wake.send(Message::Wake);
        });
        std::thread::Builder::new()
            .name("rlab-workspace".into())
            .spawn(move || {
                let workspace = Workspace::open(&root, waker.clone());
                run(workspace, &inbox, &waker, &emit);
            })
            .expect("the workspace thread starts");
        Engine { messages }
    }

    /// Read from the workspace without announcing a change to the screens.
    pub async fn read<R: Send + 'static>(
        &self,
        job: impl FnOnce(&Workspace) -> R + Send + 'static,
    ) -> Result<R, String> {
        let (answer, reply) = tokio::sync::oneshot::channel();
        let job: ReadJob = Box::new(move |workspace| {
            let _ = answer.send(job(workspace));
        });
        self.messages
            .send(Message::Read(job))
            .map_err(|_| STOPPED.to_string())?;
        reply.await.map_err(|_| STOPPED.to_string())
    }

    /// Run `job` on the workspace, return its result, and announce a change.
    pub async fn call<R: Send + 'static>(
        &self,
        job: impl FnOnce(&mut Workspace) -> R + Send + 'static,
    ) -> Result<R, String> {
        let (answer, reply) = tokio::sync::oneshot::channel();
        let job: Job = Box::new(move |workspace| {
            let _ = answer.send(job(workspace));
        });
        self.messages
            .send(Message::Job(job))
            .map_err(|_| STOPPED.to_string())?;
        reply.await.map_err(|_| STOPPED.to_string())
    }

    pub fn open(&self, root: PathBuf) -> Result<(), String> {
        self.messages
            .send(Message::Open(root))
            .map_err(|_| STOPPED.to_string())
    }
}

const STOPPED: &str = "the workspace thread has stopped";

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    #[test]
    fn jobs_run_on_the_workspace_and_announce_a_change() {
        let dir = tempfile::tempdir().unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let record = seen.clone();
        let engine = Engine::start(
            dir.path().to_path_buf(),
            Arc::new(move |revision| record.lock().unwrap().push(revision)),
        );
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let root = runtime
            .block_on(engine.read(|workspace| workspace.root.clone()))
            .unwrap();
        assert_eq!(root, dir.path());
        assert!(
            seen.lock().unwrap().is_empty(),
            "reads must not emit Changed and cause a refresh loop"
        );
        let root = runtime
            .block_on(engine.call(|workspace| workspace.root.clone()))
            .unwrap();
        assert_eq!(root, dir.path());
        assert!(seen.lock().unwrap().contains(&1));
    }

    #[test]
    fn a_burst_of_changes_is_announced_a_few_times_and_never_lost() {
        let dir = tempfile::tempdir().unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let record = seen.clone();
        let engine = Engine::start(
            dir.path().to_path_buf(),
            Arc::new(move |revision| record.lock().unwrap().push(revision)),
        );
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        for _ in 0..20 {
            runtime.block_on(engine.call(|_| ())).unwrap();
        }
        std::thread::sleep(MIN_GAP * 2);
        let announced = seen.lock().unwrap().len();
        assert!(
            (2..=3).contains(&announced),
            "20 changes in a burst were announced {announced} times"
        );
    }
}
