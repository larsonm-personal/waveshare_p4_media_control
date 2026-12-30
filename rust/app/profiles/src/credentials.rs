use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

/// High-entropy device tokens only. Human-chosen passwords must not use
/// this verifier. The clear token belongs exclusively on the local panel.
const ALPHABET: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
pub struct Credentials {
    pub ssid: String,
    digest: Zeroizing<[u8; 32]>,
}
impl Credentials {
    pub fn generate(random: &[u8; 20]) -> Zeroizing<String> {
        let mut text = Zeroizing::new(String::with_capacity(23));
        for (i, &b) in random.iter().enumerate() {
            if i > 0 && i % 5 == 0 {
                text.push('-');
            }
            text.push(ALPHABET[(b & 31) as usize] as char);
        }
        text
    }
    fn digest(value: &str) -> Option<Zeroizing<[u8; 32]>> {
        if value.len() > 48 {
            return None;
        }
        let mut buf = Zeroizing::new([0; 20]);
        let mut used = 0;
        for b in value.bytes().filter(|b| !matches!(b, b'-' | b' ')) {
            let b = b.to_ascii_uppercase();
            if !ALPHABET.contains(&b) {
                return None;
            }
            *buf.get_mut(used)? = b;
            used += 1;
        }
        if used != buf.len() {
            return None;
        }
        #[cfg(target_os = "espidf")]
        let data = media_transport::hash(&buf[..])?;
        #[cfg(not(target_os = "espidf"))]
        let data = {
            use sha2::{Digest, Sha256};
            Sha256::digest(&buf[..]).into()
        };
        Some(Zeroizing::new(data))
    }
    pub fn new(ssid: &str, text: &str) -> Option<Self> {
        if !(1..=32).contains(&ssid.len()) {
            return None;
        }
        Some(Self {
            ssid: ssid.into(),
            digest: Self::digest(text)?,
        })
    }
    pub fn verify(&self, text: &str) -> bool {
        Self::digest(text).is_some_and(|d| bool::from(d[..].ct_eq(&self.digest[..])))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn typed_tokens() {
        let code = Credentials::generate(&[1; 20]);
        let auth = Credentials::new("Room", &code).unwrap();
        assert_eq!(*code, "BBBBB-BBBBB-BBBBB-BBBBB");
        assert!(auth.verify(&code.to_lowercase().replace('-', " ")));
        assert!(!auth.verify("BBBBB-BBBBB-BBBBB-BBBBX") && !auth.verify(&"b".repeat(21)));
    }
}
