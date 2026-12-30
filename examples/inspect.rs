//! Print the command metadata for a projection on stdin.

use std::env;
use std::error::Error;
use std::fs::File;
use std::io::{self, Write};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args_os().skip(1);
    let (Some(settings), None) = (args.next(), args.next()) else {
        return Err("usage: inspect SETTINGS.json < MODEL.json".into());
    };
    let settings = serde_json::from_reader(File::open(settings)?)?;
    let model = serde_json::from_reader(io::stdin().lock())?;
    let plan = smithplates_cli::plan(&model, &settings)?;
    let mut out = io::stdout().lock();
    serde_json::to_writer_pretty(&mut out, &plan)?;
    writeln!(out)?;
    Ok(())
}
