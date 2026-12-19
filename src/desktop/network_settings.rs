use super::{
    AppSettings, ExplorerApp, FailedStep, HttpRoute, ProviderSelectionError, TorSocksEndpoint,
};
use eframe::egui;

impl ExplorerApp {
    pub(super) fn tor_endpoint(&self) -> Option<TorSocksEndpoint> {
        match self.preferences.route {
            Some(HttpRoute::Tor(endpoint)) => Some(endpoint),
            _ => None,
        }
    }

    pub(super) fn tor_analysis_blocked(&self) -> bool {
        self.tor_endpoint()
            .is_some_and(|endpoint| self.tor_checks.is_blocked(endpoint))
    }

    pub(super) fn start_tor_check(&mut self, context: &egui::Context) {
        if self.network_busy() {
            return;
        }
        if let (Some(endpoint), Some(network)) = (self.tor_endpoint(), self.network.clone()) {
            if matches!(self.unreachable_proxy, Some((FailedStep::TorCheck, _))) {
                self.unreachable_proxy = None;
            }
            self.tor_checks.start(
                self.session.route_id,
                endpoint,
                move || network.check_tor(),
                context.clone(),
            );
        }
    }

    pub(super) fn apply_settings(
        &mut self,
        mut draft: AppSettings,
    ) -> Result<(), ProviderSelectionError> {
        draft.normalize_provider(&self.preferences)?;
        let route_changed = draft.route != self.preferences.route;
        if route_changed && self.network_busy() {
            return Err(ProviderSelectionError::NetworkBusy);
        }
        let replace_network = route_changed || (draft.route.is_some() && self.network.is_none());
        let new_network = if replace_network {
            draft
                .route
                .clone()
                .map(|route| self.providers.network(route))
                .transpose()?
        } else {
            None
        };
        let network = if replace_network {
            new_network.as_ref()
        } else {
            self.network.as_ref()
        };
        let provider_changed = draft.provider != self.preferences.provider;
        if replace_network || provider_changed {
            let provider = self.providers.resolve(&draft.provider, network)?;
            if draft.uses_custom_esplora()
                && let Some(endpoint) = provider.online_endpoint()
            {
                draft.provider.custom_esplora_url = endpoint.to_owned();
            }
            if provider_changed && let Some(address) = provider.example_address() {
                self.address = address.to_owned();
                self.address_error = None;
            }
            self.configured_provider = Some(provider);
        }

        if replace_network {
            self.network = new_network;
        }
        if route_changed {
            self.session.change_route();
            self.unreachable_proxy = None;
        }
        self.preferences = draft;
        Ok(())
    }
}
