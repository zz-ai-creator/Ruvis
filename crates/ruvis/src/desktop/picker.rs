use super::*;
/// A trusted host must validate user activation before requesting a picker.
#[derive(Clone, Debug)]
pub struct FilePickRequest {
    /// Host correlation token.
    pub id: u64,
    /// Extension hints including a leading dot, e.g. .png. Empty accepts all.
    pub extensions: Vec<String>,
    /// Allow more than one selection.
    pub multiple: bool,
}
/// Private to the trusted application. Never pass paths directly into templates.
#[derive(Debug)]
pub enum FilePickResult {
    /// User-selected paths. Filters are hints, not validation.
    Selected(Vec<std::path::PathBuf>),
    /// User dismissed the picker.
    Cancelled,
    /// Unavailable platform, unavailable owner or dialog error.
    Failed(String),
}
pub(super) struct Job(FilePickRequest, Box<dyn FnOnce(u64, FilePickResult) + Send>);
impl Wake {
    /// Queue one owned file picker. Returns queue acceptance, not completion.
    /// Windows delivers the result from a worker. Failures can also arrive on the
    /// event thread. Discard stale requests on teardown and wake the host on delivery.
    pub fn pick_files(
        &self,
        request: FilePickRequest,
        done: impl FnOnce(u64, FilePickResult) + Send + 'static,
    ) -> bool {
        self.send(Message::Pick(Job(request, Box::new(done))))
    }
}
impl Job {
    pub(super) fn fail(self, message: &str) {
        (self.1)(self.0.id, FilePickResult::Failed(message.into()));
    }
    pub(super) fn start(self, owner: Option<&Arc<Window>>, busy: &mut std::sync::Weak<()>) {
        #[cfg(not(windows))]
        {
            let _ = (owner, busy);
            self.fail("file picker unsupported");
        }
        #[cfg(windows)]
        {
            let Some(owner) = owner.cloned() else {
                return self.fail("owner unavailable");
            };
            if busy.upgrade().is_some() {
                return self.fail("file picker already open");
            }
            let Ok(owner) = ruvis_surface_win::PickerOwner::new(owner) else {
                return self.fail("owner handle unavailable");
            };
            let token = Arc::new(());
            *busy = Arc::downgrade(&token);
            let (tx, rx) = std::sync::mpsc::channel::<Job>();
            let spawned = std::thread::Builder::new()
                .name("ruvis-picker".into())
                .spawn(move || {
                    let Ok(Job(request, done)) = rx.recv() else {
                        return;
                    };
                    let result = match owner.pick_files(&request.extensions, request.multiple) {
                        Ok(Some(files)) => FilePickResult::Selected(files),
                        Ok(None) => FilePickResult::Cancelled,
                        Err(e) => FilePickResult::Failed(e.to_string()),
                    };
                    drop(token);
                    done(request.id, result);
                });
            if let Err(err) = spawned {
                return self.fail(&err.to_string());
            }
            if let Err(err) = tx.send(self) {
                err.0.fail("picker worker unavailable");
            }
        }
    }
}

#[cfg(all(test, windows))]
#[test]
#[ignore = "interactive Windows picker, cancel without selecting a file"]
fn owned_picker_cancel() {
    let scene = Scene::new(320, 160, 1.).unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let mut started = false;
    run("Ruvis owned picker regression", scene, move |_, _, wake| {
        if started {
            return;
        }
        started = true;
        let close = wake.clone();
        let tx = tx.clone();
        assert!(wake.pick_files(
            FilePickRequest {
                id: 42,
                multiple: true,
                extensions: std::vec![".txt".into()]
            },
            move |id, result| {
                tx.send((id, result)).unwrap();
                close.close();
            }
        ));
    })
    .unwrap();
    let (id, result) = rx.try_recv().unwrap();
    assert_eq!(id, 42);
    if let Some(path) = std::env::var_os("RUVIS_PICKER_FIXTURE") {
        let FilePickResult::Selected(files) = result else {
            std::panic!("expected selection")
        };
        assert_eq!(files, [std::path::PathBuf::from(path)]);
    } else {
        assert!(matches!(result, FilePickResult::Cancelled));
    }
}
