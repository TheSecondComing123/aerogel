//! Room-scoped screen publication policy. SDK calls live in sck_livekit.rs.
use std::collections::{HashMap, HashSet};

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Action {
    RevokeCapture(String),
    Mute(String),
    Remove { id: String, sid: String },
    Ready { generation: u64, id: String },
    Close,
}

struct Lease {
    generation: u64,
    revoked: bool,
    pending: bool,
    granted: bool,
    sid: Option<String>,
    removing: HashSet<String>,
    removed: HashSet<String>,
}

#[derive(Default)]
pub(super) struct Book {
    leases: HashMap<String, Lease>,
    active: Option<String>,
    last_generation: u64,
    closing: bool,
}

impl Book {
    /// Called only once native selection, start acknowledgement and first frame are authorized.
    pub(super) fn begin(&mut self, generation: u64, id: String) -> bool {
        if self.closing || self.active.is_some() || generation <= self.last_generation
            || self.leases.contains_key(&id) || self.leases.values().any(|l| l.pending || l.sid.is_some() || !l.removing.is_empty()) {
            return false;
        }
        self.last_generation = generation;
        self.active = Some(id.clone());
        self.leases.insert(id, Lease { generation, revoked: false, pending: true,
            granted: false, sid: None, removing: HashSet::new(), removed: HashSet::new() });
        true
    }

    /// No authorization is inferred from publication; the owner must explicitly grant it.
    pub(super) fn grant(&mut self, generation: u64, id: &str) -> bool {
        if self.closing || self.active.as_deref() != Some(id) { return false; }
        let Some(lease) = self.leases.get_mut(id) else { return false };
        if lease.generation != generation || lease.revoked || lease.pending || lease.sid.is_none() || lease.granted {
            return false;
        }
        lease.granted = true;
        true
    }

    pub(super) fn authorized(&self, generation: u64, id: &str) -> bool {
        !self.closing && self.active.as_deref() == Some(id) && self.leases.get(id).is_some_and(|l|
            l.generation == generation && l.granted && !l.revoked)
    }

    pub(super) fn contains(&self, id: &str) -> bool { self.leases.contains_key(id) }
    pub(super) fn publishing(&self) -> bool { self.leases.values().any(|lease| lease.pending) }
    pub(super) fn generation(&self, id: &str) -> Option<u64> { self.leases.get(id).map(|lease| lease.generation) }

    pub(super) fn published(&mut self, id: &str, sid: Option<String>) -> Vec<Action> {
        let Some(lease) = self.leases.get_mut(id) else { return vec![] };
        if !lease.pending { return vec![]; }
        lease.pending = false;
        let Some(sid) = sid else {
            // SDK add_track() precedes create_sender(); even an error could leave an
            // offered server publication that never became visible in local publications.
            return self.leave();
        };
        // A LocalTrackRepublished event may already have provided the newer SID.
        if lease.sid.is_none() && !lease.removed.contains(&sid) { lease.sid = Some(sid); }
        if lease.revoked || self.closing {
            let actions = self.remove(id);
            self.release_if_settled(id);
            return actions;
        }
        vec![Action::Ready { generation: lease.generation, id: id.into() }]
    }

    /// `sid` is the track object's latest SID, not one captured before an await.
    pub(super) fn republished(&mut self, id: &str, sid: String) -> Vec<Action> {
        let Some(lease) = self.leases.get_mut(id) else { return vec![] };
        if lease.removed.contains(&sid) { return vec![]; }
        lease.sid = Some(sid);
        if lease.revoked || self.closing { return self.remove(id); }
        vec![]
    }

    pub(super) fn revoke(&mut self, generation: u64) -> Vec<Action> {
        let Some(id) = self.active.clone() else { return vec![] };
        let lease = self.leases.get_mut(&id).unwrap();
        if lease.generation != generation { return vec![]; }
        if lease.revoked { return vec![]; }
        lease.revoked = true;
        lease.granted = false;
        let mut actions = vec![Action::RevokeCapture(id.clone())];
        actions.extend(self.remove(&id));
        actions
    }

