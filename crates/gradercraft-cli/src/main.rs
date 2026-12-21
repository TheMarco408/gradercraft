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
        // The error says why: 127.0.0.1 taken, or [::1] held by another
        // program (see `startup::listen`).
        let listener = startup::listen(port)
            .await
            .with_context(|| format!("GraderCraft cannot listen on port {port}; try --port"))?;
        let origin = format!("http://127.0.0.1:{}", listener.local_addr()?.port());
        println!("GraderCraft is running at {origin}");
        println!("Server folder: {}", home.display());
        print_owner_link(&prepared, &origin);
        // A link works for one minute: Enter prints a new one. When nothing
        // can be typed here (no terminal), this thread just ends.
        let fresh = prepared.state.clone();
        let fresh_origin = origin.clone();
        std::thread::spawn(move || {
            for line in std::io::stdin().lines() {
                if line.is_err() {
                    break;
                }
                match fresh.owner_link(&fresh_origin) {
                    Some(link) => println!("Open this link in your browser: {link}"),
                    None => break,
                }
                print_dev_link(&fresh);
            }
        });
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

/// Print the one-time link that makes the browser opening it the owner, in
/// place of the plain address, which opens only the page saying how to get
/// in. The link works once, for one minute. What it gives lasts while this
/// server runs and the browser stays open, so the plain address (or a
/// bookmark to it) works until then; after a restart, a new link is needed.
fn print_owner_link(prepared: &startup::Prepared, origin: &str) {
    match prepared.owner_link(origin) {
        Some(link) => {
            println!("Open this link in your browser: {link}");
            println!(
                "It works once, within a minute. Press Enter here for a new one. \
                 After that, {origin}/ opens GraderCraft in that browser until this server \
                 stops or the browser is closed."
            );
            print_dev_link(&prepared.state);
        }
        None => println!("No link to open GraderCraft could be made: the server key is missing."),
    }
}

/// The address of the web app's development server (`npm run dev` in
/// `web/`), which passes the API on to this server.
const DEV_ORIGIN: &str = "http://localhost:5173";

/// In a development build only (`cargo run`), also print a link for the
/// web app's development server: a browser there needs a cookie for that
/// address, which a link to this server's own address does not give. An
/// installed GraderCraft is a release build and never prints it. Each link
/// carries a code of its own, as each works once.
fn print_dev_link(state: &gradercraft_server::AppState) {
    if cfg!(debug_assertions)
        && let Some(link) = state.owner_link(DEV_ORIGIN)
    {
        println!("With `npm run dev`: {link}");
    }
}
