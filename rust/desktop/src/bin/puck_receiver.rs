//! Offline JSONL reader. Never echo an invalid input or a raw decoder error.
use puck_desktop::recording::Replay;
use std::{
    io::{self, Write},
    process::ExitCode,
};
fn main() -> ExitCode {
    if !std::env::args_os().skip(1).eq(["--replay"]) {
        return ExitCode::from(2);
    }
    let Ok(replay) = Replay::read(io::stdin().lock()) else {
        return ExitCode::FAILURE;
    };
    let mut out = io::stdout().lock();
    for frame in replay.samples() {
        if writeln!(out, "{}", frame.public()).is_err() {
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}
