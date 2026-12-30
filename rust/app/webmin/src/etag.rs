//! One opaque prefix per Webmin login. Only an exact tag from this
//! session can suppress the body of a conditional dial request.
pub(super) struct DialTags {
    prefix: String,
}

impl DialTags {
    pub fn new(first: u32, second: u32) -> Self {
        Self {
            prefix: format!("\"{first}-{second}-"),
        }
    }

    pub fn encode(&self, serial: u64) -> String {
        format!("{}{serial}\"", self.prefix)
    }

    pub fn decode(&self, tag: &str) -> Option<u64> {
        let digits = tag.strip_prefix(&self.prefix)?.strip_suffix('"')?;
        if (digits.len() > 1 && digits.starts_with('0'))
            || !digits.bytes().all(|b| b.is_ascii_digit())
        {
            return None;
        }
        digits.parse().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conditional_reads_require_the_exact_published_tag() {
        let session = DialTags::new(27, 81);
        assert_eq!(session.encode(5), r#""27-81-5""#);
        for serial in [0, 1, u64::MAX] {
            let tag = session.encode(serial);
            assert_eq!(session.decode(&tag), Some(serial));
            assert_eq!(DialTags::new(27, 8).decode(&tag), None);
            assert_eq!(
                session.decode(&session.encode(serial.wrapping_add(1))),
                Some(serial.wrapping_add(1))
            );
            for invalid in [
                String::new(),
                format!(r#""27-81-0{serial}""#),
                format!(r#""27-81-+{serial}""#),
                format!(r#""27-81-{serial} ""#),
                format!("W/{tag}"),
                format!("{tag}, {tag}"),
                format!("27-81-{serial}"),
            ] {
                assert_eq!(session.decode(&invalid), None, "{invalid}");
            }
        }
        assert_eq!(session.decode(r#""27-81-18446744073709551616""#), None);
        assert_eq!(session.decode(r#""27-81-""#), None);
    }
}
