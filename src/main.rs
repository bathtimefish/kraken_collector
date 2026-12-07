#[macro_use]
extern crate log;
use anyhow::Result;
mod broker_client;
mod collectors;
mod config;
mod service;
use crate::config::CollectorCfg;

fn main() -> Result<(), anyhow::Error> {
    // The logger first: reading the settings reports the ones it cannot use
    env_logger::init();
    let config = CollectorCfg::default();
    info!("KRAKEN Collector -- The Highlevel Data Collector -- boot squence start.");
    service::start(&config).unwrap_or_else(|e| error!("Failed to start collector service: {}", e));
    Ok(())
}
