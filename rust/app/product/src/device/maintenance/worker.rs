//! The transport owns its session through review. Blocking I/O,
//! verification and local writes run outside the display callback.
use super::*;
#[cfg(feature = "board")]
use crate::device::usb::link::{self, Link};
use crate::{
    device::{
        handsets::Fingerprints,
        update::{Esp, Writer},
        usb::Volume,
        wheel::Wheel,
    },
    platform::{store::Nvs, task},
    private::{account::Enrollment, wifi},
};

pub type Settings = Arc<Mutex<Wheel<Nvs>>>;
pub struct Work {
    pub storage: Settings,
    pub writer: Writer<Esp>,
    pub account: Enrollment,
    pub edit: Option<Change>,
    pub network: String,
    pub sources: Fingerprints,
    #[cfg(feature = "board")]
    link: Option<Link>,
    #[cfg(feature = "ota")]
    pub finish: Option<Box<dyn FnOnce(bool, usize) + Send>>,
}
impl Work {
    pub fn new(storage: Settings) -> Self {
        let saved = wifi::Settings::load(&Nvs);
        println!(
            "OTA WiFi {}",
            match &saved {
                Ok(Some(_)) => "restored",
                Ok(None) => "unconfigured",
                Err(_) => "invalid",
            }
        );
        let network = saved.ok().flatten().map(|s| s.network).unwrap_or_default();
        Self {
            storage,
            writer: Writer::new(Esp::default()),
            account: Enrollment::default(),
            edit: None,
            network,
            sources: Default::default(),
            #[cfg(feature = "board")]
            link: None,
            #[cfg(feature = "ota")]
            finish: None,
        }
    }
    fn close(&mut self) {
        #[cfg(feature = "board")]
        self.link.take();
        #[cfg(feature = "ota")]
        self.finish.take();
        self.writer.abort();
        self.account.discard();
        self.edit = None;
        self.sources = Default::default();
    }
    fn reply(&mut self, installed: bool) {
        let count = self.writer.received();
        #[cfg(feature = "board")]
        if let Some(link) = &self.link {
            link.reply(installed, count);
        }
        #[cfg(feature = "ota")]
        if let Some(finish) = self.finish.take() {
            finish(installed, count);
        }
    }
    pub fn prepare(&mut self) -> Result<()> {
        let volume = Volume::mount(true)?;
        self.sources = volume.prepare(&*self.storage.lock().unwrap())?;
        Ok(())
    }
    pub fn review(&mut self, session: &Session, change: Change) -> Result<Screen> {
        let Some(edit) = Changes::new(&change, &self.network) else {
            return Ok(Screen::Menu);
        };
        let screen = edit.screen();
        session.state().edits = Some(Arc::new(edit));
        self.edit = Some(change);
        Ok(screen)
    }
    pub fn eject(&mut self, session: &Session) -> Result<Screen> {
        let disk = Volume::mount(false).map_err(|_| "Drive not ready")?;
        let change = disk.review(
            &*self.storage.lock().unwrap(),
            &mut self.account,
            &self.sources,
        )?;
        if let Some(change) = change {
            return self.review(session, change);
        }
        let Some(review) = self
            .writer
            .from_drive(disk.root(), None, |n, total| session.progress(n, total))?
        else {
            return Ok(Screen::Menu);
        };
        session.state().review = Some(Arc::new(review));
        Ok(Screen::Review)
    }
    fn install(&mut self, session: &Session) -> Result<Screen> {
        let review = session.state().review.clone().ok_or("No file")?;
        if review.source == Source::Usb && !connected() {
            return Err("Disconnected".into());
        }
        if review.source == Source::Drive {
            let disk = Volume::mount(false).map_err(|_| "Drive not ready")?;
            self.writer
                .from_drive(disk.root(), Some(&review), |n, total| {
                    session.progress(n, total)
                })?;
        }
        let result = self.writer.install(&review);
        if review.source == Source::Usb {
            self.reply(result.is_ok());
        }
        result.map(|_| Screen::Reboot)
    }
    fn apply(&mut self) -> Result<Screen> {
        let edit = self.edit.take().ok_or("Nothing to save")?;
        let wifi = matches!(edit, Change::Wifi(_));
        edit.apply(&mut *self.storage.lock().unwrap(), &mut self.account)
            .map_err(|e| {
                if wifi {
                    e
                } else {
                    "Cannot save settings".into()
                }
            })?;
        self.account.discard();
        if wifi {
            self.network = wifi::Settings::load(&Nvs)?
                .ok_or("Cannot reload Wi-Fi")?
                .network;
            if cfg!(feature = "ota") {
                return Ok(Screen::Menu);
            }
        }
        Ok(Screen::Restarting)
    }
    #[cfg(feature = "board")]
    fn attach(&mut self, session: &Session, source: Source) -> Result<Screen> {
        if source == Source::Drive {
            self.prepare()?;
            let link = Link::attach(source)?;
            session.show(Screen::Armed);
            link.wait_for_eject(|| session.cancelled())?;
            session.show(Screen::Reading);
            self.eject(session)
        } else {
            let link = Link::attach(Source::Usb)?;
            let review = link.receive(
                &mut self.writer,
                || session.cancelled(),
                |n, total| {
                    if session.screen() != Screen::Receiving {
                        session.show(Screen::Receiving);
                    }
                    session.progress(n, total)
                },
            )?;
            self.link = Some(link);
            session.state().review = Some(Arc::new(review));
            Ok(Screen::Review)
        }
    }
}

