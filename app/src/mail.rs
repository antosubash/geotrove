use laravel::lang;
use laravel::mail::Mailable;
use serde::Serialize;

use crate::models::User;
use crate::models::Verdict;

/// Someone whom an email or a page names with their address, so that people can check it.
#[derive(Clone, Debug, Serialize)]
pub struct Contact {
    pub name: String,
    pub email: String,
}

impl From<&User> for Contact {
    fn from(user: &User) -> Self {
        Self {
            name: user.name.clone(),
            email: user.email.clone(),
        }
    }
}

/// Tells an administrator that something broke, or that it is over. Names no dataset and no file.
#[derive(Mailable)]
#[mail(subject = "{app}: {subject}")]
pub struct WarningEmail {
    pub app: String,
    pub subject: String,
    pub message: String,
    pub url: String,
}

/// Tells the owner of data that their project is gone, and that nobody sees it through the project any more.
/// One email covers datasets and collections of photos, so it names neither.
#[derive(Mailable)]
#[mail(subject = "Your data is held back")]
pub struct HeldBackEmail {
    pub app: String,
    pub titles: Vec<String>,
    pub url: String,
}

/// Says nothing about the dataset, because an address can be mistyped.
#[derive(Mailable)]
#[mail(subject = "You are invited to {app}")]
pub struct InvitationEmail {
    pub app: String,
    /// Nobody, if the invitation was made on the server.
    pub inviter: Option<Contact>,
    /// What the inviter wrote, if this answers a request.
    pub lines: Vec<String>,
    /// Holds the secret, so it goes nowhere but into this email.
    pub url: String,
    pub days: i64,
}

/// Goes to the address that an account is to get. It names nobody, because an address can be mistyped.
#[derive(Mailable)]
#[mail(subject = "Confirm your new email address for {app}")]
pub struct ConfirmNewAddressEmail {
    pub app: String,
    pub url: String,
    pub minutes: i64,
}

/// Goes to the address that the account has now, so that its owner can stop someone else.
#[derive(Mailable)]
#[mail(subject = "Your email address for {app} is about to change")]
pub struct AddressChangeEmail {
    pub app: String,
    pub new_email: String,
}

/// Tells the old owner that an administrator gave their dataset to someone else. They cannot open its log any more, so this
/// is the only record that they get.
#[derive(Mailable)]
#[mail(subject = Self::subject)]
pub struct DatasetMovedEmail {
    pub app: String,
    /// A collection of photos is not called a dataset.
    pub of_collection: bool,
    pub title: String,
    pub admin: Contact,
    pub owner: Contact,
}

impl DatasetMovedEmail {
    fn subject(&self) -> String {
        if self.of_collection {
            lang::get!("Your collection has a new owner")
        } else {
            lang::get!("Your dataset has a new owner")
        }
    }
}

#[derive(Mailable)]
#[mail(subject = "An administrator opened your dataset")]
pub struct DatasetOpenedEmail {
    pub app: String,
    pub title: String,
    pub admin: Contact,
    pub reason: String,
    /// The access log.
    pub url: String,
}

#[derive(Mailable)]
#[mail(subject = Self::subject)]
pub struct DatasetReceivedEmail {
    pub app: String,
    /// A collection of photos is not called a dataset.
    pub of_collection: bool,
    pub title: String,
    pub admin: Contact,
    /// The old owner had set a day on which it becomes public.
    pub date_ended: bool,
    /// The old owner had agreed to more than the project allows.
    pub narrowed: bool,
    pub was_on_request: bool,
    pub url: String,
}

impl DatasetReceivedEmail {
    fn subject(&self) -> String {
        if self.of_collection {
            lang::get!("You own a collection now")
        } else {
            lang::get!("You own a dataset now")
        }
    }
}

/// Tells someone that a dataset is shared with their account. `services::notices` checks that they may know its title.
#[derive(Mailable)]
#[mail(subject = Self::subject)]
pub struct DatasetSharedEmail {
    pub app: String,
    /// A collection of photos is not called a dataset.
    pub of_collection: bool,
    pub owner: Contact,
    pub title: String,
    /// What they may do with it, as a word: see or edit.
    pub allows: &'static str,
    pub url: String,
    pub account_url: String,
}

impl DatasetSharedEmail {
    fn subject(&self) -> String {
        if self.of_collection {
            lang::get!("A collection is shared with you")
        } else {
            lang::get!("A dataset is shared with you")
        }
    }
}

