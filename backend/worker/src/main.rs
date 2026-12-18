use pouchly_config::AppConfig;
use pouchly_event_bus::EventBus;
use pouchly_observability::init_tracing;
use pouchly_task_runtime::TaskRuntime;
use std::time::Duration;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config = AppConfig::from_env()?;
    init_tracing(&config.log_level);

    let bus = EventBus::new(128);
    let runtime = TaskRuntime::new(4);
    let mut rx = bus.subscribe();
    let mut heartbeat = tokio::time::interval(Duration::from_secs(60));

    tracing::info!("pouchly-worker started");
    loop {
        tokio::select! {
            _ = heartbeat.tick() => {
                let job = runtime.enqueue_record("heartbeat", "maintenance.heartbeat");
                let _ = runtime.run_tracked(&job.id, || async { Ok(()) }).await;
            }
            evt = rx.recv() => {
                if let Ok(event) = evt {
                    tracing::info!(event_type = %event.event_type, workspace = %event.workspace_id, "consumed event");
                }
            }
            _ = tokio::signal::ctrl_c() => {
                tracing::info!("pouchly-worker shutting down gracefully");
                break;
            }
        }
    }
    Ok(())
}
