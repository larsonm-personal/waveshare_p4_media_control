use super::{abi::*, transfer::Transfer};
use core::{
    mem::{align_of, size_of},
    slice,
};
use puck_policy::documents::{self as doc, Kind, Numeric, Problem, Slot};

const _: () = {
    assert!(size_of::<PkJob>() == doc::preview::JOB_BYTES);
    assert!(size_of::<PkBinding>() == 8);
    assert!(size_of::<PkSceneGoal>() == 20);
    assert!(size_of::<PkAssetSpan>() == 8);
    assert!(size_of::<PkAssetPlan>() == 16);
    assert!(doc::profile::HIDDEN as u32 == PK_KEY_CHANGE_HIDDEN);
    assert!(doc::profile::OVERRIDDEN as u32 == PK_KEY_CHANGE_OVERRIDDEN);
    assert!(size_of::<Slot>() == size_of::<PkField>());
    assert!(size_of::<PkTrigger>() == size_of::<[u32; 3]>());
    assert!(size_of::<PkPlanStep>() == size_of::<[u32; 5]>());
    assert!(align_of::<Slot>() == align_of::<PkField>());
    assert!(doc::MAX_FILE == PK_LIMIT_DOCUMENT_FILE as usize);
    assert!(doc::MAX_RECORD == PK_LIMIT_DOCUMENT_RECORD as usize);
    assert!(doc::MAX_FIELDS == PK_LIMIT_DOCUMENT_FIELDS as usize);
};

// Reuse the parse index. A second full tree would double the worst-case
// heap cost on the puck. No borrowed Value survives the conversion.
fn translate(index: &mut [Slot], decoded: &[u8]) -> Result<(), u32> {
    for item in index {
        let (kind, mut first, mut second, after) = doc::record(*item).ok_or(PK_STATUS_INVALID)?;
        let tag = match kind {
            Kind::Null => PK_FIELD_NULL,
            Kind::False => PK_FIELD_FALSE,
            Kind::True => PK_FIELD_TRUE,
            Kind::String => PK_FIELD_STRING,
            Kind::Array => PK_FIELD_ARRAY,
            Kind::Object => PK_FIELD_OBJECT,
            Kind::Number => {
                let raw = &decoded[first as usize..first as usize + second as usize];
                let (kind, bits) = match core::str::from_utf8(raw).ok().and_then(doc::numeric) {
                    Some(Numeric::Integer(n)) => (PK_FIELD_INTEGER, n as u64),
                    Some(Numeric::Unsigned(n)) => (PK_FIELD_UNSIGNED, n),
                    Some(Numeric::Real(n)) => (PK_FIELD_REAL, n.to_bits()),
                    None => return Err(PK_STATUS_INVALID),
                };
                first = bits as u32;
                second = (bits >> 32) as u32;
                kind
            }
        };
        *item = [tag, first, second, after];
    }
    Ok(())
}

struct Catalog<'a, 'b> {
    channel: &'b Transfer<'a>,
    role: &'a str,
    family: &'a str,
    id: &'a str,
    revision: u32,
    rows: &'a [PkTagged],
}

impl doc::profile::Catalog for Catalog<'_, '_> {
    fn role(&self) -> &str {
        self.role
    }
    fn family(&self) -> &str {
        self.family
    }
    fn id(&self) -> &str {
        self.id
    }
    fn revision(&self) -> u32 {
        self.revision
    }
    fn count(&self) -> usize {
        self.rows.len()
    }
    fn button(&self, slot: usize) -> Option<(&str, u32)> {
        let row = self.rows.get(slot)?;
        if row.slot as usize != slot + 1 {
            return None;
        }
        Some((self.channel.text(row.id, 64).ok()?, row.tags))
    }
}

