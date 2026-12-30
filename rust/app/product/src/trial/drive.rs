//! Simulated mass-storage host. The installer reopens the *real* FAT
//! volume only after the test host has closed all files and ejected.
use super::{
    host::{Card, File, Selection},
    *,
};
use crate::device::usb::Volume;
use puck_config::setup;
use puck_policy::{
    bindings::identifier,
    documents::{FILES, MAX_FILE},
};
use puck_profiles::{Secret, account};
use puck_storage::drive::WIFI_FILE;
use puck_storage::drive::{Drive, Filesystem};
use puck_storage::records::{DRAWING, MAP};
use std::{
    fs,
    io::{Read, Seek, SeekFrom, Write},
};

const IMAGE: &str = "UPDATE.BIN";

fn limit(path: &str) -> Option<usize> {
    if path == account::TOKEN_FILE
        || path == account::LIVE
        || FILES.iter().any(|f| f.name == path)
        || setup::factory().0.iter().any(|p| p.live == path)
    {
        return Some(MAX_FILE);
    }
    let (id, file) = path.strip_prefix("remotes/")?.split_once('/')?;
    if !identifier(id) {
        return None;
    }
    match file {
        "profile.jsonc" => Some(MAP),
        "face.svg" => Some(DRAWING),
        _ => None,
    }
}
fn read_only(volume: &Drive<Volume>, name: &str) -> Result<()> {
    volume.filesystem.lock(name, true)?;
    if !volume.filesystem.info(name)?.is_some_and(|i| i.locked) {
        return Err("Cannot set read-only".into());
    }
    println!("OTA host read-only {name}");
    Ok(())
}
fn edits(
    file: &Selection,
    card: &mut Card,
    volume: &Drive<Volume>,
    session: &Session,
) -> Result<()> {
    if file.size > 6 * MAX_FILE * (FILES.len() + setup::factory().0.len() + 2) {
        return Err("Files too large".into());
    }
    let data = card.contents(session)?;
    let mut edits = Json::parse(&data).ok_or("No settings files")?;
    let map = edits
        .as_object_mut()
        .filter(|m| !m.is_empty())
        .ok_or("No settings files")?;
    for (name, value) in &*map {
        let max = limit(name).ok_or("Choose a live file")?;
        if value.as_str().is_none_or(|text| text.len() > max) {
            return Err(if max == MAX_FILE {
                "File over 8 KiB"
            } else {
                "Handset too large"
            }
            .into());
        }
    }
    if file.fault == "templates" {
        let missing = "display.template.jsonc";
        volume.writable(missing)?;
        fs::remove_file(volume.path(missing)).map_err(|_| "Cannot damage templates")?;
        volume.refresh("pages/setup/menu.template.jsonc", "", true)?;
        println!("OTA host damaged templates");
    }
    for (name, value) in map {
        if name.starts_with("remotes/") {
            let (folder, _) = name.rsplit_once('/').ok_or("Choose a live file")?;
            volume.directory(folder)?;
        }
        let Json::String(text) = value.take() else {
            return Err("No settings files".into());
        };
        let text = Secret::new(text);
        fs::write(volume.path(name), text.as_bytes()).map_err(|_| "Cannot write settings")?;
        if file.fault == "readonly" {
            read_only(volume, name)?;
        }
    }
    Ok(())
}

