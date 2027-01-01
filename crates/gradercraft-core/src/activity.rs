//! What this server is doing at the moment, so that an update never
//! interrupts it: every request that may change something, and every piece of
//! background work, is listed here while it runs.
//!
//! Work is listed by a [`Doing`] that takes it off the list when dropped,
//! also when the work fails or panics. So work that has stopped, for
//! whatever reason, can never hold an update back.
//!
//! Just before an update is installed the list is closed ([`Activities::close`]):
//! new requests are then refused, the ones being answered finish, and what
//! is left is background work.

use std::collections::BTreeMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// How long a request without a name of its own runs before it is worth
/// telling the person about: most are over before anyone could read it.
const SHORT: Duration = Duration::from_secs(2);
/// What a request without a name of its own is called.
const CHANGE: &str = "A change is being saved";

/// The list. Its clones share it.
#[derive(Clone, Default)]
pub struct Activities(Arc<Shared>);

#[derive(Default)]
struct Shared {
    list: Mutex<List>,
    /// Notified each time something is taken off the list.
    ended: Condvar,
}

#[derive(Default)]
struct List {
    closed: bool,
    /// The number the next entry gets, so they stay in the order they began.
    next: u64,
    running: BTreeMap<u64, Entry>,
}

struct Entry {
    /// In words for the person; none for an ordinary short request.
    what: Option<&'static str>,
    /// A request being answered, as opposed to background work.
    request: bool,
    since: Instant,
}

impl Activities {
    fn list(&self) -> MutexGuard<'_, List> {
        self.0.list.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn add(&self, list: &mut List, what: Option<&'static str>, request: bool) -> Doing {
        let number = list.next;
        list.next += 1;
        let since = Instant::now();
        list.running.insert(
            number,
            Entry {
                what,
                request,
                since,
            },
        );
        Doing {
            activities: self.clone(),
            number,
        }
    }

    /// List background work, called `what` ("Scans are being processed"),
    /// until the result is dropped. Allowed while the list is closed too: it
    /// is started by a request that was let in before.
    pub fn begin(&self, what: &'static str) -> Doing {
        self.add(&mut self.list(), Some(what), false)
    }

    /// List a request until the result is dropped. `None` when the list is
    /// closed: the request must then be refused.
    pub fn admit(&self, what: Option<&'static str>) -> Option<Doing> {
        let mut list = self.list();
        (!list.closed).then(|| self.add(&mut list, what, true))
    }

    /// What is running now, in words for the person, each once and in the
    /// order it began.
    pub fn running(&self) -> Vec<String> {
        let mut found: Vec<String> = Vec::new();
        for entry in self.list().running.values() {
            let what = match entry.what {
                Some(what) => what,
                None if entry.since.elapsed() >= SHORT => CHANGE,
                None => continue,
            };
            if !found.iter().any(|known| known == what) {
                found.push(what.into());
            }
        }
        found
    }

    /// Refuse new requests until the result is dropped. `None` when they are
    /// refused already.
    pub fn close(&self) -> Option<Closed> {
        let mut list = self.list();
        if list.closed {
            return None;
        }
        list.closed = true;
        Some(Closed(self.clone()))
    }
}

/// Something running: dropping it takes it off the list.
pub struct Doing {
    activities: Activities,
    number: u64,
}

impl Drop for Doing {
    fn drop(&mut self) {
        self.activities.list().running.remove(&self.number);
        self.activities.0.ended.notify_all();
    }
}

/// While this is kept, new requests are refused.
pub struct Closed(Activities);

impl Closed {
    /// Wait until every request let in earlier is answered, at most `limit`.
    /// Returns whether they all were. Background work is not waited for.
    /// This blocks: call it off the async threads.
    pub fn wait_for_requests(&self, limit: Duration) -> bool {
        let waiting = |list: &mut List| list.running.values().any(|entry| entry.request);
        let (_list, timeout) = self
            .0
            .0
            .ended
            .wait_timeout_while(self.0.list(), limit, waiting)
            .unwrap_or_else(|e| e.into_inner());
        !timeout.timed_out()
    }
}

impl Drop for Closed {
    fn drop(&mut self) {
        self.0.list().closed = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn work_is_listed_once_in_order_and_goes_when_it_ends_or_panics() {
        let activities = Activities::default();
        let scans = activities.begin("Scans are being processed");
        let more = activities.begin("Scans are being processed");
        let ai = activities.begin("The AI is drafting grades");
        assert_eq!(
            activities.running(),
            ["Scans are being processed", "The AI is drafting grades"]
        );
        drop(scans);
        assert_eq!(activities.running().len(), 2);
        drop(more);
        assert_eq!(activities.running(), ["The AI is drafting grades"]);
        let stopped = std::thread::spawn(move || {
            let _ai = ai;
            panic!("the work stopped");
        });
        assert!(stopped.join().is_err());
        assert!(activities.running().is_empty());
    }

    #[test]
    fn an_ordinary_request_is_told_only_when_it_takes_long() {
        let activities = Activities::default();
        let request = activities.admit(None).unwrap();
        assert!(activities.running().is_empty());
        let long_ago = Instant::now().checked_sub(SHORT).unwrap();
        activities
            .list()
            .running
            .get_mut(&request.number)
            .unwrap()
            .since = long_ago;
        assert_eq!(activities.running(), [CHANGE]);
        let _upload = activities.admit(Some("A scan is being uploaded")).unwrap();
        assert_eq!(activities.running(), [CHANGE, "A scan is being uploaded"]);
    }

    #[test]
    fn a_closed_list_refuses_requests_and_waits_for_those_let_in() {
        let activities = Activities::default();
        let request = activities.admit(None).unwrap();
        let closed = activities.close().unwrap();
        assert!(activities.close().is_none());
        assert!(activities.admit(None).is_none());
        // Still being answered.
        assert!(!closed.wait_for_requests(Duration::from_millis(20)));
        // It starts background work before it is answered.
        let work = activities.begin("Scans are being processed");
        let answered = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            drop(request);
        });
        assert!(closed.wait_for_requests(Duration::from_secs(20)));
        answered.join().unwrap();
        assert_eq!(activities.running(), ["Scans are being processed"]);
        drop(work);
        drop(closed);
        assert!(activities.admit(None).is_some());
    }
}
