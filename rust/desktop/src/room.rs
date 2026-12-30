//! The default simulator may save explicit local edits. A preview,
//! guided picker or HDMI rehearsal never acquires those writers.
use super::*;
use launch::Source;
use puck_product::{
    config::{Config, wheel::SwitchLink},
    desktop::settings,
    sim::{
        self, Dial,
        switches::{Catalog, Saved},
    },
};
use std::{path::Path, sync::Arc};

fn local_options(cfg: &mut Config, doc: &Json, path: &Path) -> sim::Options {
    let mut options = sim::Options::default();
    let local = path.to_owned();
    options.display = Some(Box::new(move |s| settings::save_display(&local, s).is_ok()));
    let local = path.to_owned();
    options.restore = Some(Box::new(move || {
        let doc = settings::restore(&local).ok()?;
        let mut cfg = settings::parse(&doc).ok()?;
        let outlets = catalog(&mut cfg, &doc, &local);
        Some(sim::Restored {
            config: Arc::new(cfg),
            outlets,
        })
    }));
    let folder = path.parent().unwrap_or_else(|| Path::new("")).to_owned();
    options.save_draft = Some(Box::new(move |scene| {
        if settings::save_draft(&folder, scene).is_ok() {
            Saved::Saved
        } else {
            Saved::Failed
        }
    }));
    options.catalog = catalog(cfg, doc, path);
    options
}
fn catalog(cfg: &mut Config, doc: &Json, path: &Path) -> Catalog {
    if doc["home_assistant"].contains("switch_options") {
        match settings::OutletCatalog::read(doc, cfg, path) {
            Ok(mut list) => {
                let labels = list.labels.clone();
                let assigned = list.assigned.clone();
                let save = Box::new(
                    move |slot: usize, prior: Option<usize>, next: Option<usize>| {
                        list.assigned.get(slot) == Some(&prior) && list.save(slot, next).is_ok()
                    },
                );
                return Catalog {
                    labels,
                    assigned,
                    save: Some(save),
                };
            }
            Err(_) => cfg.switch_links = vec![SwitchLink::Invalid; cfg.switches().len()],
        }
    }
    Catalog::default()
}
pub fn dial(launch: &Launch, doc: &Json, path: &Path, now: u64) -> Result<Dial> {
    let local = matches!(launch.mode, Mode::Room(_)) && launch.source == Source::Wheel;
    let mut cfg = settings::parse(doc)?;
    let mut options = if local {
        local_options(&mut cfg, doc, path)
    } else {
        sim::Options::default()
    };
    if let Mode::Room(link) = launch.mode {
        options.link = link;
    }
    let mut dial = Dial::create(Arc::new(cfg), now, options, None);
    match &launch.mode {
        Mode::Catalog(catalog) => {
            let mut menu = infrared::Catalog::load(catalog)?;
            menu.save_to(&dial.cfg.pages, path.into());
            dial.browse(Box::new(menu));
        }
        #[cfg(feature = "beamhound")]
        Mode::Picker { database, library } => {
            let menu = infrared::Guided::load(database.as_deref(), library.clone())?;
            dial.browse(Box::new(menu));
        }
        #[cfg(not(feature = "beamhound"))]
        Mode::Picker { .. } => return Err("Enable Beamhound to identify IR signals.".into()),
        _ => (),
    }
    Ok(dial)
}
