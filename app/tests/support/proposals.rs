use app::models::{Dataset, User};
use app::services::tokens::{self, Holder};
use laravel::auth::NewAccessToken;
use laravel::model::update;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::Value;

use super::mcp::call;
use super::{dataset_of, user};

/// Ada with a dataset that assistants may read, her assistant, and Grace, who has an account.
pub struct Scene {
    pub app: Application,
    pub ada: User,
    pub grace: User,
    pub dataset: Dataset,
    pub token: NewAccessToken,
}

impl Scene {
    pub async fn new(app: Application) -> laravel::Result<Self> {
        let (ada, grace) = (user().await?, user().await?);
        let mut dataset = dataset_of(&ada).await?;
        update!(dataset {
            open_to_assistants: true
        })
        .await?;
        let token = tokens::issue(&ada, "Research helper", Holder::Assistant, true, 30).await?;

        Ok(Self {
            app,
            ada,
            grace,
            dataset,
            token,
        })
    }

    pub async fn call(&self, tool: &str, mut arguments: Value) -> Value {
        if !["check_proposal", "release_version"].contains(&tool) {
            arguments["dataset_id"] = json!(self.dataset.id);
        }
        call(&self.app, self.token.plain_text(), tool, arguments).await
    }

    /// Proposes something and gives the address of its page.
    pub async fn propose(&self, tool: &str, arguments: Value) -> String {
        let made = self.call(tool, arguments).await;
        assert_eq!(made["structuredContent"]["state"], "waiting", "{made}");
        let made = &made["structuredContent"];
        assert!(
            made["next"]
                .as_str()
                .expect("a text")
                .contains("Nothing has changed yet")
        );
        let id = made["proposal_id"].as_str().expect("an id");
        assert!(
            made["page"]
                .as_str()
                .expect("a link")
                .ends_with(&format!("/proposals/{id}"))
        );
        format!("/proposals/{id}")
    }

    pub async fn share(&self, email: &str) -> String {
        self.propose("share_dataset", json!({ "email": email })).await
    }

    pub async fn page(&self, url: &str) -> Value {
        let page = self.app.get(url).acting_as(&self.ada).await;
        json!(page.assert_ok().assert_inertia().page().props)
    }

    pub async fn confirm(&self, url: &str, seen: &Value) -> TestResponse {
        self.answer(url, json!({ "seen": seen })).await
    }

    pub async fn answer(&self, url: &str, answer: Value) -> TestResponse {
        self.app
            .post(format!("{url}/confirm"))
            .acting_as(&self.ada)
            .json(answer)
            .await
    }

    /// Whether Grace can open the dataset.
    pub async fn grace_sees_it(&self) -> bool {
        let page = self.app.get(format!("/datasets/{}", self.dataset.id));
        page.acting_as(&self.grace).await.status() == 200
    }

    pub async fn state(&self, url: &str) -> Value {
        let id = url.rsplit('/').next().expect("an id");
        let state = self.call("check_proposal", json!({ "proposal_id": id })).await;
        state["structuredContent"]["state"].clone()
    }
}