#[derive(Clone)]
pub struct Controller {
    pub session: Arc<Session>,
    pub data: Arc<Mutex<Work>>,
}
impl Controller {
    pub fn new(storage: Settings) -> Self {
        Self {
            session: Arc::new(Session::default()),
            data: Arc::new(Mutex::new(Work::new(storage))),
        }
    }
    pub fn run(
        &self,
        screen: Screen,
        job: impl FnOnce(&mut Work, &Session) -> Result<Screen> + Send + 'static,
    ) {
        if self.session.start(screen).is_err() {
            return;
        }
        let this = self.clone();
        if let Err(e) = task::start("maintenance", 32768, 4, move || {
            let mut work = this.data.lock().unwrap();
            let result = job(&mut work, &this.session);
            this.session.finish(result, || work.close());
        }) {
            self.session
                .finish(Err(e), || self.data.lock().unwrap().close());
        }
    }
    pub fn command(&self, cmd: Command) {
        let session = &self.session;
        match cmd {
            Command::Install if session.screen() == Screen::Review => {
                self.run(Screen::Installing, |work, session| work.install(session))
            }
            Command::Apply
                if matches!(session.screen(), Screen::WifiReview | Screen::WheelReview) =>
            {
                let stage = if session.screen() == Screen::WifiReview {
                    Screen::Saving
                } else {
                    Screen::Applying
                };
                self.run(stage, |work, _| work.apply());
            }
            Command::Stop(reason) => {
                if session.state().busy {
                    session.cancel();
                    return;
                }
                self.run(Screen::Stopping, move |work, session| {
                    let usb = session
                        .state()
                        .review
                        .as_ref()
                        .is_some_and(|f| f.source == Source::Usb);
                    if usb {
                        work.reply(false);
                    }
                    if let Some(e) = reason {
                        return Err(e.into());
                    }
                    println!("OTA cancelled");
                    Ok(Screen::Menu)
                });
            }
            Command::Restart => {
                println!("OTA restart");
                task::restart();
            }
            #[cfg(feature = "board")]
            Command::Start(source) if link::enabled(source) && session.enter(source).is_ok() => {
                self.run(
                    if source == Source::Drive {
                        Screen::Mounting
                    } else {
                        Screen::Armed
                    },
                    move |work, s| work.attach(s, source),
                );
            }
            _ => {}
        }
    }
}
#[cfg(feature = "board")]
pub fn connected() -> bool {
    link::connected()
}
#[cfg(not(feature = "board"))]
pub fn connected() -> bool {
    true
}