fn source<'a, 'b>(t: &'b Transfer<'a>, facts: PkBytes) -> Result<Option<Catalog<'a, 'b>>, u32> {
    if facts == PkBytes::default() {
        return Ok(None);
    }
    // SAFETY: the native side keeps the catalog and its nested key records alive
    // until return. Transfer checks full extents against all output spans.
    let [item] = unsafe { t.slice::<PkCatalog>(facts, 1) }? else {
        return Err(PK_STATUS_INVALID);
    };
    let rows = unsafe { t.slice::<PkTagged>(item.keys, 128) }?;
    if rows.len() != item.count as usize || rows.is_empty() {
        return Err(PK_STATUS_INVALID);
    }
    Ok(Some(Catalog {
        channel: t,
        role: t.text(item.role, 8)?,
        family: t.text(item.family, 8)?,
        id: t.text(item.id, 64)?,
        revision: item.revision,
        rows,
    }))
}

fn diagnostic(problem: Problem) -> Result<u32, u32> {
    Ok(match problem {
        Problem::NeedSlots | Problem::NeedBytes => return Err(PK_STATUS_CAPACITY),
        Problem::Syntax => PK_DIAGNOSTIC_SYNTAX,
        Problem::Encoding => PK_DIAGNOSTIC_ENCODING,
        Problem::Duplicate => PK_DIAGNOSTIC_DUPLICATE,
        Problem::Depth => PK_DIAGNOSTIC_DEPTH,
        Problem::Number => PK_DIAGNOSTIC_NUMBER,
        Problem::TooLong => PK_DIAGNOSTIC_LENGTH,
    })
}

