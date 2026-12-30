use super::*;
use crate::observation::Endpoint;
use assistant_client::{self as assistant, Reading, RequestError};
use std::time::SystemTime;

pub struct Observer {
    endpoint: Endpoint,
    index: usize,
    worker: Worker<String, Reading>,
}
impl Observer {
    pub fn new(doc: &Json) -> Result<Self> {
        let endpoint = Endpoint::parse(&doc["home_assistant"])?;
        let server = endpoint.server.clone();
        let worker = Worker::new(move || {
            move |id: String| {
                #[cfg(windows)]
                {
                    assistant::desktop_read(&server, &id)
                }
                #[cfg(not(windows))]
                {
                    let _ = (&server, id);
                    Err(RequestError::Session("Desktop connection unavailable"))
                }
            }
        })?;
        Ok(Self {
            endpoint,
            index: 0,
            worker,
        })
    }
    pub fn retry(&mut self) {
        for s in &mut self.endpoint.sources {
            s.entity.retry();
        }
    }
    pub fn tick(&mut self, now: u64, settings: Settings) -> Dashboard {
        if let Some((started, reply)) = self.worker.take() {
            let result = reply.unwrap_or(Err(RequestError::Session("Reader stopped")));
            self.endpoint.sources[self.index]
                .entity
                .record(result, started, now);
        }
        let utc = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let frame = views::observed(&self.endpoint, now, utc, settings);
        if !self.worker.busy()
            && let Some(index) = self.endpoint.next(now)
        {
            self.index = index;
            self.worker
                .launch(self.endpoint.sources[index].entity.id.clone(), now);
        }
        frame
    }
}
