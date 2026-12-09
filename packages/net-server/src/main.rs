//! Standalone server: `synchro-server <seed> [--port 38281] [--save state.json] [--export multidata.json]`.
//!
//! `--overlay <port>` also serves the OBS overlay on localhost.
//! `<seed>` is a Synchro `multidata.json` or an Archipelago output (`AP_<seed>.zip`
//! or `.archipelago`). `--export` writes the seed as Synchro multidata and exits.

use anyhow::{bail, Context, Result};
use net_server::{archipelago, MultiData, SynchroServer};
use std::path::PathBuf;

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();

    let mut args = std::env::args().skip(1);
    let mut multidata_path = None;
    let mut port = 38281u16;
    let mut save = None;
    let mut export = None;
    let mut overlay_port: Option<u16> = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--port" => port = args.next().context("--port needs a value")?.parse()?,
            "--save" => save = Some(PathBuf::from(args.next().context("--save needs a value")?)),
            "--overlay" => {
                overlay_port = Some(args.next().context("--overlay needs a port")?.parse()?)
            }
            "--export" => {
                export = Some(PathBuf::from(
                    args.next().context("--export needs a value")?,
                ))
            }
            "-h" | "--help" => {
                println!(
                    "usage: synchro-server <multidata.json | AP_<seed>.zip | .archipelago> \
                     [--port 38281] [--save state.json] [--overlay 38283] [--export multidata.json]"
                );
                return Ok(());
            }
            other if multidata_path.is_none() => multidata_path = Some(PathBuf::from(other)),
            other => bail!("unexpected argument {other}"),
        }
    }
    let path = multidata_path.context("missing seed path (see --help)")?;
    let bytes = std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
    let multidata = if bytes.first() == Some(&b'{') {
        MultiData::from_json(&String::from_utf8(bytes)?).map_err(anyhow::Error::msg)?
    } else {
        archipelago::read_output(&bytes)
            .map_err(anyhow::Error::msg)?
            .multidata
    };
    if let Some(out) = export {
        std::fs::write(&out, serde_json::to_string(&multidata)?)?;
        println!("wrote {}", out.display());
        return Ok(());
    }
    let server = SynchroServer::bind(([0, 0, 0, 0], port).into(), multidata, save).await?;
    if let Some(p) = overlay_port {
        let overlay =
            net_server::overlay::spawn_overlay(([127, 0, 0, 1], p).into(), server.room()).await?;
        tracing::info!("OBS overlay on http://localhost:{}/", overlay.addr.port());
        std::mem::forget(overlay); // lives as long as the process
    }
    server.run().await
}
