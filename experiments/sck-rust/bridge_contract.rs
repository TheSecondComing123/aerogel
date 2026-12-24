// Portable contract tests coupling the actual native controller and publication lease.
// No SDK call, device, account or network is involved.
// rustc --edition=2024 --test experiments/sck-rust/bridge_contract.rs -o /tmp/aerogel-bridge-contract && /tmp/aerogel-bridge-contract
#![allow(dead_code)]

#[path = "../../crates/call/src/sck_control.rs"]
mod control;
#[path = "../../crates/call/src/sck_lease.rs"]
mod lease;

#[cfg(test)]
mod bridge {
    use super::{control::{Action as CaptureAction, Control}, lease::{Action as RoomAction, Book}};

    fn prepare(native: &mut Control) -> u64 {
        let g = native.request().unwrap();
        assert!(native.selected(g));
        assert!(native.start(g));
        assert!(native.started(g, true).is_empty());
        assert!(native.source_ready(g));
        g
    }

    #[test]
    fn stop_while_publishing_requires_both_native_and_room_barriers() {
        let mut native = Control::new();
        let mut room = Book::default();
        let g = prepare(&mut native);
        assert!(room.begin(g, "track-a".into()));
        assert!(!room.authorized(g, "track-a"));

        assert_eq!(native.stop(g), vec![CaptureAction::Revoke, CaptureAction::StopCapture]);
        let actions = room.revoke(g);
        assert_eq!(actions.first(), Some(&RoomAction::RevokeCapture("track-a".into())));
        assert!(actions.contains(&RoomAction::Mute("track-a".into())));
        native.capture_stopped(g, true);

        let actions = room.published("track-a", Some("TR_A".into()));
        assert_eq!(native.published(g, true), vec![CaptureAction::Unpublish]);
        assert!(actions.contains(&RoomAction::Remove { id: "track-a".into(), sid: "TR_A".into() }));
        assert!(!room.grant(g, "track-a"));
        assert!(native.request().is_none());
        assert!(!room.begin(g + 1, "track-b".into()));

        assert!(room.unpublished("track-a", "TR_A", true).is_empty());
        assert!(room.settled("track-a"));
        native.unpublished(g, true);
        let second = prepare(&mut native);
        assert!(second > g);
        assert!(room.begin(second, "track-b".into()));
        assert!(!room.grant(g, "track-a"));
    }

    #[test]
    fn publication_ready_is_not_the_grant_or_ui_commit() {
        let mut native = Control::new();
        let mut room = Book::default();
        let g = prepare(&mut native);
        assert!(room.begin(g, "track-a".into()));
        assert_eq!(room.published("track-a", Some("TR_A".into())), vec![
            RoomAction::Ready { generation: g, id: "track-a".into() }
        ]);
        // Ready merely reports the SDK result. Do not set Sharing(true) on this.
        assert!(!room.authorized(g, "track-a"));
        assert!(native.published(g, true).is_empty());
        assert!(native.live(g));
        assert!(!room.authorized(g, "track-a"));

        // A Stop occurs between Ready and Grant. A delayed grant cannot resurrect the source.
        assert!(native.stop(g).contains(&CaptureAction::Unpublish));
        assert!(room.revoke(g).contains(&RoomAction::Mute("track-a".into())));
        assert!(!native.live(g));
        assert!(!room.grant(g, "track-a"));
    }

    #[test]
    fn stale_republish_during_new_share_remains_bound_to_original_identity() {
        let mut native = Control::new();
        let mut room = Book::default();
        let first = prepare(&mut native);
        assert!(room.begin(first, "track-a".into()));
        room.published("track-a", Some("TR_A".into()));
        native.published(first, true);
        assert!(room.grant(first, "track-a"));
        native.stop(first);
        room.revoke(first);
        native.capture_stopped(first, true);
        room.unpublished("track-a", "TR_A", true);
        native.unpublished(first, true);

        let second = prepare(&mut native);
        assert!(room.begin(second, "track-b".into()));
        room.published("track-b", Some("TR_B".into()));
        native.published(second, true);
        assert!(room.grant(second, "track-b"));

        let actions = room.republished("track-a", "TR_A_NEW".into());
        assert_eq!(actions, vec![
            RoomAction::Mute("track-a".into()),
            RoomAction::Remove { id: "track-a".into(), sid: "TR_A_NEW".into() },
        ]);
        assert!(native.stop(first).is_empty());
        assert!(native.live(second));
        assert!(!room.authorized(first, "track-a"));
        assert!(room.authorized(second, "track-b"));
    }

    #[test]
    fn ambiguous_add_track_failure_closes_room_even_if_capture_stopped() {
        let mut native = Control::new();
        let mut room = Book::default();
        let g = prepare(&mut native);
        assert!(room.begin(g, "track-a".into()));

        let actions = room.published("track-a", None);
        assert_eq!(actions, vec![
            RoomAction::RevokeCapture("track-a".into()),
            RoomAction::Mute("track-a".into()),
            RoomAction::Close,
        ]);
        assert_eq!(native.published(g, false), vec![CaptureAction::Revoke, CaptureAction::StopCapture]);
        native.capture_stopped(g, true);
        assert!(native.idle()); // This alone must not enable sharing again in this room.
        assert!(!room.begin(g + 1, "track-b".into()));
        assert!(!room.grant(g, "track-a"));
    }

    #[test]
    fn leave_revokes_before_room_close_including_live_capture() {
        let mut native = Control::new();
        let mut room = Book::default();
        let g = prepare(&mut native);
        assert!(room.begin(g, "track-a".into()));
        room.published("track-a", Some("TR_A".into()));
        native.published(g, true);
        assert!(room.grant(g, "track-a"));
        let capture_actions = native.stop(g);
        assert_eq!(capture_actions.first(), Some(&CaptureAction::Revoke));
        let room_actions = room.leave();
        assert_eq!(room_actions, vec![
            RoomAction::RevokeCapture("track-a".into()),
            RoomAction::Mute("track-a".into()),
            RoomAction::Close,
        ]);
        assert!(!room.authorized(g, "track-a"));
        assert!(!room.grant(g, "track-a"));
        assert!(!room.begin(g+1, "track-b".into()));
    }
}
