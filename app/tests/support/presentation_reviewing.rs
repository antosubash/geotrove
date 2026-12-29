//! Sends maps, stories and dashboards for a review and decides, as the pages do.

use app::models::{AgreedAccess, Dataset, Group, Presentation, PresentationKind, Project, ProjectAccess, Review, User};
use laravel::model::update;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::Value;

use super::presentations::{draft_by, now, save};
use super::reviewing::{review_by, waiting};
use super::{group_of, project_of, user};

/// A story of someone who has a public project, and someone else in the group that reviews.
pub struct Case {
    pub app: Application,
    pub author: User,
    pub reviewer: User,
    pub group: Group,
    pub project: Project,
    pub made: Presentation,
}

impl Case {
    pub async fn new(app: Application, kind: PresentationKind, content: &Value) -> laravel::Result<Self> {
        let (author, reviewer) = (user().await?, user().await?);
        let group = group_of(&[&reviewer]).await?;
        review_by(&group.name).await?;

        Ok(Self {
            app,
            project: project_of(&author, ProjectAccess::Public).await?,
            made: draft_by(&author, kind, content).await?,
            author,
            reviewer,
            group,
        })
    }

    pub async fn story(app: Application) -> laravel::Result<Self> {
        Self::new(app, PresentationKind::Story, &story("Rain")).await
    }

    pub async fn publish_with(&self, project: &Project, more: Value) -> laravel::Result<TestResponse> {
        let revision = now(&self.made).await?.revision;
        let mut form = json!({ "project": project.id, "revision": revision, "confirmed": true });
        for (name, value) in more.as_object().expect("fields") {
            form[name] = value.clone();
        }

        Ok(self
            .app
            .post(format!("/presentations/{}/publish", self.made.id))
            .json(form)
            .acting_as(&self.author)
            .await)
    }

    pub async fn send(&self) -> laravel::Result<Review> {
        let answer = self.publish_with(&self.project, json!({ "review": true })).await?;
        answer.assert_valid(&[]);
        waiting().await
    }

    pub async fn save(&self, content: &Value) -> laravel::Result<()> {
        let revision = now(&self.made).await?.revision;
        save(&self.app, &self.made, &self.author, revision, content)
            .await
            .assert_ok();

        Ok(())
    }

    pub async fn page(&self, review: &Review, person: &User) -> TestResponse {
        self.app.get(format!("/reviews/{}", review.id)).acting_as(person).await
    }

    pub async fn decide(&self, review: &Review, person: &User, form: Value) -> TestResponse {
        self.app
            .post(format!("/reviews/{}/decision", review.id))
            .json(form)
            .acting_as(person)
            .await
    }

    /// Looks at the page and approves what it shows.
    pub async fn approve(&self, review: &Review) -> TestResponse {
        let page = self.page(review, &self.reviewer).await;
        let seen = page.assert_ok().assert_inertia().prop("review.seen").cloned();
        self.decide(review, &self.reviewer, json!({ "approved": true, "seen": seen }))
            .await
    }

    pub async fn publish_approved(&self) -> laravel::Result<()> {
        let review = self.send().await?;
        self.approve(&review).await.assert_valid(&[]);

        Ok(())
    }

    /// What this person gets of what is published, or nothing.
    pub async fn read_by(&self, person: Option<&User>) -> Option<Value> {
        let page = self.app.get(format!("/presentations/{}", self.made.id));
        let page = match person {
            Some(person) => page.acting_as(person).await,
            None => page.await,
        };
        if page.status() != 200 {
            return None;
        }

        page.assert_inertia().prop("content").cloned()
    }

    pub async fn title_for(&self, person: Option<&User>) -> Option<Value> {
        self.read_by(person).await.map(|content| content["title"].clone())
    }

    pub async fn is_waiting(&self) -> laravel::Result<bool> {
        Review::query().filter(Review::waiting()).exists().await
    }
}

pub fn story(title: &str) -> Value {
    json!({ "title": title, "sections": [{ "id": "words", "text": "It began in spring." }] })
}

pub async fn open_to_everyone(dataset: &Dataset) -> laravel::Result<()> {
    let mut dataset = Dataset::find_or_fail(dataset.id).await?;
    update!(dataset {
        agreed_access: Some(AgreedAccess::Public)
    })
    .await
}
