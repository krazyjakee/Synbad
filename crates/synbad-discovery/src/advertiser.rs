//! mDNS service advertiser.
//!
//! Publishes a `_synbad._tcp.local.` service instance with our identity
//! TXT keys (`v`, `id`, `host`, `port`, `fp`). Drops automatically
//! deregister and broadcast a goodbye packet — other peers reap us
//! promptly instead of waiting for the TTL.

use std::collections::HashMap;

use mdns_sd::{ServiceDaemon, ServiceInfo};

use crate::{Identity, PROTOCOL_VERSION, SERVICE_TYPE};

#[derive(Debug, thiserror::Error)]
pub enum AdvertiseError {
    #[error("mdns: {0}")]
    Mdns(#[from] mdns_sd::Error),
    #[error("invalid display name: {0:?}")]
    BadName(String),
}

/// Inputs that go into the published TXT record. Stored on the
/// [`Advertiser`] so live endpoint and head changes can
/// re-build a `ServiceInfo` with the same identity but a fresh TXT.
#[derive(Clone, PartialEq, Eq)]
struct AdvertisedFields {
    machine_id: String,
    fingerprint: String,
    display_name: String,
    host_name: String,
    service_port: u16,
    sync_port: u16,
    core_port: u16,
    audio_port: u16,
    config_head: String,
}

pub struct Advertiser {
    daemon: ServiceDaemon,
    full_name: String,
    fields: AdvertisedFields,
    interfaces: crate::interfaces::InterfacePolicy,
    reannounce: bool,
}

impl Advertiser {
    /// Start advertising. `display_name` is the user-facing label for the
    /// service instance (e.g. machine hostname). `service_port` is the TCP
    /// port the Synbad daemon listens on for pairing — peers connect to
    /// this port to pair with us. `sync_port` is the TCP port the daemon
    /// listens on for config-sync sessions (separate from pairing so each
    /// has an independent lifecycle and so a sync flood can't starve
    /// pairing). `core_port` is the Synergy/Deskflow Core's input-sharing
    /// port (advertised as TXT for peers that want to wire up a layout
    /// entry directly). `config_head` is the short hash of our current
    /// `VersionedConfig` — peers compare it against theirs to detect
    /// divergence; pass an empty string if config sync isn't active yet.
    pub fn start(
        identity: &Identity,
        display_name: &str,
        service_port: u16,
        sync_port: u16,
        core_port: u16,
        audio_port: u16,
        config_head: &str,
    ) -> Result<Self, AdvertiseError> {
        if display_name.is_empty() || display_name.contains('.') {
            return Err(AdvertiseError::BadName(display_name.to_string()));
        }

        let daemon = ServiceDaemon::new()?;
        let mut interfaces = crate::interfaces::InterfacePolicy::default();
        interfaces.refresh(&daemon)?;

        // Use the machine hostname for the mDNS host record so peers can
        // resolve it via the same daemon's A records. Append `.local.` if
        // it's missing — mdns-sd requires the trailing dot.
        let host_name = match hostname() {
            Ok(h) if !h.is_empty() => ensure_local_dot(&h),
            _ => format!("{}.local.", sanitize(display_name)),
        };

        let fields = AdvertisedFields {
            machine_id: identity.machine_id.to_string(),
            fingerprint: identity.fingerprint.clone(),
            display_name: display_name.to_string(),
            host_name,
            service_port,
            sync_port,
            core_port,
            audio_port,
            config_head: config_head.to_string(),
        };

        let service = build_service_info(&fields, &interfaces.advertised_addresses())?;
        let full_name = service.get_fullname().to_string();
        daemon.register(service)?;
        tracing::info!(%full_name, "mDNS service registered");

        Ok(Advertiser {
            daemon,
            full_name,
            fields,
            interfaces,
            reannounce: false,
        })
    }

    /// Instance names are part of the mDNS record key. Publish the new
    /// key and withdraw the old one on the next refresh.
    pub fn set_display_name(&mut self, name: &str) -> Result<(), AdvertiseError> {
        if name.is_empty() || name.contains('.') {
            return Err(AdvertiseError::BadName(name.to_owned()));
        }
        if self.fields.display_name != name {
            self.fields.display_name = name.to_owned();
            self.reannounce = true;
        }
        Ok(())
    }

