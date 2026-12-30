//! The on-flash RMT2 bank starts with its size, a magic word and a length
//! per role. Check the entire table before exposing even the first record.
//! The product inflates one borrowed slot at a time.

pub use puck_dial::model::HANDSET_ROLES as ROLES;
pub const HEADER: usize = 8 + 4 * ROLES.len();
pub const BANK: usize = 128 * 1024;
pub const MAP: usize = super::profile::packed::MAX_BYTES;
pub const DRAWING: usize = 128 * 1024;

pub fn slots(bytes: &[u8]) -> Result<[&[u8]; ROLES.len()], String> {
    let Some((header, mut payload)) = bytes.split_first_chunk::<HEADER>() else {
        return Err("Truncated remote bank".into());
    };
    let (size, descriptor) = header.split_first_chunk::<4>().unwrap();
    if &descriptor[..4] != b"RMT2"
        || bytes.len() > BANK
        || u32::from_le_bytes(*size) as usize != bytes.len() - 4
    {
        return Err("Invalid remote bank size or header".into());
    }
    let (lengths, _) = descriptor[4..].as_chunks::<4>();
    let mut slots = [&[][..]; ROLES.len()];
    for (index, &word) in lengths.iter().enumerate() {
        let length = u32::from_le_bytes(word) as usize;
        if length == 0 {
            continue;
        }
        // The compressed record itself has a four-byte size prefix.
        if length <= 4 || length > payload.len() {
            return Err(format!("Incomplete handset: {}", ROLES[index]));
        }
        (slots[index], payload) = payload.split_at(length);
    }
    if !payload.is_empty() {
        return Err("Trailing handset data".into());
    }
    Ok(slots)
}
