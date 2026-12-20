#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct RouteId(pub(super) u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct RunId {
    pub(super) sequence: u64,
    pub(super) route: Option<RouteId>,
}

pub(super) enum FailedStep {
    Cutoff,
    History,
    Layer(usize),
    Node(usize),
    TorCheck,
}