pub(super) fn step(state: &mut super::State, mut t: Transfer<'_>) -> Result<PkReply, u32> {
    t.bare()?;
    // SAFETY: generated header, full extent, alignment and output checked.
    let q = unsafe { t.input::<PkDocument>() }?;
    let out = t.output::<PkDocumentReport>(size_of::<PkDocumentReport>())?;
    if matches!(q.operation, PK_DOCUMENT_PLAN | PK_DOCUMENT_COMPARE) {
        let report = super::scene::dry(state, &mut t, q)?;
        // SAFETY: the decision and the report occupy disjoint checked spans.
        unsafe { out.write(report) };
        return Ok(PkReply::default());
    }
    if q.operation == PK_DOCUMENT_SETUP {
        let report = super::setup::execute(&mut t, q)?;
        // SAFETY: setup borrows only disjoint buffers for this call.
        unsafe { out.write(report) };
        return Ok(PkReply::default());
    }
    let replace = q.operation == PK_DOCUMENT_REPLACE;
    let publication =
        replace && q.section == PK_SECTION_WHEEL && q.flags == PK_DOCUMENT_FLAG_PUBLICATION;
    let assets = q.operation == PK_DOCUMENT_ASSETS;
    let preview = q.operation == PK_DOCUMENT_PREVIEW;
    let profile = q.operation == PK_DOCUMENT_PROFILE;
    let geometry = q.operation == PK_DOCUMENT_LOAD && q.section == PK_SECTION_GEOMETRY;
    if q.version != PK_FORMAT_DOCUMENTS
        || !matches!(
            q.operation,
            PK_DOCUMENT_LOAD
                | PK_DOCUMENT_RENDER
                | PK_DOCUMENT_REPLACE
                | PK_DOCUMENT_EDITOR
                | PK_DOCUMENT_PROFILE
                | PK_DOCUMENT_ASSETS
                | PK_DOCUMENT_PREVIEW
        )
        || (q.operation == PK_DOCUMENT_EDITOR
            && (!matches!(q.section, PK_SECTION_PROPERTIES | PK_SECTION_PAGES) || q.flags != 0))
        || (q.operation == PK_DOCUMENT_LOAD && q.flags & !PK_DOCUMENT_FLAG_COMMENTS != 0)
        || (q.operation == PK_DOCUMENT_RENDER
            && (q.flags & !PK_DOCUMENT_FLAG_TEMPLATES != 0
                || q.section as usize >= doc::FILE_COUNT))
        || ((profile || preview) && (q.flags != 0 || q.section != PK_SECTION_VALUE))
        || (assets && (q.flags != 0 || !matches!(q.section, PK_SECTION_VALUE | PK_SECTION_LAYOUT)))
        || (replace
            && (!matches!(
                q.section,
                PK_SECTION_WHEEL
                    | PK_SECTION_DISPLAY
                    | PK_SECTION_PAGES
                    | PK_SECTION_SCENES
                    | PK_SECTION_ROOM
            ) || (!publication && q.flags & !PK_DOCUMENT_FLAG_COMMENTS != 0)
                || q.facts.bytes == 0))
        || (!geometry && !profile && !assets && !replace && q.facts != PkBytes::default())
    {
        return Err(PK_STATUS_INVALID);
    }
    use doc::Section;
    let render = q.operation == PK_DOCUMENT_RENDER;
    let part = match q.section {
        _ if render || geometry || assets => Section::Value,
        PK_SECTION_VALUE => Section::Value,
        PK_SECTION_WHEEL => Section::Wheel,
        PK_SECTION_DISPLAY => Section::Display,
        PK_SECTION_OPTIONS => Section::Options,
        PK_SECTION_THEME => Section::Theme,
        PK_SECTION_ROOM => Section::Room,
        PK_SECTION_PAGES if q.operation == PK_DOCUMENT_EDITOR => Section::PageEditor,
        PK_SECTION_PAGES => Section::Pages,
        PK_SECTION_CONTENT => Section::Content,
        PK_SECTION_ACTIONS => Section::Actions,
        PK_SECTION_SCENES => Section::Scenes,
        PK_SECTION_SHORTCUTS => Section::Shortcuts,
        PK_SECTION_SWITCHES => Section::Switches,
        PK_SECTION_LIMITS => Section::Limits,
        PK_SECTION_TIMERS => Section::Timers,
        PK_SECTION_PROPERTIES if q.operation == PK_DOCUMENT_EDITOR => Section::Fields,
        PK_SECTION_PROPERTIES => Section::Properties,
        _ => return Err(PK_STATUS_INVALID),
    };
    let documents = if replace { 2 } else { 1 };
    let count = t.reserve::<Slot>(0, q.index, doc::MAX_FIELDS * documents)?;
    let size = t.reserve::<u8>(1, q.decoded, doc::MAX_RECORD * documents)?;
    let projected = !replace
        && matches!(
            part,
            Section::Switches
                | Section::Properties
                | Section::Fields
                | Section::Shortcuts
                | Section::Pages
                | Section::Scenes
                | Section::Actions
                | Section::Content
                | Section::PageEditor
        );
    let max_output = if projected {
        PK_LIMIT_DOCUMENT_PLAN as usize
    } else {
        doc::MAX_RECORD
    };
    let space = t.reserve::<u8>(2, q.output, max_output)?;
    // SAFETY: all writable spans are now reserved. The input may be
    // malformed UTF-8, so the syntax reader must receive the original bytes.
    let input = unsafe { t.slice::<u8>(q.text, doc::MAX_RECORD) }?;
    // SAFETY: like text, these immutable facts cannot alias the registered output spans.
    let shapes = if geometry {
        let words = unsafe { t.slice::<i32>(q.facts, doc::GEOMETRY_WORDS) }?;
        Some(<&[i32; doc::GEOMETRY_WORDS]>::try_from(words).map_err(|_| PK_STATUS_INVALID)?)
    } else {
        None
    };
    let header = if assets {
        // SAFETY: disjoint borrowed bytes. Drawings and compressed records stay native.
        let h = unsafe { t.slice::<u8>(q.facts, doc::assets::HEADER) }?;
        Some(<&[u8; doc::assets::HEADER]>::try_from(h).map_err(|_| PK_STATUS_INVALID)?)
    } else {
        None
    };
    let catalog = if profile { source(&t, q.facts)? } else { None };
    // SAFETY: original public bytes have the same alias checks as the edit.
    let previous = if replace {
        unsafe { t.slice::<u8>(q.facts, doc::MAX_RECORD) }?
    } else {
        &[]
    };
    let limit = if replace && part == Section::Scenes {
        doc::MAX_FILE
    } else {
        part.limit()
    };
    if count == 0 || size == 0 {
        return Err(PK_STATUS_CAPACITY);
    }
    // SAFETY: non-empty, disjoint initialized buffers registered above.
    // A Slot is four plain u32 words, including on the RV32 target.
    let index = unsafe { slice::from_raw_parts_mut(q.index.data.cast::<Slot>(), count) };
    let decoded = unsafe { slice::from_raw_parts_mut(q.decoded.data, size) };
    let buffer = if space == 0 {
        &mut [][..]
    } else {
        // SAFETY: disjoint reserved storage as above.
        unsafe { slice::from_raw_parts_mut(q.output.data, space) }
    };
    let mut writer = doc::Writer::new(buffer);
    let mut report = PkDocumentReport {
        base: q.base,
        ..Default::default()
    };
    if q.base != q.expected {
        report.diagnostic = PK_DIAGNOSTIC_STALE;
    } else if input.len() > limit {
        report.diagnostic = PK_DIAGNOSTIC_LENGTH;
        report.offset = limit as u32;
    } else {
        let fields = if replace { previous.len() / 2 + 1 } else { 0 };
        if previous.len() >= size || fields >= count {
            return Err(PK_STATUS_CAPACITY);
        }
        let (old_bytes, new_bytes) = decoded.split_at_mut(previous.len());
        let (old_slots, new_slots) = index.split_at_mut(fields);
        let parsed = doc::read(
            input,
            q.flags & PK_DOCUMENT_FLAG_COMMENTS != 0,
            new_bytes,
            new_slots,
        )
        .and_then(|value| {
            if replace {
                doc::read(previous, false, old_bytes, old_slots).map(|base| (value, Some(base)))
            } else {
                Ok((value, None))
            }
        });
        match parsed {
            Ok((value, base)) => {
                let result = if let Some(base) = base {
                    if publication {
                        writer.publication(base, value)
                    } else {
                        writer.replace(part, base, value)
                    }
                    .map(|mask| report.changes = mask)
                } else if preview {
                    writer.preview(value)
                } else if let Some(h) = header {
                    writer.assets(value, h, q.section == PK_SECTION_LAYOUT, q.base)
                } else if profile {
                    writer.profile(
                        value,
                        catalog.as_ref().map(|v| v as &dyn doc::profile::Catalog),
                    )
                } else if let Some(words) = shapes {
                    writer.geometry(value, words)
                } else if render {
                    writer.render(
                        q.section as usize,
                        value,
                        q.flags & PK_DOCUMENT_FLAG_TEMPLATES != 0,
                    )
                } else {
                    writer.check(part, value)
                };
                match result {
                    Ok(()) if preview => {
                        report.jobs = (writer.written().len() / doc::preview::JOB_BYTES) as u32
                    }
                    Ok(()) if render || geometry || profile || assets || projected || replace => {}
                    Ok(()) => {
                        let n = value.records();
                        report.records = n as u32;
                        translate(&mut index[..n], decoded)?;
                    }
                    Err(issue) => {
                        report.diagnostic = match issue {
                            doc::Failure::Length => PK_DIAGNOSTIC_LENGTH,
                            doc::Failure::Unknown => PK_DIAGNOSTIC_UNKNOWN,
                            doc::Failure::Version => PK_DIAGNOSTIC_VERSION,
                            doc::Failure::Shape => PK_DIAGNOSTIC_SHAPE,
                            doc::Failure::Capacity => return Err(PK_STATUS_CAPACITY),
                        };
                    }
                }
                if replace && part != Section::Wheel && report.diagnostic == 0 {
                    // Reuse both scratch spans for the merged typed tree.
                    // This also enforces depth in the containing document.
                    let merged = doc::read(writer.written(), false, decoded, index);
                    match merged {
                        Ok(doc) => {
                            let n = doc.records();
                            report.records = n as u32;
                            translate(&mut index[..n], decoded)?;
                        }
                        Err(error) => {
                            report.changes = 0;
                            report.offset = error.at as u32;
                            report.diagnostic = diagnostic(error.problem)?;
                        }
                    }
                } else {
                    report.bytes = writer.written().len() as u32;
                }
            }
            Err(error) => {
                report.offset = error.at as u32;
                report.diagnostic = diagnostic(error.problem)?;
            }
        }
    }
    // SAFETY: exact result size and disjointness checked before decoding.
    unsafe { out.write(report) };
    Ok(PkReply::default())
}
