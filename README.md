# hass

Home Assistant CLI — REST + WebSocket.

## Setup

Env vars or `~/.config/hass/config.toml`:

```toml
url = "http://homeassistant.local:8123"
token = "<long-lived access token>"
```

Token: HA profile → Security → Long-lived access tokens.

## Usage

```bash
hass states              # all entity states
hass states light        # filter by domain or substring
hass get light.kitchen   # full state JSON for one entity
hass call light.turn_on -e light.kitchen -d '{"brightness": 128}'
hass services light      # list services for a domain
hass template '{{ states("sensor.outdoor_temp") }}'
hass watch state_changed # stream events as JSON lines (websocket)
```

`--json` switches table output to raw JSON.
