"""Disposable test CA and service certificates for the recovery target."""

import sys
from datetime import UTC, datetime, timedelta
from pathlib import Path

from cryptography import x509
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import ec


def name(value):
    return x509.Name([x509.NameAttribute(x509.NameOID.COMMON_NAME, value)])


def generate(folder):
    folder.mkdir(parents=True, exist_ok=True)
    now = datetime.now(UTC)
    day = timedelta(days=1)
    signer = ec.generate_private_key(ec.SECP256R1())
    issuer = name("Puck isolated trial")
    pem = serialization.Encoding.PEM

    def issue(subject, key, end):
        return (
            x509.CertificateBuilder()
            .subject_name(subject)
            .issuer_name(issuer)
            .public_key(key.public_key())
            .serial_number(x509.random_serial_number())
            .not_valid_before(now - 2 * day)
            .not_valid_after(end)
        )

    root = (
        issue(issuer, signer, now + 7 * day)
        .add_extension(x509.BasicConstraints(ca=True, path_length=0), critical=True)
        .sign(signer, hashes.SHA256())
    )
    (folder / "trial_ca.pem").write_bytes(root.public_bytes(pem))

    def fixture(label, host, end):
        key = ec.generate_private_key(ec.SECP256R1())
        cert = (
            issue(name(host), key, end)
            .add_extension(x509.BasicConstraints(ca=False, path_length=None), critical=True)
            .add_extension(x509.SubjectAlternativeName([x509.DNSName(host)]), critical=False)
            .sign(signer, hashes.SHA256())
        )
        (folder / f"{label}.pem").write_bytes(cert.public_bytes(pem))
        (folder / f"{label}.key").write_bytes(
            key.private_bytes(pem, serialization.PrivateFormat.PKCS8, serialization.NoEncryption())
        )

    fixture("valid", "ha.fixture.test", now + 7 * day)
    fixture("renewed", "ha.fixture.test", now + 7 * day)
    fixture("expired", "ha.fixture.test", now - day)
    fixture("wrong", "other.fixture.test", now + 7 * day)


if __name__ == "__main__":
    generate(Path(sys.argv[1]))
