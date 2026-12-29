//! Recordings of what this process does, begun and dropped far from where the work is done.

use std::sync::{Arc, Mutex, PoisonError, Weak};

/// Each recording under way, as what it has noted so far. It ends as its owner drops it.
pub struct Recordings<T>(Mutex<Vec<Weak<Mutex<T>>>>);

impl<T> Recordings<T> {
    pub const fn new() -> Recordings<T> {
        Recordings(Mutex::new(Vec::new()))
    }

    pub fn under_way(&self) -> Vec<Weak<Mutex<T>>> {
        let recordings = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        recordings
            .iter()
            .filter(|recording| recording.strong_count() > 0)
            .cloned()
            .collect()
    }
}

impl<T: Default> Recordings<T> {
    pub fn start(&self) -> Arc<Mutex<T>> {
        let noted = Arc::new(Mutex::new(T::default()));
        let mut recordings = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        recordings.retain(|recording| recording.strong_count() > 0);
        recordings.push(Arc::downgrade(&noted));
        noted
    }
}

impl<T> Default for Recordings<T> {
    fn default() -> Recordings<T> {
        Recordings::new()
    }
}

pub fn note_in_each<T>(recordings: &[Weak<Mutex<T>>], note: impl Fn(&mut T)) {
    for noted in recordings.iter().filter_map(Weak::upgrade) {
        note(&mut noted.lock().unwrap_or_else(PoisonError::into_inner));
    }
}
