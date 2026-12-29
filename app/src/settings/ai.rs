use std::net::IpAddr;

use laravel::axum::http::Uri;
use laravel::lang;
use serde::{Deserialize, Serialize};

/// Who runs the model that answers the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AiProvider {
    Anthropic,
    OpenAi,
    Gemini,
    /// A server that speaks OpenAI's protocol, such as Ollama. It is at the [`AiAddress`].
    Compatible,
}

/// The name of a model, as its provider writes it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct AiModel(String);

impl AiModel {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for AiModel {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        let is_name = (1..=200).contains(&text.len()) && text.chars().all(|c| c.is_ascii_graphic());

        if is_name {
            Ok(Self(text))
        } else {
            Err(lang::get!("give the name of a model, without spaces"))
        }
    }
}

/// Where a server with OpenAI's protocol answers, such as `http://ollama:11434/v1`.
///
/// Without encryption only inside the institute's own network, because titles of private datasets and the key go there.
/// It holds no password, because pages name the server.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct AiAddress(String);

impl AiAddress {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The name of the server, for people.
    pub fn host(&self) -> String {
        self.0
            .parse::<Uri>()
            .ok()
            .and_then(|uri| uri.host().map(str::to_owned))
            .unwrap_or_default()
    }
}

impl TryFrom<String> for AiAddress {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        let uri: Option<Uri> = text.parse().ok();
        let fits = uri.is_some_and(|uri| {
            let host = uri.host().unwrap_or_default();
            let is_plain = uri.query().is_none() && !uri.authority().is_some_and(|part| part.as_str().contains('@'));

            is_plain
                && match uri.scheme_str() {
                    Some("https") => !host.is_empty(),
                    Some("http") => is_near(host),
                    _ => false,
                }
        });

        if fits {
            Ok(Self(text))
        } else {
            Err(lang::get!(
                "give the address in full, without a password, and starting with https:// unless the server is in your own network"
            ))
        }
    }
}

/// Whether only the institute's own network leads to this host: a private address, or a name that means nothing outside.
fn is_near(host: &str) -> bool {
    match host.trim_matches(['[', ']']).parse() {
        Ok(IpAddr::V4(ip)) => ip.is_loopback() || ip.is_private(),
        Ok(IpAddr::V6(ip)) => ip.is_loopback() || ip.is_unique_local(),
        // `internal` is reserved for private networks. A public name always has a dot.
        Err(_) => !host.is_empty() && (!host.contains('.') || host.ends_with(".internal")),
    }
}

#[cfg(test)]
mod tests {
    use super::{AiAddress, AiModel};

    #[test]
    fn an_address_without_encryption_has_to_be_near() {
        for near in [
            "https://ai.example.org/v1",
            "http://localhost:11434/v1",
            "http://127.0.0.1:11434/v1",
            "http://[::1]:11434/v1",
            "http://ollama:11434/v1",
            "http://192.168.1.7/v1",
            "http://host.docker.internal:11434/v1",
        ] {
            assert!(AiAddress::try_from(near.to_owned()).is_ok(), "{near}");
        }
        for refused in [
            "",
            "ollama",
            "ftp://ollama/v1",
            "http://ai.example.org/v1",
            "http://8.8.8.8/v1",
            "https://user:password@ai.example.org/v1",
            "https://ai.example.org/v1?key=secret",
        ] {
            assert!(AiAddress::try_from(refused.to_owned()).is_err(), "{refused}");
        }
    }

    #[test]
    fn a_model_has_a_name_without_spaces() {
        assert!(AiModel::try_from("qwen3:8b".to_owned()).is_ok());
        for refused in ["", " ", "two words", "line\nbreak"] {
            assert!(AiModel::try_from(refused.to_owned()).is_err(), "{refused}");
        }
    }
}
