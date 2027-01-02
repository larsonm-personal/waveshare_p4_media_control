//! Developer bench check for an already mounted directory. No USB or flash
//! driver, signature verification, staging, or installation is linked here.
use puck_update::{Identity, ImageDigest, PREFIX, Result, stick::StickMount};
use sha2::Digest as _;
use std::{env, fs::File, io::Read, process::ExitCode};

struct Hash(sha2::Sha256);
impl ImageDigest for Hash {
    fn new() -> Result<Self> {
        Ok(Self(Default::default()))
    }
    fn write(&mut self, bytes: &[u8]) -> Result<()> {
        self.0.update(bytes);
        Ok(())
    }
    fn snapshot(&self) -> Result<[u8; 32]> {
        Ok(self.0.clone().finalize().into())
    }
    fn finish(self) -> Result<[u8; 32]> {
        Ok(self.0.finalize().into())
    }
}

fn preview() -> Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let [current, directory, revision] = &args[..] else {
        return Err("Usage: inspect_drive CURRENT_APP MOUNTED_DIRECTORY P4_REVISION".into());
    };
    let revision = revision
        .to_str()
        .and_then(|s| s.parse::<u16>().ok())
        .filter(|r| (301..=399).contains(r))
        .ok_or("Expected a board revision from 301 to 399")?;
    let mut prefix = [0; PREFIX];
    File::open(current)
        .and_then(|mut f| f.read_exact(&mut prefix))
        .map_err(|_| "Cannot read current application header")?;
    let mount = StickMount::new(directory);
    let preview = mount.preview::<Hash>(Identity::decode(&prefix)?, revision, |_, _| Ok(()))?;
    println!("{}", preview.describe()?);
    Ok(())
}

fn main() -> ExitCode {
    match preview() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
