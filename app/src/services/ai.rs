//! The language model that the institute has chosen, if it has chosen one. Everything that the app asks a model goes
//! through here.

use std::time::Duration;

use laravel::ai::{Agent, InvalidOutput, ProviderError, ProviderTarget};
use laravel::config::ai::{Anthropic, Gemini, OpenAi, OpenAiCompatible};
use laravel::feature;
use laravel::rate_limit::{self, Limit};

use crate::models::User;
use crate::settings::{self, AI_REQUESTS_PER_DAY, AiAddress, AiModel, AiProvider, Secret};

/// How long a person waits for an answer.
pub const LONGEST_WAIT: Duration = Duration::from_secs(60);

/// Enough for the longest answer that is asked for, and for what a model writes to itself before it.
const MOST_TOKENS: u32 = 8000;

/// Where questions go.
pub struct Service {
    server: Server,
    model: Option<AiModel>,
    key: Option<Secret>,
    is_in_house: bool,
}

enum Server {
    Anthropic,
    OpenAi,
    Gemini,
    Compatible(AiAddress),
}

/// Why there is no answer. The reason is only in the log of the server, because it can quote what was sent.
#[derive(Debug, thiserror::Error)]
#[error("the AI provider gave no usable answer")]
pub struct NoAnswer;

impl Service {
    /// The service as it is set at this moment. Nothing while a setting is missing without which it cannot work.
    pub async fn current() -> laravel::Result<Option<Self>> {
        let Some(provider) = feature::value(settings::ai_provider).await? else {
            return Ok(None);
        };
        let address = feature::value(settings::ai_address).await?;
        let model = feature::value(settings::ai_model).await?;
        let key = feature::value(settings::ai_key).await?;
        // After the provider and the address: `settings::store` first turns this off when they change.
        let is_own = feature::active(settings::ai_in_house).await?;

        let server = match (provider, address) {
            (AiProvider::Compatible, Some(address)) if model.is_some() => Server::Compatible(address),
            (AiProvider::Compatible, _) => return Ok(None),
            // These three answer nobody without a key.
            _ if key.is_none() => return Ok(None),
            (AiProvider::Anthropic, _) => Server::Anthropic,
            (AiProvider::OpenAi, _) => Server::OpenAi,
            (AiProvider::Gemini, _) => Server::Gemini,
        };

        Ok(Some(Self {
            is_in_house: is_own && matches!(server, Server::Compatible(_)),
            server,
            model,
            key,
        }))
    }

    /// Whether the server belongs to the institute, so that nothing leaves it.
    pub fn is_in_house(&self) -> bool {
        self.is_in_house
    }

    /// Who gets what is sent, for people.
    pub fn name(&self) -> String {
        match &self.server {
            Server::Anthropic => "Anthropic".to_owned(),
            Server::OpenAi => "OpenAI".to_owned(),
            Server::Gemini => "Google".to_owned(),
            Server::Compatible(address) => address.host(),
        }
    }

    /// Asks once, and once more if the answer has the wrong form. Both together may take as long as `limit`.
    pub async fn ask<A: Agent>(&self, agent: A, prompt: String, limit: Duration) -> Result<A::Output, NoAnswer> {
        let asked = async {
            let mut pending = agent
                .prompt(prompt)
                .provider(self.target()?)
                .max_tokens(MOST_TOKENS)
                .max_steps(2)
                .timeout(limit);
            if let Some(model) = &self.model {
                pending = pending.model(model.as_str());
            }

            Ok::<_, laravel::Error>(pending.await?.output)
        };

        // The limit of Laravel is only checked between two requests, and by the one that runs.
        match tokio::time::timeout(limit, asked).await {
            Ok(Ok(output)) => Ok(output),
            Ok(Err(error)) => {
                let status = error.downcast_ref::<ProviderError>().and_then(|error| error.status);
                let reason = if error.is::<InvalidOutput>() {
                    "the answer had the wrong form"
                } else {
                    "the request failed"
                };
                // Not the error itself: some providers quote the request.
                tracing::warn!(provider = self.name(), status, reason, "no answer from the AI provider");
                Err(NoAnswer)
            }
            Err(_) => {
                tracing::warn!(
                    provider = self.name(),
                    reason = "it took too long",
                    "no answer from the AI provider"
                );
                Err(NoAnswer)
            }
        }
    }

    fn target(&self) -> laravel::Result<ProviderTarget> {
        let key = self.key.as_ref().map(Secret::reveal).transpose()?.unwrap_or_default();

        Ok(match &self.server {
            Server::Anthropic => Anthropic::with_api_key(key).into(),
            Server::OpenAi => OpenAi::with_api_key(key).into(),
            Server::Gemini => Gemini::with_api_key(key).into(),
            Server::Compatible(address) => OpenAiCompatible::new(address.as_str()).api_key(key).into(),
        })
    }
}

/// Counts one request of this person. Says no once they have caused too many lately.
pub async fn may_ask(person: &User) -> laravel::Result<bool> {
    let limit = feature::value(settings::ai_requests_per_day)
        .await?
        .unwrap_or(AI_REQUESTS_PER_DAY);
    let asked = rate_limit::attempt(&format!("ai:{}", person.id), Limit::per_day(limit.get())).await?;

    Ok(asked.is_ok())
}