    /// Reannounce current endpoints and config head. Registering an
    /// updated record directly avoids a goodbye/reconnect cycle.
    pub fn refresh(
        &mut self,
        service_port: u16,
        sync_port: u16,
        core_port: u16,
        audio_port: u16,
        config_head: &str,
    ) -> Result<(), AdvertiseError> {
        let mut fields = self.fields.clone();
        fields.service_port = service_port;
        fields.sync_port = sync_port;
        fields.core_port = core_port;
        fields.audio_port = audio_port;
        fields.config_head = config_head.to_string();
        self.reannounce |= self.interfaces.refresh(&self.daemon)?;
        if fields == self.fields && !self.reannounce {
            return Ok(());
        }
        let service = build_service_info(&fields, &self.interfaces.advertised_addresses())?;
        let full_name = service.get_fullname().to_owned();
        self.daemon.register(service)?;
        if !self.full_name.eq_ignore_ascii_case(&full_name) {
            self.daemon.unregister(&self.full_name)?;
        }
        self.full_name = full_name;
        // Commit only after successful registration so failures can retry.
        self.fields = fields;
        self.reannounce = false;
        Ok(())
    }

    /// Reannounce audio availability (0 means no listener).
    pub fn set_audio_port(&mut self, audio_port: u16) -> Result<(), AdvertiseError> {
        self.refresh(
            self.fields.service_port,
            self.fields.sync_port,
            self.fields.core_port,
            audio_port,
            &self.fields.config_head.clone(),
        )
    }
}

impl Drop for Advertiser {
    fn drop(&mut self) {
        // Best-effort: unregister so peers see the goodbye immediately and
        // don't wait for TTL expiry.
        if let Ok(rx) = self.daemon.unregister(&self.full_name) {
            let _ = rx.recv_timeout(std::time::Duration::from_secs(1));
        }
        if let Ok(rx) = self.daemon.shutdown() {
            let _ = rx.recv_timeout(std::time::Duration::from_secs(1));
        }
    }
}

fn build_service_info(
    f: &AdvertisedFields,
    addresses: &[std::net::IpAddr],
) -> Result<ServiceInfo, AdvertiseError> {
    let mut props: HashMap<String, String> = HashMap::new();
    props.insert("v".into(), PROTOCOL_VERSION.to_string());
    props.insert("id".into(), f.machine_id.clone());
    props.insert("fp".into(), f.fingerprint.clone());
    props.insert("core_port".into(), f.core_port.to_string());
    props.insert("sync_port".into(), f.sync_port.to_string());
    // Only advertise the audio port when audio is actually running —
    // a zero would be misleading and the lookup falls back to "no
    // outbound dial" on the peer's side anyway.
    if f.audio_port != 0 {
        props.insert("audio_port".into(), f.audio_port.to_string());
    }
    if !f.config_head.is_empty() {
        props.insert("cfg".into(), f.config_head.clone());
    }
    // `host` is informational — peers should use mDNS-resolved A/AAAA
    // records to connect. Useful for diagnostics when several names
    // share a host.
    if let Ok(host) = hostname() {
        props.insert("host".into(), host);
    }

    Ok(ServiceInfo::new(
        SERVICE_TYPE,
        &f.display_name,
        &f.host_name,
        addresses,
        f.service_port,
        props,
    )?)
    // Do not enable addr_auto: mdns-sd enumerates every interface in
    // register(), regardless of its disabled socket selections. That
    // would leak utun/AWDL addresses into an otherwise LAN-only record.
}

fn hostname() -> std::io::Result<String> {
    // Avoid pulling in the `gethostname` crate just for this — read
    // /proc on Linux, fall back to env vars elsewhere. Empty string on
    // failure is fine; the advertiser substitutes the display name.
    #[cfg(unix)]
    {
        if let Ok(s) = std::fs::read_to_string("/proc/sys/kernel/hostname") {
            return Ok(s.trim().to_string());
        }
        if let Ok(s) = std::env::var("HOSTNAME") {
            return Ok(s);
        }
    }
    #[cfg(windows)]
    {
        if let Ok(s) = std::env::var("COMPUTERNAME") {
            return Ok(s);
        }
    }
    Ok(String::new())
}

fn ensure_local_dot(host: &str) -> String {
    let h = host.trim_end_matches('.');
    if h.ends_with(".local") {
        format!("{}.", h)
    } else {
        format!("{}.local.", sanitize(h))
    }
}

fn sanitize(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '-'
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn service_does_not_autofill_excluded_interface_addresses() {
        let fields = AdvertisedFields {
            machine_id: "id".into(),
            fingerprint: "fp".into(),
            display_name: "alpha".into(),
            host_name: "alpha.local.".into(),
            service_port: 24850,
            sync_port: 24851,
            core_port: 24800,
            audio_port: 0,
            config_head: String::new(),
        };
        let allowed = ["192.168.0.37".parse().unwrap()];
        let service = build_service_info(&fields, &allowed).unwrap();
        assert!(!service.is_addr_auto());
        assert_eq!(
            service.get_addresses().iter().copied().collect::<Vec<_>>(),
            allowed
        );
    }
}
