use crate::{
    AddressHistorySource, Ancestry, ChainCutoff, HistoryStatus, MainnetAddressError, Source,
    load_address_history,
};

/// The state and commands for one analysis at a fixed chain cutoff.
pub struct Analysis {
    address: String,
    cutoff: ChainCutoff,
    history_status: HistoryStatus,
    graph: Ancestry,
}

impl Analysis {
    pub fn load(
        address: &str,
        cutoff: ChainCutoff,
        source: &mut dyn AddressHistorySource,
    ) -> Result<Self, MainnetAddressError> {
        let address = address.trim();
        let history = load_address_history(address, cutoff, source)?;
        Ok(Self {
            address: address.to_owned(),
            cutoff: history.cutoff,
            history_status: history.status,
            graph: Ancestry::new(history.outputs),
        })
    }

    pub fn address(&self) -> &str {
        &self.address
    }

    pub fn cutoff(&self) -> ChainCutoff {
        self.cutoff
    }

    pub fn history_status(&self) -> HistoryStatus {
        self.history_status
    }

    pub fn can_trace(&self) -> bool {
        self.history_status.permits_tracing()
    }

    pub fn graph(&self) -> &Ancestry {
        &self.graph
    }

    /// Runs the requested layer when history coverage permits tracing.
    /// Returns whether the command was accepted.
    pub fn trace_layer(&mut self, layer: usize, source: &mut dyn Source) -> bool {
        if !self.can_trace() {
            return false;
        }
        self.graph.trace_layer(layer, source);
        true
    }
}
