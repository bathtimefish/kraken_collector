use crate::{
    collectors::{
        camera::CameraFactory, email::EmailFactory, grpc::GrpcFactory, ibeacon::IbeaconFactory,
        mqtt::MqttFactory, serial::SerialFactory, tcp::TcpFactory, textfile::TextfileFactory,
        webhook::WebhookFactory, websocket::WebsocketFactory, CollectorFactory,
    },
    config::CollectorCfg,
};

#[cfg(feature = "bjig")]
use crate::collectors::bjig::BjigFactory;

#[cfg(feature = "direct4b")]
use crate::collectors::direct4b::Direct4bFactory;

#[tokio::main(flavor = "multi_thread", worker_threads = 4)]
pub async fn start(config: &CollectorCfg) -> Result<(), anyhow::Error> {
    let factories: Vec<Box<dyn CollectorFactory>> = vec![
        Box::new(WebhookFactory::new(config.clone())),
        Box::new(MqttFactory::new(config.clone())),
        Box::new(WebsocketFactory::new(config.clone())),
        Box::new(IbeaconFactory::new(config.clone())),
        Box::new(SerialFactory::new(config.clone())),
        Box::new(TextfileFactory::new(config.clone())),
        Box::new(CameraFactory::new(config.clone())),
        Box::new(EmailFactory::new(config.clone())),
        #[cfg(feature = "bjig")]
        Box::new(BjigFactory::new(config.clone())),
        Box::new(TcpFactory::new(config.clone())),
        Box::new(GrpcFactory::new(config.clone())),
        #[cfg(feature = "direct4b")]
        Box::new(Direct4bFactory::new(config.clone())),
    ];

    let mut handles = Vec::new();

    for factory in &factories {
        let service = factory.create();
        let name = service.name();
        if service.is_enable() {
            debug!("starting {} collector service...", name);
            let handle = std::thread::spawn(move || {
                let started = service.start();
                match started {
                    Ok(_) => debug!("{} collector started.", name),
                    Err(e) => error!("Failed to start {} collector: {}", name, e),
                }
            });
            handles.push(handle);
        }
    }
    if !handles.is_empty() {
        debug!("collector service started.");
        for handle in handles {
            handle.join().unwrap();
        }
    } else {
        return Err(anyhow::anyhow!("all collector service are not enabled."));
    }
    Ok(())
}
