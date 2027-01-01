//! Enrollment and discovery run on the same worker as switch observations.
//! Applying a proposal still requires the original owner and approval.
use super::*;
use Endpoint::Assistant;
use equipment::{
    Subscription,
    enrollment::{self, Review, Selection, Session},
};
use puck_profiles::{
    Secret,
    account::{self, Account, Enrollment, Proposal},
    take_field,
};
use puck_webmin::Account as AccountEdit;

pub(super) struct Setup {
    session: Session,
    owner: BrowserId,
    attempt: String,
    generation: u64,
}

impl Setup {
    pub(super) fn matches(&self, owner: BrowserId, attempt: &str) -> bool {
        self.owner == owner && self.attempt == attempt
    }
}

fn selection(form: &mut Json) -> Result<Selection> {
    fn group(links: Json) -> Result<BTreeMap<String, String>> {
        let Json::Object(links) = links else {
            return Err("Choose Home Assistant links.".into());
        };
        let mut result = BTreeMap::new();
        for (role, value) in links {
            let Json::String(entity) = value else {
                return Err("Choose Home Assistant links.".into());
            };
            result.insert(role, entity);
        }
        Ok(result)
    }
    let switches = form
        .get_mut("switches")
        .map(|v| group(v.take()))
        .transpose()?
        .unwrap_or_default();
    let lighting = form
        .get_mut("lighting_scenes")
        .map(|v| group(v.take()))
        .transpose()?;
    Ok(Selection { switches, lighting })
}

impl Room {
    pub(super) fn assistant_config(&mut self) -> Subscription {
        self.blocked_http = false;
        let roles = &self.settings.installed.model.plan.roles;
        let Ok(Some(account)) = Account::load(&Nvs, roles) else {
            return Subscription::Offline;
        };
        let Some(server) = assistant_client::server(&account.origin, true) else {
            return Subscription::Offline;
        };
        if !server.tls && account.unlock(&Nvs).is_err() {
            self.blocked_http = true;
            return Subscription::Offline;
        }
        Subscription::Assistant(Arc::new(account))
    }
    pub(super) fn save_assistant(&mut self) -> Result<()> {
        self.pairings.enrollment = None;
        Media::sync();
        self.settings.changed();
        self.bind(Assistant);
        self.observe(now());
        self.pending.refresh = true;
        self.settings.assistant_files(true)
    }
    pub(super) fn start_assistant(&mut self) -> Answer<()> {
        self.devices.start(Assistant)?;
        self.bind(Assistant);
        self.settings.assistant_files(false)?;
        let roles = &self.settings.installed.model.plan.roles;
        let media = &mut self.settings.media;
        let file = media
            .files
            .get(account::LIVE)
            .ok_or("Missing HA settings.")?;
        let template = account::TOKEN_TEMPLATE.as_bytes();
        let submitted = media
            .files
            .get(account::TOKEN_FILE)
            .ok_or("Missing HA token file.")?
            .as_slice()
            != template;
        if !submitted && file == account::render(&Nvs, roles, false)?.as_bytes() {
            return Ok(());
        }
        // The worker owns its settings copy. Clear a submitted token on the
        // drive before it can reject the file or fail to start enrollment.
        let file = file.clone();
        let token = if submitted {
            let bytes = media
                .files
                .remove(account::TOKEN_FILE)
                .ok_or("Missing HA token file.")?;
            let token = Secret::new(bytes);
            media.publish(BTreeMap::from([(
                account::TOKEN_FILE.into(),
                template.to_vec(),
            )]))?;
            token
        } else {
            Secret::default()
        };
        let job = enrollment::import(roles, file, token);
        self.begin(Requester::Usb, Assistant, job)?;
        Ok(())
    }
    pub(super) fn assistant_setup(
        &mut self,
        browser: &Browser,
        action: AccountEdit,
        mut form: Json,
    ) -> Answer {
        let review = match action {
            AccountEdit::Forget => {
                Enrollment::default()
                    .apply(&Nvs, Proposal::Forget)
                    .map_err(|_| "Cannot remove this account.")?;
                self.save_assistant()?;
                return Ok(self.dashboard(browser));
            }
            AccountEdit::Switches => None,
            AccountEdit::CheckLinks => Some(Review::Preview),
            AccountEdit::Assign => Some(Review::Assign),
        };
        let token = take_field(&mut form, "token").unwrap_or_default();
        let address = form["origin"].text();
        let origin = address.strip_suffix('/').unwrap_or(address).to_owned();
        let link = self
            .devices
            .get(Assistant)
            .ok_or_else(|| Problem::conflict("Device unavailable."))?;
        let saved = link.subscription.address();
        if !saved.is_empty() && saved != origin && form["replace"] != saved {
            return Err(Problem::conflict(
                "Review the saved server before replacing it.",
            ));
        }
        let id = form["attempt"].text();
        if !(1..=64).contains(&id.len()) {
            return Err("Start pairing again.".into());
        }
        let roles = &self.settings.installed.model.plan.roles;
        let source = Requester::Web(browser.id);
        let Some(review) = review else {
            let (session, job) = Session::start(roles, origin, token, form["allow_http"].enabled());
            let response = self.begin_form(source, Assistant, job, id)?;
            self.pairings.enrollment = Some(Setup {
                session,
                owner: browser.id,
                attempt: id.into(),
                generation: self.settings.generation,
            });
            return Ok(response);
        };
        let setup = self
            .pairings
            .enrollment
            .as_ref()
            .filter(|s| s.matches(browser.id, id) && s.generation == self.settings.generation)
            .ok_or_else(|| Problem::conflict("Start pairing again."))?;
        let id = id.to_owned();
        let job = setup
            .session
            .select(roles, origin, selection(&mut form)?, review);
        self.begin_form(source, Assistant, job, &id)
    }
}
