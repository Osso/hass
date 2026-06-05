mod config;
mod rest;
mod ws;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use serde_json::{Value, json};

use config::Config;
use rest::Client;

#[derive(Parser)]
#[command(name = "hass", about = "Home Assistant CLI", version)]
struct Cli {
    /// Output raw JSON instead of a table
    #[arg(long, global = true)]
    json: bool,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// List entity states, optionally filtered by domain or substring
    States {
        /// Filter: a domain (`light`) or entity_id substring (`kitchen`)
        filter: Option<String>,
    },
    /// Show the full state of one entity
    Get { entity_id: String },
    /// Call a service, e.g. `hass call light.turn_on -e light.kitchen`
    Call {
        /// Service in domain.service form
        service: String,
        /// Target entity_id
        #[arg(short, long)]
        entity: Option<String>,
        /// Extra service data as JSON, e.g. '{"brightness": 128}'
        #[arg(short, long)]
        data: Option<String>,
    },
    /// List available services, optionally filtered by domain
    Services { domain: Option<String> },
    /// Render a Jinja2 template on the server
    Template { template: String },
    /// Stream events as JSON lines (default: all events)
    Watch {
        /// Event type, e.g. state_changed
        event_type: Option<String>,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let config = Config::load()?;

    match cli.command {
        Command::Watch { event_type } => ws::watch(&config, event_type.as_deref()).await,
        command => run_rest(&config, command, cli.json).await,
    }
}

async fn run_rest(config: &Config, command: Command, raw_json: bool) -> Result<()> {
    let client = Client::new(config)?;
    match command {
        Command::States { filter } => {
            let states = client.get("states").await?;
            let filtered = filter_states(&states, filter.as_deref());
            print_list(&filtered, raw_json, print_states_table)?;
        }
        Command::Get { entity_id } => {
            let state = client.get(&format!("states/{entity_id}")).await?;
            println!("{}", serde_json::to_string_pretty(&state)?);
        }
        Command::Call {
            service,
            entity,
            data,
        } => {
            let result =
                call_service(&client, &service, entity.as_deref(), data.as_deref()).await?;
            println!("{}", serde_json::to_string_pretty(&result)?);
        }
        Command::Services { domain } => {
            let services = client.get("services").await?;
            let filtered = filter_services(&services, domain.as_deref());
            print_list(&filtered, raw_json, print_services)?;
        }
        Command::Template { template } => {
            let body = json!({"template": template});
            let result = client.post("template", body).await?;
            match result.as_str() {
                Some(text) => println!("{text}"),
                None => println!("{result}"),
            }
        }
        Command::Watch { .. } => unreachable!("handled in main"),
    }
    Ok(())
}

fn print_list(items: &[Value], raw_json: bool, print_table: fn(&[Value])) -> Result<()> {
    if raw_json {
        println!("{}", serde_json::to_string_pretty(items)?);
    } else {
        print_table(items);
    }
    Ok(())
}

async fn call_service(
    client: &Client,
    service: &str,
    entity: Option<&str>,
    data: Option<&str>,
) -> Result<Value> {
    let Some((domain, name)) = service.split_once('.') else {
        bail!("service must be in domain.service form, e.g. light.turn_on");
    };
    let mut body = match data {
        Some(data) => serde_json::from_str(data).context("parsing --data as JSON")?,
        None => json!({}),
    };
    if let Some(entity) = entity {
        body["entity_id"] = json!(entity);
    }
    client
        .post(&format!("services/{domain}/{name}"), body)
        .await
}

fn filter_states(states: &Value, filter: Option<&str>) -> Vec<Value> {
    let Some(list) = states.as_array() else {
        return Vec::new();
    };
    list.iter()
        .filter(|state| {
            let entity_id = state["entity_id"].as_str().unwrap_or("");
            match filter {
                Some(filter) => {
                    entity_id.starts_with(&format!("{filter}.")) || entity_id.contains(filter)
                }
                None => true,
            }
        })
        .cloned()
        .collect()
}

fn print_states_table(states: &[Value]) {
    let width = states
        .iter()
        .filter_map(|s| s["entity_id"].as_str().map(str::len))
        .max()
        .unwrap_or(0);
    for state in states {
        let entity_id = state["entity_id"].as_str().unwrap_or("?");
        let value = state["state"].as_str().unwrap_or("?");
        let name = state["attributes"]["friendly_name"].as_str().unwrap_or("");
        println!("{entity_id:width$}  {value:12}  {name}");
    }
}

fn filter_services(services: &Value, domain: Option<&str>) -> Vec<Value> {
    let Some(list) = services.as_array() else {
        return Vec::new();
    };
    list.iter()
        .filter(|entry| match domain {
            Some(domain) => entry["domain"].as_str() == Some(domain),
            None => true,
        })
        .cloned()
        .collect()
}

fn print_services(services: &[Value]) {
    for entry in services {
        let domain = entry["domain"].as_str().unwrap_or("?");
        let Some(map) = entry["services"].as_object() else {
            continue;
        };
        for (name, spec) in map {
            let description = spec["description"].as_str().unwrap_or("");
            println!("{domain}.{name}  {description}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_states() -> Value {
        json!([
            {"entity_id": "light.kitchen", "state": "on", "attributes": {"friendly_name": "Kitchen"}},
            {"entity_id": "light.bedroom", "state": "off", "attributes": {}},
            {"entity_id": "sensor.kitchen_temp", "state": "21.5", "attributes": {}},
        ])
    }

    #[test]
    fn filter_by_domain() {
        let result = filter_states(&sample_states(), Some("light"));
        assert_eq!(result.len(), 2);
    }

    #[test]
    fn filter_by_substring() {
        let result = filter_states(&sample_states(), Some("kitchen"));
        assert_eq!(result.len(), 2);
        assert_eq!(result[0]["entity_id"], "light.kitchen");
    }

    #[test]
    fn no_filter_returns_all() {
        assert_eq!(filter_states(&sample_states(), None).len(), 3);
    }

    #[test]
    fn filter_services_by_domain() {
        let services = json!([
            {"domain": "light", "services": {"turn_on": {}}},
            {"domain": "switch", "services": {"toggle": {}}},
        ]);
        let result = filter_services(&services, Some("light"));
        assert_eq!(result.len(), 1);
        assert_eq!(result[0]["domain"], "light");
    }
}
