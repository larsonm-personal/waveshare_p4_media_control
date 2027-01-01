use super::*;
use json_values::{Json, json};

impl Recovery {
    /// Copy only bounded, typed evidence here. Build JSON on the web task.
    pub fn snapshot(&self, ms: u64) -> impl FnOnce() -> Json + Send + use<> {
        let entries: Vec<_> = self.entries().copied().collect();
        let overwritten = self.overwritten();
        let retries = self.retries();
        let counts = self.counts;
        move || {
            let events = entries.into_iter().map(event).collect::<Vec<_>>();
            let workers = Endpoint::ALL
                .into_iter()
                .map(|id| {
                    let c = counts[id as usize];
                    json!({"worker":id.key(), "queued":c.queued, "reports":c.reports,
                       "uncertain":c.uncertain, "rejected":c.rejected, "changes":c.changes})
                })
                .collect::<Vec<_>>();
            json!({"uptimeMs":ms, "overwritten":overwritten, "listenerRetries":retries,
                   "events":events, "workers":workers})
        }
    }
}

fn event(entry: Entry) -> Json {
    let (source, state) = match entry.change {
        Change::Station(s) => (
            "Wi-Fi",
            match s {
                StationState::Offline => "offline",
                StationState::Online => "online",
                StationState::Replaced => "lease replaced",
                StationState::SetupFailed => "setup failed",
            },
        ),
        Change::Listener(s) => (
            "Webmin",
            match s {
                Web::Starting => "starting",
                Web::Ready => "ready",
                Web::Offline => "offline",
                Web::Retry(Retry::Https) => "retry HTTPS",
                Web::Retry(Retry::Identity) => "retry identity",
                Web::Retry(Retry::Approval) => "retry approval",
                Web::Retry(Retry::Setup) => "retry setup",
            },
        ),
        Change::Watching(active) => ("Updates", if active { "resumed" } else { "paused" }),
        Change::Rebound(id) => (id.key(), "bound"),
        Change::Removed(id) => (id.key(), "removed"),
        Change::Service(id, s) => (
            id.key(),
            match s {
                Health::Waiting => "waiting",
                Health::Reporting => "reporting",
                Health::Failed => "failed",
                Health::Stale => "stale",
                Health::Degraded => "degraded",
            },
        ),
    };
    json!({"ms":entry.ms, "source":source, "state":state})
}

#[test]
fn snapshot_survives_eviction_without_reading_later_events() {
    let mut log = Recovery::default();
    for ms in 0..=LIMIT as u64 {
        log.push(ms, Change::Station(StationState::Offline));
    }
    let project = log.snapshot(100);
    log.push(101, Change::Station(StationState::Online));
    let data = project();
    assert_eq!(data["overwritten"], 1);
    assert_eq!(data["uptimeMs"], 100);
    assert_eq!(
        data["events"][0],
        json!({"ms":1,"source":"Wi-Fi","state":"offline"})
    );
    assert_eq!(data["events"][LIMIT - 1]["ms"], LIMIT);
}
