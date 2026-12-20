//! The `gradercraft` command: one executable for the command-line tools and
//! the local server that the web and desktop apps use.

use anyhow::Context;
use clap::{Parser, Subcommand};
use gradercraft_core::home::resolve_data_home;
use gradercraft_server::{contract, startup};
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "gradercraft",
    version,
    about = "Grade paper assignments faster, right on your own computer"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Run the GraderCraft server on this computer and serve the web app.
    Serve {
        /// Local port.
        #[arg(long, default_value_t = startup::DEFAULT_PORT)]
        port: u16,
        /// Server folder (course list and settings). Defaults to
        /// $GRADERCRAFT_SERVER_HOME, else ~/.gradercraft.
        #[arg(long)]
        home: Option<PathBuf>,
    },
    /// What an AI assistant runs in the folder the teacher made for it.
    Agent(gradercraft_agent::AgentArgs),
    /// Show how much of the API contract the server implements so far.
    ApiCoverage {
        /// Also list every operation not implemented yet.
        #[arg(long)]
        list: bool,
    },
}

fn main() -> anyhow::Result<()> {
    match Cli::parse().command {
        Command::Serve { port, home } => serve(port, home),
        Command::Agent(args) => gradercraft_agent::run(args),
        Command::ApiCoverage { list } => {
            let total = contract::operations().len();
            let missing = contract::missing();
            println!(
                "{} of {} API operations implemented ({} to go)",
                total - missing.len(),
                total,
                missing.len()
            );
            if list {
                for (method, path) in missing {
                    println!("  {method:6} {path}");
                }
            }
            Ok(())
        }
    }
}

fn serve(port: u16, home: Option<PathBuf>) -> anyhow::Result<()> {
    let home = home.unwrap_or_else(resolve_data_home);
    let prepared = startup::prepare(&home)?;
    for gone in &prepared.forgotten {
        println!(
            "Forgot a course whose temporary folder is gone: {}",
            gone.display()
        );
    }
    let runtime = tokio::runtime::Runtime::new()?;
    runtime.block_on(async move {
        let listener = startup::listen(port)
            .await
            .with_context(|| format!("port {port} is in use; try --port"))?;
        println!(
            "GraderCraft is running at http://127.0.0.1:{}",
            listener.local_addr()?.port()
        );
        println!("Server folder: {}", home.display());
        if prepared.auth_enabled() {
            println!("Sign-in is on: invited people sign in with their email and password.");
        }
        startup::run(listener, prepared, async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
        println!("GraderCraft stopped.");
        anyhow::Ok(())
    })
}
