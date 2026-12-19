//! One outstanding request on one authorized local directory. The caller must validate that
//! the watched root and fixed subdirectories are still trusted before each enumeration.

use std::{
    fs::{File, OpenOptions},
    io,
    os::windows::{
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::Path,
    path::PathBuf,
    ptr::{null, null_mut},
    sync::{
        mpsc::{sync_channel, Receiver, SyncSender},
        Arc, Mutex,
    },
};
use windows_sys::Win32::{
    Foundation::*,
    Storage::FileSystem::*,
    System::{Threading::*, IO::*},
};

enum Poll {
    Quiet,
    Changes(Vec<PathBuf>),
    Lost,
}
#[derive(Debug, PartialEq, Eq)]
enum Stop {
    Aborted,
    Completed,
    Idle,
}

struct Watch {
    directory: File,
    signal: OwnedHandle,
    pending: bool,
    ov: Box<OVERLAPPED>,
    words: Box<[u32]>,
}

impl Watch {
    pub fn new(root: &Path, capacity: usize) -> io::Result<Self> {
        if !(256..=MAX_BYTES).contains(&capacity) || !capacity.is_multiple_of(4) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let directory = OpenOptions::new()
            .access_mode(FILE_LIST_DIRECTORY)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
            .custom_flags(
                FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED | FILE_FLAG_OPEN_REPARSE_POINT,
            )
            .open(root)?;
        // SAFETY: one manual-reset event owned by this watch until the pending request completes.
        let event = unsafe { CreateEventW(null(), 1, 0, null()) };
        if event.is_null() {
            return Err(io::Error::last_os_error());
        }
        let mut watch = Self {
            directory,
            signal: unsafe { OwnedHandle::from_raw_handle(event) },
            pending: false,
            ov: Box::default(),
            words: vec![0; capacity / 4].into_boxed_slice(),
        };
        watch.arm()?;
        Ok(watch)
    }
    fn arm(&mut self) -> io::Result<()> {
        assert!(!self.pending);
        let event = self.signal.as_raw_handle();
        // SAFETY: prior completion was observed and drained before reusing storage.
        if unsafe { ResetEvent(event) } == 0 {
            return Err(io::Error::last_os_error());
        }
        *self.ov = OVERLAPPED {
            hEvent: event,
            ..Default::default()
        };
        // SAFETY: heap-backed storage with DWORD alignment remains alive through cancel + drain.
        let ok = unsafe {
            ReadDirectoryChangesW(
                self.directory.as_raw_handle(),
                self.words.as_mut_ptr().cast(),
                (self.words.len() * 4) as u32,
                1,
                FILE_NOTIFY_CHANGE_FILE_NAME
                    | FILE_NOTIFY_CHANGE_DIR_NAME
                    | FILE_NOTIFY_CHANGE_ATTRIBUTES,
                null_mut(),
                &raw mut *self.ov,
                None,
            )
        };
        if ok == 0 {
            let e = io::Error::last_os_error();
            if e.raw_os_error() != Some(ERROR_IO_PENDING as i32) {
                return Err(e);
            }
        }
        self.pending = true;
        Ok(())
    }
    // A fatal I/O error is terminal. The caller must retire the index and drop this watch.
    pub fn poll(&mut self, timeout_ms: u32) -> io::Result<Poll> {
        assert!(self.pending);
        // SAFETY: this event is not shared with any other outstanding request.
        match unsafe { WaitForSingleObject(self.signal.as_raw_handle(), timeout_ms) } {
            WAIT_TIMEOUT => return Ok(Poll::Quiet),
            WAIT_OBJECT_0 => (),
            _ => return Err(io::Error::last_os_error()),
        }
        let mut bytes = 0;
        // SAFETY: the signaled manual-reset event belongs to this request.
        let ok = unsafe {
            GetOverlappedResult(
                self.directory.as_raw_handle(),
                &raw const *self.ov,
                &mut bytes,
                1,
            )
        };
        let result = if ok == 0 {
            let e = io::Error::last_os_error();
            if e.raw_os_error() != Some(ERROR_NOTIFY_ENUM_DIR as i32) {
                return Err(e);
            }
            Err(Loss::NotifyEnumDir)
        } else if bytes as usize > self.words.len() * 4 {
            Err(Loss::Malformed)
        } else {
            // SAFETY: Windows has completed its write and the returned size was checked.
            let b = unsafe {
                std::slice::from_raw_parts(self.words.as_ptr().cast::<u8>(), bytes as usize)
            };
            decode(b)
        };
        self.pending = false;
        self.arm()?;
        Ok(match result {
            Ok(changes) => Poll::Changes(changes),
            Err(_) => Poll::Lost,
        })
    }
    fn drain(&mut self) -> io::Result<Stop> {
        if !self.pending {
            return Ok(Stop::Idle);
        }
        let mut bytes = 0;
        // SAFETY: drain even when CancelIoEx reports ERROR_NOT_FOUND (completion raced with stop).
        let ok = unsafe {
            CancelIoEx(self.directory.as_raw_handle(), &raw const *self.ov);
            GetOverlappedResult(
                self.directory.as_raw_handle(),
                &raw const *self.ov,
                &mut bytes,
                1,
            )
        };
        self.pending = false;
        if ok != 0 {
            return Ok(Stop::Completed);
        }
        let e = io::Error::last_os_error();
        if e.raw_os_error() == Some(ERROR_OPERATION_ABORTED as i32) {
            return Ok(Stop::Aborted);
        }
        Err(e)
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        let _ = self.drain();
    }
}
pub const MAX_BYTES: usize = 65536;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Loss {
    ZeroBytes,
    NotifyEnumDir,
    Malformed,
    Unsupported,
    Scope,
}
fn safe_component(s: &str) -> bool {
    !matches!(s, "" | "." | "..")
        && !s.contains([':', '/', '\\', '\r', '\n', '\0'])
        && !s.ends_with([' ', '.'])
}

// Notifications never grant access. The catalog rechecks paths before indexing.
fn decode(input: &[u8]) -> Result<Vec<PathBuf>, Loss> {
    if input.is_empty() {
        return Err(Loss::ZeroBytes);
    }
    if input.len() > MAX_BYTES {
        return Err(Loss::Malformed);
    }
    let mut bytes = input;
    let mut out = Vec::new();
    loop {
        if bytes.len() < 12 {
            return Err(Loss::Malformed);
        }
        let word = |j| u32::from_le_bytes(bytes[j..j + 4].try_into().unwrap()) as usize;
        let (step, kind, n) = (word(0), word(4), word(8));
        if n == 0 || !n.is_multiple_of(2) || n > bytes.len() - 12 {
            return Err(Loss::Malformed);
        }
        let used = n + 12;
        if (step != 0 && (!step.is_multiple_of(4) || step < used || step > bytes.len() - 12))
            || (step == 0 && bytes.len() - used > 3)
        {
            return Err(Loss::Malformed);
        }
        let utf16 = bytes[12..used]
            .as_chunks::<2>()
            .0
            .iter()
            .copied()
            .map(u16::from_le_bytes)
            .collect::<Vec<_>>();
        let path = String::from_utf16(&utf16).map_err(|_| Loss::Malformed)?;
        if !path.split(char::from(92)).all(safe_component) {
            return Err(Loss::Scope);
        }
        if !(1..=5).contains(&kind) {
            return Err(Loss::Unsupported);
        }
        out.push(PathBuf::from(path));
        if step == 0 {
            return Ok(out);
        }
        bytes = &bytes[step..];
    }
}

#[derive(Default)]
struct Pending {
    paths: std::collections::BTreeMap<(usize, String), PathBuf>,
    bytes: usize,
    lost: bool,
}
impl Pending {
    // Coalesce bursts even while the initial scan is still running. No timer or
    // polling thread. Bound both the number and the length of queued names.
    fn add(&mut self, root: usize, event: Poll) {
        if self.lost {
            return;
        }
        match event {
            Poll::Changes(paths) => {
                for p in paths {
                    let k = (root, p.to_string_lossy().to_lowercase());
                    if !self.paths.contains_key(&k) {
                        self.bytes += k.1.len() + p.as_os_str().len();
                    }
                    self.paths.insert(k, p);
                    if self.paths.len() > 32_768 || self.bytes > 8 * 1024 * 1024 {
                        self.lost = true;
                        break;
                    }
                }
            }
            Poll::Lost => self.lost = true,
            Poll::Quiet => (),
        }
        if self.lost {
            self.paths.clear();
        }
    }
}
pub struct Feed {
    rx: Receiver<()>,
    pending: Arc<Mutex<Pending>>,
}
impl Feed {
    pub fn wait(&self) -> bool {
        self.rx.recv().is_ok()
    }
    pub fn take(&self) -> Option<Vec<(usize, PathBuf)>> {
        let batch = std::mem::take(&mut *self.pending.lock().ok()?);
        if batch.lost {
            return None;
        }
        Some(batch.paths.into_iter().map(|((i, _), p)| (i, p)).collect())
    }
}
pub struct Subscription(Arc<OwnedHandle>, Option<std::thread::JoinHandle<()>>);
impl Drop for Subscription {
    fn drop(&mut self) {
        // SAFETY: the listener owns a second reference until it cancels outstanding reads.
        unsafe {
            SetEvent(self.0.as_raw_handle());
        }
        if let Some(worker) = self.1.take() {
            let _ = worker.join();
        }
    }
}
fn run(
    roots: Vec<super::Root>,
    stop: Arc<OwnedHandle>,
    tx: SyncSender<()>,
    ready: SyncSender<()>,
    pending: Arc<Mutex<Pending>>,
) -> io::Result<()> {
    let mut watches = Vec::new();
    for root in roots {
        root.validate().map_err(|_| io::ErrorKind::InvalidInput)?;
        watches.push(Watch::new(&root.path, MAX_BYTES)?);
        root.validate().map_err(|_| io::ErrorKind::InvalidInput)?;
    }
    let mut signals = vec![stop.as_raw_handle()];
    signals.extend(watches.iter().map(|w| w.signal.as_raw_handle()));
    if ready.send(()).is_err() {
        return Ok(());
    }
    loop {
        // SAFETY: watches and shutdown signal stay owned by this thread through the wait.
        let i =
            unsafe { WaitForMultipleObjects(signals.len() as u32, signals.as_ptr(), 0, INFINITE) };
        if i == WAIT_OBJECT_0 {
            return Ok(());
        }
        let index = i.wrapping_sub(WAIT_OBJECT_0 + 1) as usize;
        let Some(w) = watches.get_mut(index) else {
            return Err(io::Error::last_os_error());
        };
        let batch = w.poll(0)?;
        if matches!(batch, Poll::Quiet) {
            continue;
        }
        pending
            .lock()
            .map_err(|_| io::Error::other("watch"))?
            .add(index, batch);
        // One outstanding wake is sufficient. New arrivals share the same batch.
        if let Err(std::sync::mpsc::TrySendError::Disconnected(_)) = tx.try_send(()) {
            return Ok(());
        }
    }
}
pub fn subscribe(roots: &[super::Root]) -> io::Result<(Subscription, Feed)> {
    // SAFETY: unnamed manual-reset cancellation signal. At most 26 volumes plus stop.
    if roots.is_empty() || roots.len() > 26 {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let handle = unsafe { CreateEventW(null(), 1, 0, null()) };
    if handle.is_null() {
        return Err(io::Error::last_os_error());
    }
    let stop = Arc::new(unsafe { OwnedHandle::from_raw_handle(handle) });
    let cancel = stop.clone();
    let (tx, rx) = sync_channel(1);
    let (ready, started) = sync_channel(1);
    let pending = Arc::new(Mutex::new(Pending::default()));
    let queue = pending.clone();
    let roots = roots.to_vec();
    let worker = std::thread::Builder::new()
        .name("quickfind-changes".into())
        .spawn(move || {
            let _ = run(roots, stop, tx, ready, queue);
        })?;
    let subscription = Subscription(cancel, Some(worker));
    started.recv().map_err(|_| io::ErrorKind::NotConnected)?;
    Ok((subscription, Feed { rx, pending }))
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::{Library, Root};
    use std::{
        fs,
        time::{Duration, Instant},
    };
    #[test]
    fn coalesced_spelling_and_loss() {
        let mut b = Pending::default();
        b.add(0, Poll::Changes(vec!["old".into(), "OLD".into()]));
        b.add(1, Poll::Changes(vec!["old".into()]));
        assert_eq!(b.paths.len(), 2);
        assert_eq!(b.paths[&(0, "old".into())], Path::new("OLD"));
        b.add(0, Poll::Lost);
        b.add(0, Poll::Changes(vec!["ignored".into()]));
        assert!(b.lost && b.paths.is_empty());
    }
    #[test]
    fn parse_untrusted_paths() {
        assert_eq!(decode(&[]), Err(Loss::ZeroBytes));
        assert_eq!(decode(&[0; 12]), Err(Loss::Malformed));
        for (name, valid) in [
            ("dir\\扩展名.pdf", true),
            ("..\\test", false),
            ("a:b", false),
            ("x.\\file", false),
        ] {
            let mut packet = vec![0; 12];
            packet[4] = 1;
            let b: Vec<_> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
            packet[8] = b.len() as u8;
            packet.extend(b);
            assert_eq!(decode(&packet).is_ok(), valid);
        }
    }
    #[test]
    fn two_native_watches_and_stop() {
        let tmp = tempfile::Builder::new()
            .prefix("quickfind-events-")
            .tempdir_in(std::env::current_dir().unwrap())
            .unwrap();
        let roots = ["one", "two"].map(|name| {
            let p = tmp.path().join(name);
            fs::create_dir(&p).unwrap();
            Root::grant(p).unwrap()
        });
        let (sub, feed) = subscribe(&roots).unwrap();
        let mut db = Library::scan(roots.to_vec(), || false, |_| {}).unwrap();
        let until = |db: &mut Library, files, needle: &str| {
            let end = Instant::now() + Duration::from_secs(8);
            loop {
                feed.rx
                    .recv_timeout(end.saturating_duration_since(Instant::now()))
                    .unwrap();
                for (i, p) in feed.take().unwrap() {
                    db.reconcile(i, &p).unwrap();
                }
                if db.stats.files == files
                    && (needle.is_empty() || db.files.current_rows().any(|n| n.ends_with(needle)))
                {
                    return;
                }
            }
        };
        let x = roots[0].path.join("test.txt");
        let y = roots[1].path.join("你好.md");
        fs::write(&x, b"").unwrap();
        until(&mut db, 1, "test.txt");
        fs::rename(&x, &y).unwrap();
        until(&mut db, 1, "你好.md");
        fs::remove_file(y).unwrap();
        until(&mut db, 0, "");
        drop(sub);
        while feed.rx.recv_timeout(Duration::from_secs(4)).is_ok() {}
        assert!(matches!(
            feed.rx.try_recv(),
            Err(std::sync::mpsc::TryRecvError::Disconnected)
        ));
    }
}
