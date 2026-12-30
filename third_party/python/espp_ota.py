"""Install the optional cable uploader explicitly. Importing it is always offline."""

import hashlib
import importlib.util
import json
from pathlib import Path
import sys
from tempfile import NamedTemporaryFile
from urllib.request import urlopen
from zipimport import zipimporter

HERE = Path(__file__).resolve().parents[1]
PINS = json.loads((HERE / "versions.json").read_text(encoding="ascii"))
VERSION = PINS["idf"]["espp/ota"]
ARCHIVE = HERE.parent / "build" / "deps" / f"espp-ota-{VERSION}.zip"
URL = f"https://components-file.espressif.com/components/espp/ota/{VERSION}/espp__ota-v{VERSION}.zip"


def verify(data):
    if hashlib.sha256(data).hexdigest() != PINS["usb_client_sha256"]:
        raise ValueError(f"Wrong SHA-256 for espp/ota {VERSION}. Check third_party/versions.json.")


def install():
    if ARCHIVE.exists():
        verify(ARCHIVE.read_bytes())
        return
    with urlopen(URL, timeout=30) as response:
        data = response.read(4 * 1024 * 1024)
    verify(data)
    ARCHIVE.parent.mkdir(exist_ok=True, parents=True)
    with NamedTemporaryFile(dir=ARCHIVE.parent, delete=False) as temp:
        temp.write(data)
    Path(temp.name).replace(ARCHIVE)


def load():
    if not ARCHIVE.is_file():
        raise ImportError("Run python -m third_party.python.espp_ota in the project root for USB uploads.")
    verify(ARCHIVE.read_bytes())
    # The upstream package uses absolute imports. Only expose that one package,
    # without putting the component archive or a source checkout on sys.path.
    spec = zipimporter(str(ARCHIVE / "python")).find_spec("espp_ota")
    if spec is None:
        raise ImportError(f"Missing Python client in {ARCHIVE}")
    client = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = client
    try:
        spec.loader.exec_module(client)
    except Exception:
        del sys.modules[spec.name]
        raise
    return client


if __name__ == "__main__":
    install()
    print(f"Verified espp/ota {VERSION} USB client in {ARCHIVE}")
else:
    client = load()
    OtaClient = client.OtaClient
    OtaError = client.OtaError
    UsbVendorTransport = client.UsbVendorTransport
    frame = client.frame
    protocol = client.protocol
    __all__ = ["OtaClient", "OtaError", "UsbVendorTransport", "frame", "protocol"]