    fn remove(&mut self, id: &str) -> Vec<Action> {
        let lease = self.leases.get_mut(id).unwrap();
        let mut actions = vec![Action::Mute(id.into())];
        if let Some(sid) = &lease.sid {
            if lease.removing.insert(sid.clone()) {
                actions.push(Action::Remove { id: id.into(), sid: sid.clone() });
            }
        }
        actions
    }

    pub(super) fn unpublished(&mut self, id: &str, sid: &str, success: bool) -> Vec<Action> {
        let Some(lease) = self.leases.get_mut(id) else { return vec![] };
        if !lease.removing.remove(sid) { return vec![]; }
        if success { lease.removed.insert(sid.into()); }
        if lease.sid.as_deref() == Some(sid) {
            if !success {
                // "Track not found" may mean the SDK is currently republishing it.
                // Do not unlock the next share on an ambiguous result.
                return self.leave();
            }
            lease.sid = None;
        }
        self.release_if_settled(id);
        vec![]
    }

    fn release_if_settled(&mut self, id: &str) {
        if self.settled(id) && self.active.as_deref() == Some(id) { self.active = None; }
    }

    pub(super) fn settled(&self, id: &str) -> bool {
        !self.closing && self.leases.get(id).is_some_and(|l| l.revoked && !l.pending && l.sid.is_none() && l.removing.is_empty())
    }