pub fn copy(file: &Selection, card: &mut Card, session: &Session) -> Result<Screen> {
    let drive = Volume::mount(false)?;
    if file.file == File::Settings {
        edits(file, card, &drive, session)?;
        return Ok(Screen::Copied);
    }
    let wifi = file.file == File::Wifi;
    if !wifi {
        let _ = fs::remove_file(drive.path("SECOND.BIN"));
    }
    if file.fault == "extra" {
        fs::File::create(drive.path(if wifi { "OTHER.JSON" } else { "SECOND.BIN" }))
            .map_err(|_| "Cannot create file")?;
    }
    let name = if wifi { WIFI_FILE } else { IMAGE };
    let mut output = fs::File::create(drive.path(name)).map_err(|_| "Cannot create file")?;
    let full = file.fault == "full";
    if full {
        let path = drive.filesystem.fat_path("FILLER.TMP")?;
        // SAFETY: the mounted drive and NUL-terminated path live through
        // the synchronous FatFs call, which fills the remaining space.
        if !unsafe { sdk::media_fill_file(path.as_ptr(), 10 * 1024 * 1024) } {
            return Err("Cannot fill test drive".into());
        }
    }
    let result = (|| -> Result<()> {
        let mut buf = Secret::new([0; 4096]);
        while card.sent() < file.size {
            let n = card.next(&mut buf)?;
            output.write_all(&buf[..n]).map_err(|e| {
                if e.kind() == std::io::ErrorKind::StorageFull
                    || e.kind() == std::io::ErrorKind::WriteZero
                {
                    "Drive full"
                } else {
                    "Copy failed"
                }
            })?;
            session.progress(card.sent(), file.size)?;
        }
        output.flush().map_err(|_| "Cannot flush drive")?;
        Ok(())
    })();
    drop(output);
    if full {
        fs::remove_file(drive.path("FILLER.TMP")).map_err(|_| "Cannot clear test file")?;
    }
    result?;
    if wifi && file.fault == "readonly" {
        read_only(&drive, name)?;
    }
    Ok(Screen::Copied)
}

pub fn change_sector() -> Result<()> {
    let drive = Volume::mount(false)?;
    let mutate = || -> std::io::Result<()> {
        let mut file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(drive.path(IMAGE))?;
        let mut byte = [0];
        file.seek(SeekFrom::Start(4096))?;
        file.read_exact(&mut byte)?;
        file.seek(SeekFrom::Start(4096))?;
        file.write_all(&[byte[0] ^ 1])?;
        file.flush()
    };
    mutate().map_err(|_| "Fault injection failed".into())
}

pub fn handsets(edit: bool) -> Result<Screen> {
    let volume = Volume::mount(false)?;
    if edit {
        volume.refresh("remotes/shield-2019/profile.jsonc", "edited map", false)?;
        volume.refresh("remotes/shield-2019/face.svg", "edited drawing", true)?;
        fs::remove_file(volume.path("remotes/denon-rc1262/face.svg"))
            .map_err(|_| "Cannot erase a drawing")?;
        volume.directory("remotes/private")?;
        volume.refresh("remotes/private/profile.jsonc", "private map", false)?;
        volume.refresh("remotes/private/face.svg", "private drawing", false)?;
        println!("OTA host edited handsets");
    } else {
        const ERR: &str = "Cannot list handsets";
        for folder in fs::read_dir(volume.path("remotes")).map_err(|_| ERR)? {
            let folder = folder.map_err(|_| ERR)?;
            let id = folder.file_name().into_string().map_err(|_| ERR)?;
            for file in fs::read_dir(folder.path()).map_err(|_| ERR)? {
                let file = file.map_err(|_| ERR)?;
                let name = file.file_name().into_string().map_err(|_| ERR)?;
                let info = volume
                    .filesystem
                    .info(&format!("remotes/{id}/{name}"))?
                    .ok_or(ERR)?;
                let mut input = fs::File::open(file.path()).map_err(|_| ERR)?;
                let mut buf = [0; 1024];
                let mut digest = crc32fast::Hasher::new();
                loop {
                    let n = input.read(&mut buf).map_err(|_| ERR)?;
                    if n == 0 {
                        break;
                    }
                    digest.update(&buf[..n]);
                }
                println!(
                    "OTA host {id}/{name} {} {} {}",
                    if info.locked { "ro" } else { "rw" },
                    info.size,
                    digest.finalize()
                );
            }
        }
        println!("OTA host listed handsets");
    }
    Ok(Screen::Armed)
}
