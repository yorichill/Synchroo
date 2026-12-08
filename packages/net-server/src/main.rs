//! Standalone server: `synchro-server <multidata.json> [--port 38281] [--save state.json]`.

use anyhow::{bail, Context, Result};
use net_server::{MultiData, SynchroServer};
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
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--port" => port = args.next().context("--port needs a value")?.parse()?,
            "--save" => save = Some(PathBuf::from(args.next().context("--save needs a value")?)),
            "-h" | "--help" => {
                println!(
                    "usage: synchro-server <multidata.json> [--port 38281] [--save state.json]"
                );
                return Ok(());
            }
            other if multidata_path.is_none() => multidata_path = Some(PathBuf::from(other)),
            other => bail!("unexpected argument {other}"),
        }
    }
    let path = multidata_path.context("missing multidata.json path (see --help)")?;
    let json =
        std::fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
    let multidata = MultiData::from_json(&json).map_err(anyhow::Error::msg)?;
    let server = SynchroServer::bind(([0, 0, 0, 0], port).into(), multidata, save).await?;
    server.run().await
}
