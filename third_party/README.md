# Third-party dependencies

Edit [versions.json](versions.json) for exact direct pins. Run these from the repository root with Python 3.11+.

```powershell
python third_party/deps.py list     # Show every pin
python third_party/deps.py updates  # Read upstream metadata without changing files
python third_party/deps.py sync     # Regenerate pip, ESP-IDF and npm manifests after an edit
python third_party/deps.py check    # Offline check of manifests and direct lock entries
```

| Used by | Dependencies |
| --- | --- |
| [CMake](cmake/) | LVGL, Beamhound, optional Flipper IRDB |
| [IR catalog](python/openinfrared.py) | OpenInfrared ZIP, fetched on request and verified on every use |
| [Board and simulator](setup.ps1) | ESP-IDF, Waveshare knob helpers, ESP-EMU WASM. RAM tests use the same SDK. |
| ESP Component Manager | waveshare_boards, esp_board_manager, LVGL, [mDNS](https://components.espressif.com/components/espressif/mdns), esp_tinyusb |
| [Board tools](python/board.txt) | esp-bmgr-assist, FontTools, esptool, cryptography. The [USB uploader](python/espp_ota.py) reuses espp/ota. |
| Python clients | aiowebostv, androidtvremote2, PyChromecast, pyheos, panacotta, aioesphomeapi, aiohttp, zeroconf |
| [P4 vector graphics](cmake/lvgl_idf.cmake) | LVGL's built-in SVG parser and ThorVG software backend, pinned with LVGL. The P4 build keeps a signed-char warning in the bundled compressor nonfatal. |
| [ESP-EMU network](../docs/live-room.md#code-layout) | [tcpip.js](https://github.com/chipmk/tcpip.js) supplies a user-space IP peer. [ws](https://github.com/websockets/ws) connects the loopback display and test peers. Install from the [npm lock](web/package-lock.json) with `.\lint-js.ps1 -Install -Check`. |
| [Lint](lint-tools.ps1) | clang-format, cppcheck, Ruff, ESLint, @eslint/js, globals, html-validate, Prettier, npm bootstrap for pnpm |

[Cargo.lock](../rust/Cargo.lock) pins the Rust dependencies for both
Windows and ESP-IDF. These include serde_json, roxmltree, hidparser and
the Rust backend of flate2. Review direct features in each Cargo.toml.
Use [the Rust instructions](../rust/README.md) for both toolchains.

The optional Python cable uploader uses the official espp/ota archive,
independently of the P4 build. `python -m third_party.python.espp_ota`
downloads the pinned version into ignored `build/deps` and checks
`usb_client_sha256`. Imports only read the validated local archive.
When changing the upstream version, verify the new archive independently
and update its digest. The board and live emulator need no PC client.

## Setup and updates

- On Windows, `.\third_party\setup.ps1 -Clients` prepares the module and PC virtual environments using Python 3.12+. In an activated [board SDK shell](../hardware/README.md#build-without-connecting-a-device), `.\third_party\setup.ps1 -Board -Emulator` installs the board tools, checks out Waveshare and verifies ESP-EMU under `build/deps`. The script sets the paths for that shell.
- `updates` compares release pins with public registry versions and commit pins with the default branch HEAD. A changed HEAD needs review. A failed lookup returns a nonzero exit code. Review compatibility before upgrading, especially SDK constraints and IR references.
- For archives, change both the ref and its verified SHA-256. Run `sync`, refresh any stale locks and run `check` plus the affected tests. For [npm](web/package-lock.json) run `.\third_party\setup.ps1 -WebLock`. For the [board lock](../hardware/dependencies.lock) reconfigure the ordinary hardware build. Keep profile-specific locks in their build folders.
- CMake reads the catalog directly. Remove cached `FETCHCONTENT_SOURCE_DIR_*` overrides when changing versions. Generated manifests stay beside their consumers so extracted modules can use standard tools. Python pins cover direct packages. npm and IDF also resolve transitive dependencies in their locks.
