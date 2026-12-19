use anyhow::Context;
use anyhow::ensure;
use std::fs::File;
use std::path::PathBuf;

#[derive(Debug, clap::Args)]
#[command(about = "Check if an rgss3a file has been tampered with.")]
pub struct Options {
    #[arg(help = "The archive file to check")]
    pub input: PathBuf,
}

pub fn exec(options: Options) -> anyhow::Result<()> {
    let file = File::open(options.input)?;
    let mut reader = rgssad::Reader3::new(file);
    let mut rng = rgssad::MsvcRand::new();
    let mut any_mismatched = false;
    while let Some(file) = reader.read_file()? {
        let matched = file.key() == rng.next_u32();
        let status_str = if matched { "OK" } else { "MISMATCH" };
        println!("{}: {}", file.name(), status_str);

        any_mismatched |= !matched;
    }

    // The engine fills the rest of the end-of-table entry with the RNG sequence,
    // after skipping one value.
    let terminator = reader
        .terminator()
        .context("Archive is missing its end-of-table entry")?;
    let archive_key = reader.key().context("Archive key is missing")?;
    rng.next_u32();
    for (index, value) in terminator.iter().enumerate().skip(1) {
        let expected = rng.next_u32() ^ archive_key;
        let matched = *value == expected;
        println!(
            "end-of-table field {index}: {}",
            if matched { "OK" } else { "MISMATCH" }
        );
        any_mismatched |= !matched;
    }

    ensure!(!any_mismatched, "One or more files were tampered with");

    Ok(())
}
