use crate::config::Config;
use crate::error::Result;
use crate::models::EnvironmentEvent;
use std::path::Path;

/// Result of checking the efms status.
pub struct Status {
    pub config_found: bool,
    pub config: Option<Config>,
    pub server_running: bool,
    pub recent_events: Option<Vec<EnvironmentEvent>>,
}

/// Check the status of the efms environment.
pub async fn check(root: &Path) -> Result<Status> {
    let config = Config::load(root)?;
    let config_found = config.is_some();

    let (server_running, recent_events) = if let Some(ref cfg) = config {
        check_server(cfg.port).await
    } else {
        (false, None)
    };

    Ok(Status {
        config_found,
        config,
        server_running,
        recent_events,
    })
}

/// Try to reach the running server and fetch recent events.
async fn check_server(port: u16) -> (bool, Option<Vec<EnvironmentEvent>>) {
    let health_url = format!("http://127.0.0.1:{port}/health");
    let history_url = format!("http://127.0.0.1:{port}/events/history");

    let client = match reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(2))
        .build()
    {
        Ok(c) => c,
        Err(_) => return (false, None),
    };

    let healthy = client
        .get(&health_url)
        .send()
        .await
        .map(|r| r.status().is_success())
        .unwrap_or(false);

    if !healthy {
        return (false, None);
    }

    let events = match client.get(&history_url).send().await {
        Ok(resp) => resp.json::<Vec<EnvironmentEvent>>().await.ok(),
        Err(_) => None,
    };

    (true, events)
}
