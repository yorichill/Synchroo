//! `synchro-hzd-client`: plays Horizon Zero Dawn (PC) in a Synchro session.
//!
//! ```text
//! synchro-hzd-client --server 192.168.1.20:38281 --name Aloy [--password X] [--deathlink]
//!                    [--addresses hzd-addresses.yml]
//! synchro-hzd-client --template > hzd-addresses.yml     # empty address file to fill in
//! synchro-hzd-client --status [--addresses hzd-addresses.yml]
//! ```

use std::path::PathBuf;

use anyhow::{bail, Context, Result};
use engine_generator::config::GameConfig;
use game_client::addresses::Addresses;
use game_client::client::Event;
use game_client::HZD_CONFIG;

const PROCESSES: &[&str] = &["HorizonZeroDawn.exe", "HorizonZeroDawnRemastered.exe"];

struct Args {
    server: Option<String>,
    name: Option<String>,
    password: Option<String>,
    addresses: PathBuf,
    death_link: bool,
    template: bool,
    status: bool,
}

fn parse() -> Result<Args> {
    let mut a = Args {
        server: None,
        name: None,
        password: None,
        addresses: PathBuf::from("hzd-addresses.yml"),
        death_link: false,
        template: false,
        status: false,
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let mut value = || {
            it.next()
                .with_context(|| format!("{arg} attend une valeur"))
        };
        match arg.as_str() {
            "--server" => a.server = Some(value()?),
            "--name" => a.name = Some(value()?),
            "--password" => a.password = Some(value()?),
            "--addresses" => a.addresses = PathBuf::from(value()?),
            "--deathlink" => a.death_link = true,
            "--template" => a.template = true,
            "--status" => a.status = true,
            "-h" | "--help" => {
                println!(
                    "{}",
                    include_str!("main.rs")
                        .lines()
                        .take(9)
                        .skip(2)
                        .map(|l| l.trim_start_matches("//! "))
                        .collect::<Vec<_>>()
                        .join("\n")
                );
                std::process::exit(0);
            }
            other => bail!("option inconnue : {other}"),
        }
    }
    Ok(a)
}

fn load(path: &PathBuf) -> Result<Addresses> {
    let text = std::fs::read_to_string(path).with_context(|| {
        format!(
            "fichier d'adresses {} introuvable (crée-le avec --template)",
            path.display()
        )
    })?;
    Addresses::from_yaml(&text).with_context(|| format!("{} illisible", path.display()))
}

fn status(a: &Addresses) {
    let ((c, ct), (i, it)) = a.coverage();
    println!(
        "Checks trouvés : {c}/{ct} · objets : {i}/{it} · santé (DeathLink) : {} · objectif : {}",
        if a.health.as_ref().is_some_and(|h| h.mapped()) {
            "oui"
        } else {
            "non"
        },
        if a.goal.as_ref().is_some_and(|g| g.at.mapped()) {
            "oui"
        } else {
            "non"
        }
    );
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = parse()?;
    if args.template {
        let config = GameConfig::from_yaml(HZD_CONFIG)?;
        print!("{}", Addresses::template(&config, PROCESSES).to_yaml());
        return Ok(());
    }
    let addresses = load(&args.addresses)?;
    status(&addresses);
    if args.status {
        return Ok(());
    }
    let (Some(server), Some(name)) = (args.server, args.name) else {
        bail!("--server et --name sont nécessaires");
    };
    run_on_game(server, name, args.password, args.death_link, addresses).await
}

#[cfg(windows)]
async fn run_on_game(
    server: String,
    name: String,
    password: Option<String>,
    death_link: bool,
    addresses: Addresses,
) -> Result<()> {
    use game_client::bridge::Bridge;
    use game_client::client::ClientConfig;
    use game_client::memory::GameProcess;

    let process = loop {
        match GameProcess::attach(&addresses.processes, addresses.module.as_deref()) {
            Ok(p) => break p,
            Err(e) => {
                eprintln!("En attente du jeu : {e}");
                tokio::time::sleep(std::time::Duration::from_secs(3)).await;
            }
        }
    };
    println!("Jeu trouvé : {} (pid {})", process.exe, process.pid);
    let mut cfg = ClientConfig::new(&server, &name);
    cfg.password = password;
    cfg.death_link = death_link;
    cfg.state_file = Some(PathBuf::from(format!("synchro-hzd-{name}.json")));
    let mut bridge = Bridge::new(process, addresses);
    game_client::client::run(cfg, &mut bridge, print_event, async {
        let _ = tokio::signal::ctrl_c().await;
    })
    .await
}

#[cfg(not(windows))]
async fn run_on_game(_: String, _: String, _: Option<String>, _: bool, _: Addresses) -> Result<()> {
    bail!("le client lit la mémoire du jeu et ne marche que sous Windows")
}

#[allow(dead_code)]
fn print_event(e: Event) {
    match e {
        Event::Connected { slot, missing } => {
            println!("Connecté (slot {slot}), {missing} checks restants")
        }
        Event::Checked(n) => println!("Check : {n}"),
        Event::Received { item, given: true } => println!("Reçu : {item}"),
        Event::Received { item, given: false } => {
            println!("Reçu : {item} (adresse inconnue, à donner à la main)")
        }
        Event::DeathSent => println!("Mort envoyée (DeathLink)"),
        Event::DeathReceived(who) => println!("DeathLink : mort à cause de {who}"),
        Event::Goal => println!("Objectif atteint !"),
    }
}
