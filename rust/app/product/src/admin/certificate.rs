//! Compare the first DER certificate with a TLS peer or a browser's
//! certificate viewer. Never hash the PEM formatting or a private key.
use crate::prelude::Result;
use base64::{Engine, engine::general_purpose::STANDARD};

pub(crate) fn digest(der: &[u8]) -> Result<String> {
    if der.is_empty() {
        return Err("No certificate".into());
    }
    Ok(puck_storage::records::checksum(der)?.to_ascii_uppercase())
}

pub(crate) fn fingerprint(chain: &str) -> Result<String> {
    let pem = chain
        .trim_start()
        .strip_prefix("-----BEGIN CERTIFICATE-----")
        .and_then(|rest| rest.split_once("-----END CERTIFICATE-----"))
        .ok_or("Missing server certificate")?
        .0;
    let encoded: String = pem.lines().map(str::trim).collect();
    digest(
        &STANDARD
            .decode(encoded)
            .map_err(|_| "Invalid server certificate")?,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compare_the_leaf_only_without_pem_framing() {
        let leaf = "-----BEGIN CERTIFICATE-----\r\nYWJj\r\n-----END CERTIFICATE-----\n";
        assert_eq!(
            fingerprint(&format!("{leaf}{leaf}")).unwrap(),
            "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD"
        );
        for invalid in [
            "",
            "YWJj",
            "-----BEGIN CERTIFICATE-----\nYWJj",
            "-----BEGIN CERTIFICATE-----\n-----END CERTIFICATE-----",
        ] {
            assert!(fingerprint(invalid).is_err());
        }
    }
}
