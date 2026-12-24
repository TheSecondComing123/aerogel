//! Pure ownership of participant-scoped playout overrides. Only the call
//! event loop writes media setters, as it serializes subscription events and
//! generation-tagged statistics results.
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Override {
    delay: Option<f64>,
}

impl Override {
    pub(super) fn update(&mut self, delay: Option<f64>, set: impl FnOnce(Option<f64>)) {
        self.delay = delay;
        set(delay);
    }

    /// Restore only an outstanding override, exactly once.
    pub(super) fn restore(&mut self, set: impl FnOnce(Option<f64>)) {
        if self.delay.take().is_some() { set(None); }
    }

    pub(super) fn delay(&self) -> Option<f64> { self.delay }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Mic {
    pub(super) publication: String,
    pub(super) rtc: String,
}

struct Slot<T> {
    mic: Mic,
    generation: u64,
    owner: T,
}

/// One current microphone owner per participant incarnation (participant SID,
/// not display identity). Each owner is uniquely generation-tagged, including
/// resubscription of the same microphone publication and RTC track ID.
pub(super) struct Slots<T> {
    next: u64,
    participants: HashMap<String, Slot<T>>,
}

impl<T> Default for Slots<T> {
    fn default() -> Self { Self { next: 0, participants: HashMap::new() } }
}

impl<T> Slots<T> {
    pub(super) fn replace(&mut self, participant: String, mic: Mic, make: impl FnOnce(u64) -> T) {
        // Previous owner's Drop removes the override before a new owner exists.
        drop(self.participants.remove(&participant));
        self.next = self.next.checked_add(1).expect("microphone generation overflow");
        let generation=self.next;
        self.participants.insert(participant, Slot { mic, generation, owner:make(generation) });
    }

    pub(super) fn is_mic(&self, participant: &str, mic: &Mic) -> bool {
        self.participants.get(participant).is_some_and(|slot| &slot.mic == mic)
    }

    pub(super) fn take_mic(&mut self, participant: &str, mic: &Mic) -> Option<T> {
        if self.is_mic(participant,mic) {
            self.participants.remove(participant).map(|slot|slot.owner)
        } else { None }
    }

    pub(super) fn stop_generation(&mut self, participant: &str, generation: u64) {
        if self.participants.get(participant).is_some_and(|slot| slot.generation == generation) {
            self.participants.remove(participant);
        }
    }

    pub(super) fn stop_participant(&mut self, participant: &str) {
        self.participants.remove(participant);
    }

    pub(super) fn get(&self, participant: &str) -> Option<&T> {
        self.participants.get(participant).map(|slot| &slot.owner)
    }

    pub(super) fn get_current(&mut self, participant: &str, generation: u64) -> Option<(&Mic,&mut T)> {
        self.participants.get_mut(participant)
            .filter(|slot| slot.generation == generation)
            .map(|slot| (&slot.mic,&mut slot.owner))
    }

    pub(super) fn clear(&mut self) { self.participants.clear(); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    fn mic(publication: &str, rtc: &str) -> Mic {
        Mic { publication:publication.into(), rtc:rtc.into() }
    }

    #[test]
    fn restore_default_once_only_for_an_outstanding_override() {
        let mut state=Override::default();
        let mut writes=vec![];
        state.restore(|_|panic!("no installed override"));
        state.update(Some(0.4),|d|writes.push(d));
        state.restore(|d|writes.push(d));
        state.restore(|_|panic!("already restored"));
        assert_eq!(state.delay(),None);
        assert_eq!(writes,vec![Some(0.4),None]);
        state.update(None, |_| {});
        state.restore(|_|panic!("no installed override"));
    }

    #[test]
    fn old_owner_drops_before_new_owner_and_stale_reports_are_ignored() {
        struct Owner {
            name: &'static str,
            override_state: Override,
            writes: Rc<RefCell<Vec<(&'static str,Option<f64>)>>>,
        }
        impl Drop for Owner {
            fn drop(&mut self) {
                self.override_state.restore(|d| self.writes.borrow_mut().push((self.name,d)));
            }
        }
        let mut slots=Slots::default();
        let writes=Rc::new(RefCell::new(vec![]));
        let (mut old,mut new)=(0,0);
        slots.replace("participant-a".into(),mic("TR_A","same"),|generation| {
            old=generation;
            let mut override_state=Override::default();
            override_state.update(Some(0.4),|d|writes.borrow_mut().push(("old",d)));
            Owner { name:"old",override_state,writes:writes.clone() }
        });
        slots.replace("participant-a".into(),mic("TR_A","same"),|generation| {
            new=generation;
            // Even resubscription with the same IDs must invalidate late stats.
            assert_eq!(writes.borrow().last(),Some(&("old",None)));
            let mut override_state=Override::default();
            override_state.update(Some(0.2),|d|writes.borrow_mut().push(("new",d)));
            Owner { name:"new",override_state,writes:writes.clone() }
        });
        assert!(new>old);
        assert!(slots.get_current("participant-a",old).is_none());
        slots.stop_generation("participant-a",old); // queued old worker failure
        assert!(slots.get_current("participant-a",new).is_some());
        slots.stop_generation("participant-a",new); // current worker failure
        assert!(slots.get("participant-a").is_none());
        assert_eq!(*writes.borrow(),vec![("old",Some(0.4)),("old",None),("new",Some(0.2)),("new",None)]);
    }

    #[test]
    fn stale_unsubscribe_and_other_participant_cannot_stop_replacement() {
        let mut slots=Slots::default();
        slots.replace("participant-a".into(),mic("TR_A","first"),|_|1);
        slots.replace("participant-a".into(),mic("TR_A","second"),|_|2);
        slots.replace("participant-b".into(),mic("TR_B","same"),|_|3);
        assert!(!slots.is_mic("participant-a",&mic("TR_A","first")));
        assert!(slots.is_mic("participant-a",&mic("TR_A","second")));
        assert_eq!(slots.take_mic("participant-a",&mic("TR_A","first")),None);
        assert_eq!(slots.get("participant-a"),Some(&2));
        assert_eq!(slots.get("participant-b"),Some(&3));
        assert_eq!(slots.take_mic("participant-a",&mic("TR_A","second")),Some(2));
        assert_eq!(slots.get("participant-a"),None);
        slots.stop_participant("participant-b");
        assert_eq!(slots.get("participant-b"),None);
    }

    #[test]
    fn room_owner_drop_releases_all_active_slots_even_without_unsubscribe_events() {
        struct Owner(Rc<RefCell<u32>>);
        impl Drop for Owner { fn drop(&mut self) { *self.0.borrow_mut()+=1; } }
        let drops=Rc::new(RefCell::new(0));
        let mut slots=Slots::default();
        slots.replace("a".into(),mic("TR_A","one"),|_|Owner(drops.clone()));
        slots.replace("b".into(),mic("TR_B","two"),|_|Owner(drops.clone()));
        slots.clear();
        assert_eq!(*drops.borrow(),2);
        drop(slots);
        assert_eq!(*drops.borrow(),2);
    }
}
