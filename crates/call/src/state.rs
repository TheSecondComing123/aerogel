// The call's state machine, kept pure so every transition is tested without a server.
use livekit::DisconnectReason;

#[derive(Debug, Clone, PartialEq)]
pub enum State {
    /// Getting ready: devices can be tried and picked, nothing is sent.
    Waiting,
    /// We asked, and the host has to let us in.
    Knocking,
    Connecting,
    Connected,
    Reconnecting,
    Ended(Reason),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Reason {
    HungUp,
    ConnectionLost,
    /// The Mac slept for so long that the others saw us leave.
    Slept,
    /// Removed by the server: kicked, room deleted or closed, or the same identity joined
    /// elsewhere.
    Removed,
    /// Why, as a sentence to show.
    JoinFailed(&'static str),
    /// A bug: the call thread panicked.
    Failed,
}

#[derive(Debug)]
pub enum Input {
    Connected,
    Reconnecting,
    Disconnected(DisconnectReason),
    /// Reconnecting took too long.
    GaveUp,
    Slept,
    Left,
}

/// Nothing leaves `Ended`.
pub fn step(state: &State, input: Input) -> State {
    use Input as I;
    match (state, input) {
        (State::Ended(_), _) => state.clone(),
        (_, I::Left) => State::Ended(Reason::HungUp),
        (_, I::GaveUp) => State::Ended(Reason::ConnectionLost),
        (_, I::Slept) => State::Ended(Reason::Slept),
        (_, I::Connected) => State::Connected,
        (_, I::Reconnecting) => State::Reconnecting,
        // After the SDK gives up, the reason is whatever started the episode, often
        // UnknownReason, so anything but our own leave counts as lost.
        (State::Reconnecting, I::Disconnected(DisconnectReason::ClientInitiated)) => {
            State::Ended(Reason::HungUp)
        }
        (State::Reconnecting, I::Disconnected(_)) => State::Ended(Reason::ConnectionLost),
        (_, I::Disconnected(reason)) => State::Ended(match reason {
            DisconnectReason::ClientInitiated => Reason::HungUp,
            DisconnectReason::ParticipantRemoved
            | DisconnectReason::RoomDeleted
            | DisconnectReason::RoomClosed
            | DisconnectReason::DuplicateIdentity => Reason::Removed,
            _ => Reason::ConnectionLost,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use DisconnectReason as D;

    #[test]
    fn transitions() {
        let lost = State::Ended(Reason::ConnectionLost);
        let cases = [
            (State::Connecting, Input::Connected, State::Connected),
            (State::Connected, Input::Reconnecting, State::Reconnecting),
            (State::Reconnecting, Input::Connected, State::Connected),
            (State::Reconnecting, Input::GaveUp, lost.clone()),
            (State::Connected, Input::Slept, State::Ended(Reason::Slept)),
            (State::Reconnecting, Input::Slept, State::Ended(Reason::Slept)),
            (
                State::Reconnecting,
                Input::Disconnected(D::ParticipantRemoved),
                lost.clone(),
            ),
            (
                State::Reconnecting,
                Input::Disconnected(D::UnknownReason),
                lost.clone(),
            ),
            (
                State::Reconnecting,
                Input::Left,
                State::Ended(Reason::HungUp),
            ),
            (
                State::Connected,
                Input::Disconnected(D::ParticipantRemoved),
                State::Ended(Reason::Removed),
            ),
            (
                State::Connected,
                Input::Disconnected(D::DuplicateIdentity),
                State::Ended(Reason::Removed),
            ),
            (
                State::Connected,
                Input::Disconnected(D::ServerShutdown),
                lost.clone(),
            ),
            (
                State::Connected,
                Input::Disconnected(D::ClientInitiated),
                State::Ended(Reason::HungUp),
            ),
            (State::Connected, Input::Left, State::Ended(Reason::HungUp)),
        ];
        for (from, input, to) in cases {
            let label = format!("{from:?} + {input:?}");
            assert_eq!(step(&from, input), to, "{label}");
        }
    }

    #[test]
    fn ended_is_final() {
        let ended = State::Ended(Reason::HungUp);
        for input in [
            Input::Connected,
            Input::Reconnecting,
            Input::Disconnected(D::ServerShutdown),
            Input::GaveUp,
            Input::Left,
        ] {
            assert_eq!(step(&ended, input), ended);
        }
    }
}
