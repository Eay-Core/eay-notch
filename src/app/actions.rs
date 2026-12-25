//! Workflow runs on GitHub, while their tab is open, and signing in to see them.

use super::{Msg, Notch, Page, Tab};
use crate::core::actions::parse_repos;
use crate::platform::github::{self, Found, Login};
use crate::platform::system;
use std::time::{Duration, Instant};

pub const FIELD_TOKEN: u64 = 3;
pub const FIELD_REPOS: u64 = 4;

/// Between two looks. One look takes a request for each repository, and GitHub allows 5,000 an hour.
const PAUSE: Duration = Duration::from_secs(20);

#[derive(Clone, PartialEq, Eq, Hash)]
pub enum ActionsMsg {
    /// The number tells which look it was, see `Actions::look`.
    Found(u64, Result<Found, String>),
    Login(Login),
    /// Shows a page of GitHub.
    Open(String),
    /// Shows the settings of this tab.
    Settings,
    SaveToken,
    ForgetToken,
    /// How saving or forgetting the token went, and how the user is signed in now.
    Changed(Result<Login, String>),
    SaveRepos,
}

#[derive(Default)]
pub struct Actions {
    /// `None` until GitHub answered.
    pub found: Option<Found>,
    /// Why the last look failed.
    pub error: Option<String>,
    /// `None` until it is known.
    pub login: Option<Login>,
    /// What is typed in the settings.
    pub token: String,
    pub repos: String,
    /// The token is being checked.
    pub saving: bool,
    loading: bool,
    looked: Option<Instant>,
    /// Goes up when the login or the repositories change, so that older answers are dropped.
    look: u64,
}

impl Notch {
    pub(super) fn update_actions(&mut self, msg: ActionsMsg) {
        match msg {
            ActionsMsg::Found(look, _) if look != self.actions.look => {}
            ActionsMsg::Found(_, result) => {
                self.actions.loading = false;
                self.actions.looked = Some(Instant::now());
                self.actions.error = result.map(|found| self.actions.found = Some(found)).err();
            }
            ActionsMsg::Login(login) => self.actions.login = Some(login),
            ActionsMsg::Open(url) => self.run(move |_| match system::open_url(&url) {
                Ok(()) => Msg::Feedback("Opened in the browser".into()),
                Err(e) => Msg::Failed(e),
            }),
            ActionsMsg::Settings => {
                self.show_page(Page::GitHub);
                self.show_settings();
            }
            ActionsMsg::SaveToken if self.actions.saving || self.actions.token.trim().is_empty() => {}
            ActionsMsg::SaveToken => {
                self.actions.saving = true;
                let token = self.actions.token.clone();
                self.change_login(move || github::save(&token));
            }
            ActionsMsg::ForgetToken => self.change_login(github::forget),
            ActionsMsg::Changed(result) => {
                self.actions.saving = false;
                match result {
                    Ok(login) => {
                        self.actions.token.clear();
                        self.actions.login = Some(login);
                        self.feedback = Some(if login == Login::Out { "Signed out" } else { "Signed in to GitHub" }.into());
                        self.look_again();
                    }
                    Err(e) => self.error = Some(e),
                }
            }
            ActionsMsg::SaveRepos => match parse_repos(&self.actions.repos) {
                Ok(repos) => {
                    self.error = None;
                    self.feedback = Some("Repositories saved".into());
                    self.actions.repos = repos.join(", ");
                    self.prefs.repos = repos;
                    self.save_prefs();
                    self.look_again();
                }
                Err(e) => self.error = Some(e),
            },
        }
    }

    pub(super) fn type_actions(&mut self, field: u64, text: &str) {
        let target = if field == FIELD_TOKEN { &mut self.actions.token } else { &mut self.actions.repos };
        *target = text.into();
    }

    /// For the page in the settings: what is saved, and how the user is signed in.
    pub(super) fn load_login(&mut self) {
        self.actions.repos = self.prefs.repos.join(", ");
        self.run(|_| Msg::Actions(ActionsMsg::Login(github::login())));
    }

    fn change_login(&mut self, change: impl FnOnce() -> Result<(), String> + Send + 'static) {
        self.error = None;
        self.run(move |_| Msg::Actions(ActionsMsg::Changed(change().map(|()| github::login()))));
    }

    fn look_again(&mut self) {
        let look = self.actions.look + 1;
        self.actions = Actions { look, login: self.actions.login, repos: self.actions.repos.clone(), ..Actions::default() };
    }

    /// Asks GitHub again and again while the tab is on screen. Called every frame.
    pub(super) fn step_actions(&mut self) {
        if self.expanded && self.tab == Tab::Actions && !self.actions.loading && self.handle.is_some() {
            self.actions.loading = true;
            let pause = self.actions.looked.map_or(Duration::ZERO, |at| PAUSE.saturating_sub(at.elapsed()));
            let (look, repos) = (self.actions.look, self.prefs.repos.clone());
            self.run(move |_| {
                std::thread::sleep(pause);
                Msg::Actions(ActionsMsg::Found(look, github::runs(&repos)))
            });
        }
    }
}
