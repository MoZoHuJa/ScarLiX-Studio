//! Health-check an OpenAI-compatible endpoint and list its models.
//! Usage: cargo run --example ai_health -- http://127.0.0.1:8080/v1 [model]
//!
//! The model argument is optional: without it the check just lists
//! what the endpoint offers. With it, the output also reports
//! whether that model is listed.
use scarlix_core::{AiProviderConfig, AiProviderKind, OpenAiCompatibleProvider};

fn main() {
    let endpoint = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "http://127.0.0.1:8080/v1".into());
    let model = std::env::args().nth(2).unwrap_or_default();
    let config = AiProviderConfig {
        id: "cli-health".into(),
        kind: AiProviderKind::Local,
        endpoint,
        model,
        api_key_env: None,
        credential_account: None,
        timeout_secs: 15,
        max_response_bytes: 1_048_576,
    };
    let provider = match OpenAiCompatibleProvider::for_health_check(config) {
        Ok(provider) => provider,
        Err(e) => {
            eprintln!("invalid configuration: {e}");
            eprintln!("usage: cargo run --example ai_health -- http://127.0.0.1:8080/v1 [model]");
            std::process::exit(2);
        }
    };
    match provider.health() {
        Ok(health) => match serde_json::to_string_pretty(&health) {
            Ok(json) => println!("{json}"),
            Err(e) => {
                eprintln!("could not serialize health result: {e}");
                std::process::exit(1);
            }
        },
        Err(e) => {
            eprintln!("health check failed: {e}");
            std::process::exit(1);
        }
    }
}
