use ir_picker::Database;
use std::{env, path::PathBuf, process::ExitCode};
fn main() -> ExitCode {
    let args = env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .collect::<Vec<_>>();
    let [folder, file] = args.as_slice() else {
        eprintln!("Usage: puck_ir_index IR_FOLDER OUTPUT.bin");
        return ExitCode::from(2);
    };
    match Database::build(folder).and_then(|db| {
        db.save(file)?;
        Ok(db)
    }) {
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
        Ok(db) => {
            let r = db.report();
            println!(
                "{} of {} profiles indexed, {} decoded Power, {} raw Power only",
                db.profiles(),
                r.files,
                r.decoded,
                r.raw
            );
            ExitCode::SUCCESS
        }
    }
}
