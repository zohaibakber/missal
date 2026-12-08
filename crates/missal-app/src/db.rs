use std::future::Future;
use std::path::PathBuf;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};

use futures::FutureExt;
use futures::channel::oneshot;
use gpui_kit::Global;
use missal_core::RepositoryError;
use missal_store::Store;

pub type StoreResult<T> = Result<T, RepositoryError>;

fn unavailable() -> RepositoryError {
    RepositoryError::storage("database", "The database is not available")
}

type Opened = StoreResult<Store>;
type Job = Box<dyn FnOnce(&mut Opened) + Send>;

enum Mode {
    Thread(Sender<Job>),
    Inline(Mutex<Opened>),
}

#[derive(Clone)]
pub struct Db(Arc<Mode>);

impl Global for Db {}

impl Db {
    pub fn spawn(path: PathBuf) -> Db {
        let (sender, receiver) = channel::<Job>();
        let started = std::thread::Builder::new()
            .name("database".into())
            .spawn(move || {
                let mut opened = Store::open(&path);
                while let Ok(job) = receiver.recv() {
                    job(&mut opened);
                }
            });
        if let Err(error) = started {
            eprintln!("missal: could not start the database thread: {error}");
        }
        Db(Arc::new(Mode::Thread(sender)))
    }

    pub fn inline(store: Store) -> Db {
        Db(Arc::new(Mode::Inline(Mutex::new(Ok(store)))))
    }

    pub fn run<T, F>(&self, operation: F) -> impl Future<Output = StoreResult<T>> + use<T, F>
    where
        T: Send + 'static,
        F: FnOnce(&mut Store) -> StoreResult<T> + Send + 'static,
    {
        let (completer, reply) = oneshot::channel();
        let finish = move |opened: &mut Opened| {
            let result = match opened {
                Ok(store) => operation(store),
                Err(error) => Err(error.clone()),
            };
            completer.send(result).ok();
        };
        match &*self.0 {
            Mode::Inline(store) => {
                finish(&mut store.lock().unwrap_or_else(|error| error.into_inner()));
            }
            Mode::Thread(sender) => {
                sender.send(Box::new(finish)).ok();
            }
        }
        reply.map(|outcome| outcome.unwrap_or_else(|_| Err(unavailable())))
    }
}