    /// Once room closure starts, no local share can be authorized again.
    pub(super) fn leave(&mut self) -> Vec<Action> {
        if self.closing { return vec![]; }
        self.closing = true;
        let mut actions = vec![];
        for (id, lease) in &mut self.leases {
            if !lease.revoked { actions.push(Action::RevokeCapture(id.clone())); }
            lease.revoked = true;
            lease.granted = false;
        }
        actions.extend(self.leases.keys().cloned().map(Action::Mute));
        actions.push(Action::Close);
        actions
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn begin(book: &mut Book, generation: u64, id: &str) { assert!(book.begin(generation, id.into())); }
    fn remove(id: &str, sid: &str) -> Action { Action::Remove { id:id.into(), sid:sid.into() } }
    fn mute(id: &str) -> Action { Action::Mute(id.into()) }

    #[test]
    fn close_does_not_acknowledge_an_outstanding_publication() {
        for sid in [None, Some("TR_A".to_string())] {
            let mut b=Book::default();
            begin(&mut b,1,"a");
            assert!(b.publishing());
            assert!(b.leave().contains(&Action::Close));
            assert!(b.publishing());
            b.published("a",sid);
            assert!(!b.publishing());
            assert!(!b.grant(1,"a"));
        }
    }

    #[test]
    fn late_publish_is_never_granted_and_waits_for_actual_removal() {
        let mut b = Book::default();
        begin(&mut b, 1, "a");
        assert!(!b.grant(1, "a"));
        assert_eq!(b.revoke(1), vec![Action::RevokeCapture("a".into()), mute("a")]);
        assert!(!b.begin(2, "b".into()));
        assert_eq!(b.published("a", Some("TR_A".into())), vec![mute("a"), remove("a","TR_A")]);
        assert!(!b.grant(1, "a"));
        b.unpublished("a","TR_A",true);
        assert!(b.settled("a"));
        begin(&mut b, 2, "b");
    }

    #[test]
    fn removed_republish_before_original_completion_does_not_remove_twice() {
        let mut b = Book::default();
        begin(&mut b,1,"a");
        b.revoke(1);
        assert_eq!(b.republished("a","TR_B".into()),vec![mute("a"), remove("a","TR_B")]);
        b.unpublished("a","TR_B",true);
        assert!(!b.begin(2,"b".into()));
        assert_eq!(b.published("a",Some("TR_B".into())),vec![mute("a")]);
        assert!(b.settled("a"));
        begin(&mut b,2,"b");
        assert!(b.republished("a","TR_B".into()).is_empty());
    }

    #[test]
    fn publication_error_is_uncertain_and_fails_closed() {
        let mut b = Book::default();
        begin(&mut b, 1, "a");
        b.revoke(1);
        assert_eq!(b.published("a",None),vec![mute("a"),Action::Close]);
        assert!(!b.begin(2,"b".into()));
    }

    #[test]
    fn reconnect_new_sid_supersedes_old_cleanup() {
        let mut b = Book::default();
        begin(&mut b,1,"a");
        assert_eq!(b.published("a",Some("TR_A".into())), vec![Action::Ready {generation:1,id:"a".into()}]);
        assert!(b.grant(1,"a"));
        assert!(b.authorized(1,"a"));
        b.revoke(1);
        assert_eq!(b.republished("a","TR_B".into()),vec![mute("a"), remove("a","TR_B")]);
        assert!(b.unpublished("a","TR_A",false).is_empty()); // old outcome cannot settle current SID
        assert!(!b.begin(2,"b".into()));
        b.unpublished("a","TR_B",true);
        begin(&mut b,2,"b");
        // Tombstone survives replacement and catches delayed republish of first RTC track.
        assert_eq!(b.republished("a","TR_C".into()),vec![mute("a"),remove("a","TR_C")]);
        assert!(!b.grant(1,"a"));
        assert_eq!(b.published("b",Some("TR_D".into())),vec![Action::Ready {generation:2,id:"b".into()}]);
        assert!(b.grant(2,"b"));
        assert!(b.authorized(2,"b"));
        b.unpublished("a","TR_C",true);
        assert!(b.authorized(2,"b"));
    }

    #[test]
    fn unpublish_error_on_current_sid_blocks_replacement() {
        let mut b = Book::default();
        begin(&mut b,1,"a");
        b.published("a",Some("TR_A".into()));
        b.revoke(1);
        assert_eq!(b.unpublished("a","TR_A",false),vec![mute("a"), Action::Close]);
        assert!(!b.begin(2,"b".into()));
        assert_eq!(b.republished("a","TR_B".into()),vec![mute("a"),remove("a","TR_B")]);
    }

    #[test]
    fn failing_live_publication_revokes_capture_before_close() {
        let mut b = Book::default();
        begin(&mut b,1,"a");
        assert_eq!(b.published("a",None),vec![Action::RevokeCapture("a".into()),mute("a"),Action::Close]);
        assert!(!b.begin(2,"b".into()));
    }

    #[test]
    fn leave_with_revived_tombstone_revokes_current_before_any_mute_and_close() {
        let mut b = Book::default();
        begin(&mut b,1,"a");
        b.published("a",Some("TR_A".into()));
        b.revoke(1);
        b.unpublished("a","TR_A",true);
        begin(&mut b,2,"b");
        b.republished("a","TR_B".into());
        let actions = b.leave();
        assert_eq!(actions.first(),Some(&Action::RevokeCapture("b".into())));
        assert!(actions.contains(&mute("a")) && actions.contains(&mute("b")));
        assert_eq!(actions.last(),Some(&Action::Close));
        assert!(!b.grant(2,"b"));
    }

    #[test]
    fn republish_before_initial_ack_and_leave_revoke_all() {
        let mut b = Book::default();
        begin(&mut b,1,"a");
        assert!(b.republished("a","TR_B".into()).is_empty());
        b.published("a",Some("TR_A".into()));
        assert!(b.grant(1,"a"));
        assert_eq!(b.leave(),vec![Action::RevokeCapture("a".into()),mute("a"),Action::Close]);
        assert!(!b.authorized(1,"a"));
        assert_eq!(b.republished("a","TR_C".into()),vec![mute("a"),remove("a","TR_C")]);
    }
}
