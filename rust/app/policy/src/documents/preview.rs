//! A preview borrows checked scene IDs. No frame, generation or mutable
//! device handle can cross into the live rendering session.
use super::switches::id;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Job<'a> {
    Home(&'a str),
    Favorites,
    Scenes,
    Keypad,
    Settings(usize),
    Network,
    Handsets,
    Viewer,
}
impl Job<'_> {
    pub fn title(self) -> String {
        match self {
            Self::Home("") => "Home",
            Self::Home(id) => return format!("Home / {id}"),
            Self::Favorites => "Favorites",
            Self::Scenes => "Scenes",
            Self::Keypad => "Keypad",
            Self::Settings(_) => "Settings",
            Self::Network => "Network",
            Self::Handsets => "Handsets",
            Self::Viewer => "Viewer",
        }
        .into()
    }
}

pub const MAX_JOBS: usize = 21;
pub fn schedule<'a>(
    homes: impl Iterator<Item = &'a str>,
    rows: usize,
    handsets: bool,
) -> Option<Vec<Job<'a>>> {
    if rows > 13 {
        return None;
    }
    let mut jobs = Vec::with_capacity(MAX_JOBS);
    jobs.push(Job::Home(""));
    for name in homes {
        let job = Job::Home(name);
        if jobs.len() > 4 || name == "off" || !id(name) || jobs.contains(&job) {
            return None;
        }
        jobs.push(job);
    }
    jobs.extend([Job::Favorites, Job::Scenes, Job::Keypad]);
    jobs.extend(
        (0..=rows.saturating_sub(puck_dial::model::ListWindow::VISIBLE)).map(Job::Settings),
    );
    jobs.push(Job::Network);
    if handsets {
        jobs.extend([Job::Handsets, Job::Viewer]);
    }
    Some(jobs)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn last_window_and_bounded_schedule() {
        let all = schedule(["cd", "tv", "phone", "disc"].into_iter(), 13, true).unwrap();
        assert_eq!(all.len(), MAX_JOBS);
        assert_eq!(all[4], Job::Home("disc"));
        assert_eq!(all[17], Job::Settings(9));
        assert_eq!(all[20], Job::Viewer);
        assert_eq!(schedule([].into_iter(), 0, false).unwrap().len(), 6);
        for bad in [
            vec!["a", "a"],
            vec!["off"],
            vec![""],
            vec!["a", "b", "c", "d", "e"],
        ] {
            assert!(schedule(bad.into_iter(), 3, true).is_none());
        }
        assert!(schedule([].into_iter(), 14, true).is_none());
    }
}
