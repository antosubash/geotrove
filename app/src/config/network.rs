use laravel::config::Section;

#[derive(Clone, Section)]
pub struct Network {
    /// The addresses or networks of the web servers in front of the app, or `*` for whichever one calls it.
    #[env("TRUSTED_PROXIES", separator = ",", default = "")]
    pub trusted_proxies: Vec<String>,
}
