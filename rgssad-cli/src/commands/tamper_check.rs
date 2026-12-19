use anyhow::Context;
use anyhow::ensure;
use std::fs::File;
use std::path::PathBuf;

fn bool_to_status_str(value: bool) -> &'static str {
    if value { "OK" } else { "MISMATCH" }
}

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
        println!("{}: {}", file.name(), bool_to_status_str(matched));

        any_mismatched |= !matched;
    }

    let terminator = reader
        .terminator()
        .context("Archive is missing its end-of-table entry")?;
    let archive_key = reader.key().context("Archive key is missing")?;

    let matched = archive_key == rng.next_u32().wrapping_mul(9).wrapping_add(3);
    println!("Archive key: {}", bool_to_status_str(matched));
    any_mismatched |= !matched;

    for (index, value) in terminator.iter().enumerate().skip(1) {
        let expected = rng.next_u32() ^ archive_key;
        let matched = *value == expected;
        println!(
            "end-of-table field {index}: {}",
            bool_to_status_str(matched)
        );
        any_mismatched |= !matched;
    }

    ensure!(!any_mismatched, "One or more files were tampered with");

    Ok(())
}
