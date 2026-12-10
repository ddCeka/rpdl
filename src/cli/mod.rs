use {
    crate::{
        cli::{
            args::{Cli, Commands},
            context::CliContext,
        },
        error::Result,
    },
    clap::{CommandFactory, Parser},
    clap_complete::{env::CompleteEnv, generate},
    std::io,
};

pub mod args;
pub mod commands;
pub mod context;
pub mod utils;

pub fn handle_dynamic_completions() {
    CompleteEnv::with_factory(Cli::command).complete();
}

pub async fn run() -> Result<()> {
    handle_dynamic_completions();

    let cli = Cli::parse();

    #[cfg(feature = "genreadme")]
    if cli.markdown_help {
        clap_markdown::print_help_markdown::<Cli>();
        return Ok(());
    }

    let ctx = CliContext {
        verbose: cli.global.verbose,
        quiet: cli.global.quiet,
    };

    match cli.command {
        Some(Commands::Get(args)) => commands::get::handle(args, &ctx).await?,
        Some(Commands::Torrent(args)) => commands::torrent::handle(args, &ctx).await?,
        Some(Commands::Schedule(args)) => commands::schedule::handle(args, &ctx).await?,
        Some(Commands::Probe(args)) => commands::probe::handle(args, &ctx).await?,
        Some(Commands::Completions { shell, dynamic }) => {
            let mut cmd = Cli::command();
            let name = cmd.get_name().to_string();
            if dynamic {
                println!("{}", shell.dynamic_init_script(&name));
            } else {
                generate(shell, &mut cmd, name, &mut io::stdout());
            }
        }
        None => {
            if cli.default_get.targets.is_empty() && !cli.default_get.resume {
                Cli::command().print_help()?;
                println!();
                return Ok(());
            }
            commands::get::handle(cli.default_get, &ctx).await?;
        }
    }

    Ok(())
}
