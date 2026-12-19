use std::sync::Mutex;

/// The latest observation for a configured SOCKS route.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SocksStatus {
    #[default]
    Unchecked,
    Connecting,
    Responded,
    ConnectFailed,
    Unknown,
}

// Ordered by precedence when all requests in a group have settled.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum ResponsePhase {
    #[default]
    Unknown,
    Responded,
    ConnectFailed,
}

#[derive(Default)]
struct Observations {
    last: SocksStatus,
    active: usize,
}

#[derive(Default)]
pub(super) struct SocksObservations(Mutex<Observations>);

impl SocksObservations {
    pub(super) fn status(&self) -> SocksStatus {
        let state = self.0.lock().expect("SOCKS observations");
        if state.active > 0
            && matches!(
                state.last,
                SocksStatus::Unchecked | SocksStatus::ConnectFailed
            )
        {
            SocksStatus::Connecting
        } else {
            state.last
        }
    }

    pub(super) fn begin(&self) -> ObservationGroup<'_> {
        self.0.lock().expect("SOCKS observations").active += 1;
        ObservationGroup {
            observations: Some(self),
        }
    }

    fn end(&self, phase: Option<ResponsePhase>) {
        let mut state = self.0.lock().expect("SOCKS observations");
        state.active -= 1;
        if let Some(phase) = phase {
            state.last = match phase {
                ResponsePhase::Unknown => SocksStatus::Unknown,
                ResponsePhase::Responded => SocksStatus::Responded,
                ResponsePhase::ConnectFailed => SocksStatus::ConnectFailed,
            };
        }
    }
}

pub(super) struct ObservationGroup<'a> {
    observations: Option<&'a SocksObservations>,
}

impl ObservationGroup<'_> {
    pub(super) fn finish(mut self, phase: ResponsePhase) {
        self.observations
            .take()
            .expect("active SOCKS observations")
            .end(Some(phase));
    }
}

impl Drop for ObservationGroup<'_> {
    fn drop(&mut self) {
        if let Some(observations) = self.observations {
            observations.end(None);
        }
    }
}
