#[macro_use]
extern crate log;
use anyhow::Result;
mod broker_client;
mod collectors;
mod config;
mod service;
use crate::config::CollectorCfg;

fn main() -> Result<(), anyhow::Error> {
    let config = CollectorCfg::default();
    env_logger::init();
    info!("KRAKEN Collector -- The Highlevel Data Collector -- boot squence start.");
    service::start(&config).unwrap_or_else(|e| error!("Failed to start collector service: {}", e));
    Ok(())
}