/// Tells the owner of a dataset that someone asks for access to it. The reason stays on the page.
#[derive(Mailable)]
#[mail(subject = "Someone asks for access to your data")]
pub struct AccessRequestedEmail {
    pub app: String,
    /// A collection of photos is not called a dataset.
    pub of_collection: bool,
    pub person: Contact,
    /// They have no account, so nobody has confirmed the address.
    pub is_guest: bool,
    pub title: String,
    pub url: String,
    pub account_url: String,
}

/// Tells someone what the owner of a dataset has answered.
#[derive(Mailable)]
#[mail(subject = "Your request for access was answered")]
pub struct AccessAnsweredEmail {
    pub app: String,
    pub granted: bool,
    /// Not once they cannot find the dataset any more.
    pub title: Option<String>,
    /// What the owner wrote.
    pub lines: Vec<String>,
    /// Nothing for someone without an account, who has no page with the answer.
    pub url: Option<String>,
    pub account_url: Option<String>,
}

/// Tells the owner of a dataset that a file in it was converted.
#[derive(Mailable)]
#[mail(subject = Self::subject)]
pub struct FileReadyEmail {
    pub app: String,
    /// A collection of photos is not called a dataset.
    pub of_collection: bool,
    pub file: String,
    pub title: String,
    pub waits_for_release: bool,
    pub url: String,
    pub account_url: String,
}

impl FileReadyEmail {
    fn subject(&self) -> String {
        if self.of_collection {
            lang::get!("A file in your collection is ready")
        } else {
            lang::get!("A file in your dataset is ready")
        }
    }
}

/// Tells the owner of a dataset that a file in it could not be imported or converted.
#[derive(Mailable)]
#[mail(subject = Self::subject)]
pub struct FileFailedEmail {
    pub app: String,
    /// A collection of photos is not called a dataset.
    pub of_collection: bool,
    pub file: String,
    pub title: String,
    pub is_import: bool,
    /// Nothing if the server is to blame.
    pub reason: Option<String>,
    pub url: String,
    pub account_url: String,
}

impl FileFailedEmail {
    fn subject(&self) -> String {
        if self.of_collection {
            lang::get!("A file in your collection could not be used")
        } else {
            lang::get!("A file in your dataset could not be used")
        }
    }
}

/// Tells the owner of a collection that originals of its photos are about to be deleted, while they can still keep them.
#[derive(Mailable)]
#[mail(subject = "Originals of your photos will be deleted")]
pub struct OriginalsEndEmail {
    pub app: String,
    pub title: String,
    pub photos: u64,
    pub kept_days: i64,
    /// The first day on which some go.
    pub from: String,
    /// Where they can be kept.
    pub url: String,
}

/// What someone who sees a dataset writes to its owner. Replies go to the writer, so that the platform never has to
/// tell them the owner's address.
#[derive(Mailable)]
#[mail(subject = "{app}: a message about {title}")]
pub struct ContactEmail {
    pub app: String,
    /// A collection of photos is not called a dataset.
    pub of_collection: bool,
    pub title: String,
    pub name: String,
    #[mail(reply_to)]
    pub reply_to: String,
    /// The message, line by line, because a mail shows no line breaks of its own.
    pub lines: Vec<String>,
    pub url: String,
}

/// Tells someone who checks a collection that one of its photos is hidden until somebody decides about a report.
#[derive(Mailable)]
#[mail(subject = "A photo that you check was reported")]
pub struct PhotoReportedEmail {
    pub app: String,
    pub title: String,
    pub url: String,
    pub account_url: String,
}

/// Tells someone without an account what became of their report. Without the photo, which may be hidden by now.
#[derive(Mailable)]
#[mail(subject = "Your report about a photo")]
pub struct ReportOutcomeEmail {
    /// Only while everyone can see the collection.
    pub title: Option<String>,
    pub verdict: Verdict,
}

/// Tells someone who checks collections that reports have come in, at most once a day.
#[derive(Mailable)]
#[mail(subject = "New reports about photos")]
pub struct ReportsWaitEmail {
    pub app: String,
    pub waiting: u64,
    pub url: String,
    pub account_url: String,
}

/// A text line by line, because an email shows no line breaks of its own.
pub fn lines_of(text: Option<&str>) -> Vec<String> {
    text.iter().flat_map(|text| text.lines()).map(str::to_owned).collect()
}
