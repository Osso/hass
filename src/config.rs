use anyhow::{Result, bail};

pub struct Config {
    pub url: String,
    pub token: String,
}

impl Config {
    /// Load from HASS_URL / HASS_TOKEN env vars, falling back to
    /// ~/.config/hass/config.toml ([server] url/token keys).
    pub fn load() -> Result<Self> {
        let file = read_config_file();
        let url = std::env::var("HASS_URL")
            .ok()
            .or_else(|| file.as_ref().and_then(|f| f.0.clone()));
        let token = std::env::var("HASS_TOKEN")
            .ok()
            .or_else(|| file.as_ref().and_then(|f| f.1.clone()));

        let (Some(url), Some(token)) = (url, token) else {
            bail!(
                "missing Home Assistant credentials: set HASS_URL and HASS_TOKEN, \
                 or create ~/.config/hass/config.toml with url/token keys"
            );
        };
        Ok(Self {
            url: url.trim_end_matches('/').to_string(),
            token,
        })
    }

    pub fn ws_url(&self) -> String {
        let ws_base = self
            .url
            .replacen("https://", "wss://", 1)
            .replacen("http://", "ws://", 1);
        format!("{ws_base}/api/websocket")
    }
}

fn read_config_file() -> Option<(Option<String>, Option<String>)> {
    let home = std::env::var("HOME").ok()?;
    let path = format!("{home}/.config/hass/config.toml");
    let text = std::fs::read_to_string(path).ok()?;
    Some(parse_config(&text))
}

/// Minimal key = "value" parser; avoids a toml dependency for two keys.
fn parse_config(text: &str) -> (Option<String>, Option<String>) {
    let mut url = None;
    let mut token = None;
    for line in text.lines() {
        let line = line.trim();
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim().trim_matches('"').to_string();
        match key.trim() {
            "url" => url = Some(value),
            "token" => token = Some(value),
            _ => {}
        }
    }
    (url, token)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_url_and_token() {
        let text = "[server]\nurl = \"http://ha.local:8123\"\ntoken = \"abc\"\n";
        let (url, token) = parse_config(text);
        assert_eq!(url.as_deref(), Some("http://ha.local:8123"));
        assert_eq!(token.as_deref(), Some("abc"));
    }

    #[test]
    fn ignores_unrelated_keys() {
        let (url, token) = parse_config("foo = 1\nbar = \"x\"\n");
        assert_eq!(url, None);
        assert_eq!(token, None);
    }
}
