use anyhow::{Context, Result, bail};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;

use crate::config::Config;

/// Subscribe to events over the websocket API and print each one as a JSON line.
pub async fn watch(config: &Config, event_type: Option<&str>) -> Result<()> {
    let (mut socket, _) = tokio_tungstenite::connect_async(config.ws_url())
        .await
        .context("connecting to websocket")?;

    authenticate(&mut socket, &config.token).await?;

    let mut subscribe = json!({"id": 1, "type": "subscribe_events"});
    if let Some(event_type) = event_type {
        subscribe["event_type"] = json!(event_type);
    }
    socket.send(Message::text(subscribe.to_string())).await?;

    while let Some(message) = socket.next().await {
        let Message::Text(text) = message.context("reading websocket message")? else {
            continue;
        };
        let value: Value = serde_json::from_str(&text).context("parsing event")?;
        match value["type"].as_str() {
            Some("event") => println!("{}", serde_json::to_string(&value["event"])?),
            Some("result") if !value["success"].as_bool().unwrap_or(false) => {
                bail!("subscription failed: {}", value["error"]);
            }
            _ => {}
        }
    }
    Ok(())
}

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn authenticate(socket: &mut Socket, token: &str) -> Result<()> {
    loop {
        let Some(message) = socket.next().await else {
            bail!("websocket closed during authentication");
        };
        let Message::Text(text) = message.context("reading auth message")? else {
            continue;
        };
        let value: Value = serde_json::from_str(&text).context("parsing auth message")?;
        match value["type"].as_str() {
            Some("auth_required") => {
                let auth = json!({"type": "auth", "access_token": token});
                socket.send(Message::text(auth.to_string())).await?;
            }
            Some("auth_ok") => return Ok(()),
            Some("auth_invalid") => bail!("authentication failed: {}", value["message"]),
            _ => {}
        }
    }
}
