//! Sends datasets for a review and decides, as the pages do.

use app::models::{AgreedAccess, Dataset, DatasetVersion, Group, Project, ProjectAccess, Review, User};
use app::services::reviews;
use app::settings::{self, Reviewers};
use laravel::feature;
use laravel::model::update;
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use laravel::time::Timestamp;
use serde_json::Value;

use super::raster::{elevation, raster_version};
use super::{dataset_of, group_of, project_of, user};

/// A dataset with a released file, its owner, and someone in the group that reviews.
pub struct Case {
    pub app: Application,
    pub owner: User,
    pub reviewer: User,
    pub group: Group,
    pub dataset: Dataset,
    pub version: DatasetVersion,
}

impl Case {
    pub async fn new(app: Application) -> laravel::Result<Self> {
        let (owner, reviewer) = (user().await?, user().await?);
        let group = group_of(&[&reviewer]).await?;
        review_by(&group.name).await?;
        let dataset = dataset_of(&owner).await?;
        let version = readable(&app, &dataset).await?;

        Ok(Self {
            app,
            owner,
            reviewer,
            group,
            dataset,
            version,
        })
    }

    pub async fn now(&self) -> laravel::Result<Dataset> {
        Dataset::find_or_fail(self.dataset.id).await
    }

    /// What the page sends on which the owner chooses who sees the dataset.
    pub fn set(&self, mut wish: Value) -> TestRequest {
        if wish.get("project").is_none() {
            wish["project"] = Value::Null;
        }
        if wish.get("versions").is_none() {
            wish["versions"] = json!([self.version.id]);
        }
        wish["confirmed"] = json!(true);
        self.app
            .patch(format!("/datasets/{}/project", self.dataset.id))
            .json(wish)
            .acting_as(&self.owner)
    }

    pub async fn send(&self, mut wish: Value) -> laravel::Result<Review> {
        wish["review"] = json!(true);
        self.set(wish).await.assert_valid(&[]);
        waiting().await
    }

    pub async fn publish(&self) -> laravel::Result<()> {
        let review = self.send(json!({ "agreed_access": "public" })).await?;
        self.approve(&review).await?.assert_valid(&[]);
        assert!(self.is_seen_by(None).await);

        Ok(())
    }

    pub fn release(&self, version: &DatasetVersion, person: &User, form: Value) -> TestRequest {
        self.app
            .post(format!("/versions/{}/release", version.id))
            .json(form)
            .acting_as(person)
    }

    pub fn decide(&self, review: &Review, person: &User, form: Value) -> TestRequest {
        self.app
            .post(format!("/reviews/{}/decision", review.id))
            .json(form)
            .acting_as(person)
    }

    pub async fn approve(&self, review: &Review) -> laravel::Result<TestResponse> {
        let seen = reviews::seen(review, &self.now().await?).await?;

        Ok(self
            .decide(review, &self.reviewer, json!({ "approved": true, "seen": seen }))
            .await)
    }

    pub async fn is_seen_by(&self, person: Option<&User>) -> bool {
        let page = self.app.get(format!("/datasets/{}", self.dataset.id));
        let page = match person {
            Some(person) => page.acting_as(person).await,
            None => page.await,
        };

        page.status() == 200
    }

    pub async fn downloads(&self, version: &DatasetVersion, person: &User) -> bool {
        let file = self.app.get(format!("/versions/{}/download", version.id));
        file.acting_as(person).await.status() == 200
    }

    /// Puts the dataset into a project of its owner.
    pub async fn in_project(&self, access: ProjectAccess, agreed: Option<AgreedAccess>) -> laravel::Result<Project> {
        let project = project_of(&self.owner, access).await?;
        let mut dataset = self.now().await?;
        update!(dataset {
            project_id: project.id,
            agreed_access: agreed,
        })
        .await?;

        Ok(project)
    }

    pub fn open_project(&self, project: &Project) -> TestRequest {
        self.app
            .patch(format!("/projects/{}", project.id))
            .json(json!({ "access": "public" }))
            .acting_as(&self.owner)
    }
}

pub async fn review_by(group: &str) -> laravel::Result<()> {
    let reviewers = Reviewers::try_from(group.to_owned()).map_err(laravel::Error::msg)?;
    feature::activate_with(settings::reviewers, reviewers).await
}

pub async fn readable(app: &Application, dataset: &Dataset) -> laravel::Result<DatasetVersion> {
    let (_dir, file) = elevation();
    raster_version(app, dataset, &file).await
}

/// A corrected file that waits for its release.
pub async fn corrected(app: &Application, dataset: &Dataset) -> laravel::Result<DatasetVersion> {
    let mut version = readable(app, dataset).await?;
    update!(version {
        released_at: None::<Timestamp>
    })
    .await?;

    Ok(version)
}

pub async fn waiting() -> laravel::Result<Review> {
    let mut all = Review::query().filter(Review::waiting()).get().await?;
    assert_eq!(all.len(), 1);

    Ok(all.remove(0))
}

pub async fn is_released(version: &DatasetVersion) -> laravel::Result<bool> {
    Ok(DatasetVersion::find_or_fail(version.id).await?.released_at.is_some())
}
