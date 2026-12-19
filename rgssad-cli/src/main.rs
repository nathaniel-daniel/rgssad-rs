mod commands;

use clap::CommandFactory;
use clap::Parser;

#[derive(Debug, Parser)]
#[command(about = "An extractor for rgssad archives")]
struct Options {
    #[command(subcommand)]
    subcommand: Subcommand,
}

#[derive(Debug, clap::Subcommand)]
enum Subcommand {
    Unpack(self::commands::unpack::Options),
    Pack(self::commands::pack::Options),
    GenerateCompletions(nd_util::ClapGenerateCompletionOptions),
    TamperCheck(self::commands::tamper_check::Options),
}

fn main() -> anyhow::Result<()> {
    let options = Options::parse();

    match options.subcommand {
        Subcommand::Unpack(options) => self::commands::unpack::exec(options)?,
        Subcommand::Pack(options) => self::commands::pack::exec(options)?,
        Subcommand::GenerateCompletions(options) => options.exec(&mut Options::command())?,
        Subcommand::TamperCheck(options) => self::commands::tamper_check::exec(options)?,
    }

    Ok(())
}
