//! The index owns profile names and matching labels. Only numbered
//! choices carry actions. Catalog text cannot supply a command or a save name.
use super::*;

const PER_PAGE: usize = 3;
const LINE: usize = 14;

fn label(index: usize, profile: &str) -> String {
    let mut path = profile.rsplit('/').map(str::trim).filter(|s| !s.is_empty());
    let leaf = path.next().unwrap_or("Profile");
    // Allow room for the rank and the wider capitals on a half-width key.
    let fits = |s: &str| s.len() + s.matches(['M', 'W']).count() <= 9;
    let rank = index + 1;
    if let Some(brand) = path.next() {
        let name = format!("{brand} {leaf}");
        if fits(&name) {
            return format!("{rank}. {name}");
        }
    }
    if fits(leaf) {
        return format!("{rank}. {leaf}");
    }
    let prefix: String = leaf.chars().take(5).collect();
    format!("{rank}. {prefix}...")
}

struct Field<'a> {
    text: &'a str,
    key: Option<(usize, usize, usize)>,
}

impl Field<'_> {
    fn pages(&self) -> usize {
        self.text.chars().count().div_ceil(LINE).max(1)
    }
}

fn fields(candidate: &ir_match::Candidate) -> Vec<Field<'_>> {
    // One path and at most 16 labels per key. Borrow the original
    // strings, including aliases of equally close frames.
    let mut fields = vec![Field {
        text: &candidate.profile,
        key: None,
    }];
    for (key, hit) in candidate.buttons.iter().enumerate() {
        for (frame, aliases) in hit.groups.iter().enumerate() {
            for (alias, name) in aliases.iter().enumerate() {
                fields.push(Field {
                    text: name,
                    key: Some((key, frame, alias)),
                });
            }
        }
    }
    fields
}

impl Guide {
    /// Only read-only pages accept turns. Consume a turn at a limit too,
    /// so the display owner can cancel a held touch on the old layout.
    pub fn turn(&mut self, steps: i32) -> bool {
        if steps == 0 {
            return false;
        }
        let Some(session) = self.session.as_mut() else {
            return false;
        };
        let Some(page) = session.turned(steps) else {
            return false;
        };
        if session.page != page {
            session.page = page;
            self.generation.fetch_add(1, Ordering::AcqRel);
        }
        true
    }
}

impl Session {
    fn turned(&self, steps: i32) -> Option<Page> {
        // Same direction as Settings. Apply a burst in one redraw and
        // keep the Back stack anchored to the page we entered from.
        let advance = |at: usize, len: usize| {
            at.saturating_add_signed(steps.saturating_neg() as isize)
                .min(len.saturating_sub(1))
        };
        Some(match self.page {
            Page::Results(first) => {
                let pages = self.candidates().len().div_ceil(PER_PAGE);
                Page::Results(advance(first / PER_PAGE, pages) * PER_PAGE)
            }
            Page::Matched(index, page) => {
                let pages = fields(&self.report.matches[index])
                    .iter()
                    .map(Field::pages)
                    .sum();
                Page::Matched(index, advance(page, pages))
            }
            Page::Browse(brand) => Page::Browse(advance(brand, BRANDS.len())),
            Page::Preview(index) => {
                let brand = PROFILES[index].brand;
                let mut same_brand = PROFILES
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| p.brand == brand);
                let pos = same_brand.clone().position(|(i, _)| i == index)?;
                let next = advance(pos, same_brand.clone().count());
                Page::Preview(same_brand.nth(next)?.0)
            }
            _ => return None,
        })
    }

    pub(super) fn results(&self, first: usize) -> View {
        let candidates = self.candidates();
        let count = candidates.len();
        let title = if count == 1 {
            "Possible profile".to_owned()
        } else {
            format!("{count} profiles")
        };
        let hint = if count > PER_PAGE {
            "Turn for pages. Tap a profile."
        } else {
            "Choose to see the full path"
        };
        let mut view = View::new(title, self.clue(), hint);
        let end = (first + PER_PAGE).min(count);
        for &index in &candidates[first..end] {
            let hit = &self.report.matches[index];
            view.add(
                label(index, &hit.profile),
                Action::Go(Page::Matched(index, 0)),
            );
        }
        if count > PER_PAGE {
            let next = if end == count { 0 } else { end };
            view.add(
                if next == 0 { "First" } else { "More" },
                Action::Show(Page::Results(next)),
            );
        }
        view
    }

    pub(super) fn matched(&self, index: usize, page: usize) -> View {
        let candidate = &self.report.matches[index];
        let fields = fields(candidate);
        let mut part = page;
        for (i, field) in fields.iter().enumerate() {
            let Field { text, key } = *field;
            let pieces = field.pages();
            if part >= pieces {
                part -= pieces;
                continue;
            }
            let detail = if text.is_empty() {
                "Unnamed".to_owned()
            } else {
                text.chars().skip(part * LINE).take(LINE).collect()
            };
            let (mut title, hint) = match key {
                None => (
                    format!("Profile {}", index + 1),
                    format!("{} us, model unknown", candidate.worst_us()),
                ),
                Some((k, frame, alias)) => (
                    format!("{} match", KEYS[k]),
                    format!(
                        "Frame {} name {} / {} us",
                        frame + 1,
                        alias + 1,
                        candidate.buttons[k].error_us
                    ),
                ),
            };
            if pieces > 1 {
                title.push_str(&format!(" {}/{}", part + 1, pieces));
            }
            let mut view = View::new(title, detail, hint);
            if i + 1 < fields.len() || part + 1 < pieces {
                view.add("Next", Action::Show(Page::Matched(index, page + 1)));
            }
            if page > 0 {
                view.add("Previous", Action::Show(Page::Matched(index, page - 1)));
            }
            if self.library.is_ok() {
                view.add("Save Info", Action::Go(Page::Name(None)));
            }
            return view;
        }
        unreachable!("only pages offered for the current report can be selected")
    }
}
