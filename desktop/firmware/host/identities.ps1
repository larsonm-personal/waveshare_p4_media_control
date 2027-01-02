# Disposable peer identities. Never import these into a Windows certificate store.
$ErrorActionPreference = 'Stop'
$now = [DateTimeOffset]::UtcNow
foreach ($name in 'television','shield','cast','television-spare','shield-spare','cast-spare') {
    $key = [Security.Cryptography.RSA]::Create(2048)
    try {
        $request = [Security.Cryptography.X509Certificates.CertificateRequest]::new(
            "CN=$name.test", $key, [Security.Cryptography.HashAlgorithmName]::SHA256,
            [Security.Cryptography.RSASignaturePadding]::Pkcs1)
        $cert = $request.CreateSelfSigned($now.AddDays(-1), $now.AddYears(5))
        try {
            [Convert]::ToBase64String($cert.Export([Security.Cryptography.X509Certificates.X509ContentType]::Pfx, ''))
        } finally { $cert.Dispose() }
    } finally { $key.Dispose() }
}
