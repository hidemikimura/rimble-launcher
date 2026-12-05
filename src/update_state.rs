//! The updater's state (idle, checking, update available, installing), the
//! message a finished check leads to, and what the menu item says. Transitions
//! return new values; nothing is mutated in place.

use crate::update::Manifest;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateStatus {
    Idle,
    /// `previous` is what to go back to if the check fails.
    Checking {
        manual: bool,
        previous: Option<Manifest>,
    },
    Available(Manifest),
    Installing(Manifest),
}

/// What to tell the user once a check finishes. Automatic checks stay quiet
/// except through the menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    Silent,
    UpToDate,
    Available(Manifest),
    Failed(String),
}

/// What choosing the update menu item does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    Check,
    Install,
    /// Busy: the item is shown disabled.
    Disabled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateState {
    status: UpdateStatus,
}

impl Default for UpdateState {
    fn default() -> Self {
        Self { status: UpdateStatus::Idle }
    }
}

impl UpdateState {
    pub fn status(&self) -> &UpdateStatus {
        &self.status
    }

    /// Starts a check, or `None` while a check or an install is running.
    pub fn checking(&self, manual: bool) -> Option<Self> {
        let previous = match &self.status {
            UpdateStatus::Idle => None,
            UpdateStatus::Available(manifest) => Some(manifest.clone()),
            UpdateStatus::Checking { .. } | UpdateStatus::Installing(_) => return None,
        };
        Some(Self { status: UpdateStatus::Checking { manual, previous } })
    }

    /// Applies a check result for an app running version `current`.
    pub fn finished(&self, result: Result<Manifest, String>, current: &str) -> (Self, Notice) {
        let (manual, previous) = match &self.status {
            UpdateStatus::Checking { manual, previous } => (*manual, previous.clone()),
            _ => return (self.clone(), Notice::Silent),
        };
        let quiet_unless_manual = |notice: Notice| if manual { notice } else { Notice::Silent };
        match result {
            Ok(manifest) if manifest.is_newer_than(current) => (
                Self { status: UpdateStatus::Available(manifest.clone()) },
                quiet_unless_manual(Notice::Available(manifest)),
            ),
            Ok(_) => (Self::default(), quiet_unless_manual(Notice::UpToDate)),
            // Being offline is normal, so automatic failures say nothing.
            Err(error) => (Self::restored(previous), quiet_unless_manual(Notice::Failed(error))),
        }
    }

    fn restored(previous: Option<Manifest>) -> Self {
        let status = previous.map_or(UpdateStatus::Idle, UpdateStatus::Available);
        Self { status }
    }

    /// Starts installing the available update, returning it.
    pub fn installing(&self) -> Option<(Self, Manifest)> {
        match &self.status {
            UpdateStatus::Available(manifest) => {
                Some((Self { status: UpdateStatus::Installing(manifest.clone()) }, manifest.clone()))
            }
            _ => None,
        }
    }

    /// An install failed: offer the same update again.
    pub fn install_failed(&self) -> Self {
        match &self.status {
            UpdateStatus::Installing(manifest) => Self { status: UpdateStatus::Available(manifest.clone()) },
            _ => self.clone(),
        }
    }

    /// Title and action of the menu item.
    pub fn menu_entry(&self) -> (String, MenuAction) {
        match &self.status {
            UpdateStatus::Idle => ("アップデートを確認…".into(), MenuAction::Check),
            UpdateStatus::Checking { .. } => ("アップデートを確認中…".into(), MenuAction::Disabled),
            UpdateStatus::Available(manifest) => {
                (format!("バージョン {} に更新して再起動…", manifest.version), MenuAction::Install)
            }
            UpdateStatus::Installing(_) => ("アップデートをインストール中…".into(), MenuAction::Disabled),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::update::Asset;

    fn manifest(version: &str) -> Manifest {
        Manifest {
            version: version.into(),
            published_at: String::new(),
            notes_url: String::new(),
            minimum_system_version: String::new(),
            macos_arm64: Asset {
                zip_url: String::new(),
                zip_sha256: String::new(),
                zip_size: 0,
                dmg_url: String::new(),
            },
        }
    }

    fn checked(manual: bool, result: Result<Manifest, String>) -> (UpdateState, Notice) {
        UpdateState::default().checking(manual).unwrap().finished(result, "0.2.0")
    }

    #[test]
    fn automatic_check_finding_an_update_offers_it_in_the_menu_only() {
        let (state, notice) = checked(false, Ok(manifest("0.3.0")));
        assert_eq!(notice, Notice::Silent);
        assert_eq!(state.status(), &UpdateStatus::Available(manifest("0.3.0")));
        assert_eq!(state.menu_entry(), ("バージョン 0.3.0 に更新して再起動…".into(), MenuAction::Install));
    }

    #[test]
    fn manual_check_reports_every_outcome() {
        assert_eq!(checked(true, Ok(manifest("0.3.0"))).1, Notice::Available(manifest("0.3.0")));
        assert_eq!(checked(true, Ok(manifest("0.2.0"))).1, Notice::UpToDate);
        assert_eq!(checked(true, Err("offline".into())).1, Notice::Failed("offline".into()));
    }

    #[test]
    fn automatic_check_is_quiet_when_up_to_date_or_offline() {
        let (state, notice) = checked(false, Ok(manifest("0.1.0")));
        assert_eq!((state.status(), notice), (&UpdateStatus::Idle, Notice::Silent));
        let (state, notice) = checked(false, Err("offline".into()));
        assert_eq!((state.status(), notice), (&UpdateStatus::Idle, Notice::Silent));
    }

    #[test]
    fn failed_recheck_keeps_the_update_already_found() {
        let (found, _) = checked(false, Ok(manifest("0.3.0")));
        let (state, _) = found.checking(false).unwrap().finished(Err("offline".into()), "0.2.0");
        assert_eq!(state.status(), &UpdateStatus::Available(manifest("0.3.0")));
    }

    #[test]
    fn no_second_check_or_install_while_busy() {
        let checking = UpdateState::default().checking(false).unwrap();
        assert!(checking.checking(true).is_none());
        assert!(checking.installing().is_none());
        assert_eq!(checking.menu_entry(), ("アップデートを確認中…".into(), MenuAction::Disabled));
    }

    #[test]
    fn install_runs_once_and_can_be_retried_after_failure() {
        let (found, _) = checked(false, Ok(manifest("0.3.0")));
        let (installing, target) = found.installing().unwrap();
        assert_eq!(target, manifest("0.3.0"));
        assert!(installing.installing().is_none());
        assert!(installing.checking(true).is_none());
        assert_eq!(installing.menu_entry(), ("アップデートをインストール中…".into(), MenuAction::Disabled));
        assert_eq!(installing.install_failed(), found);
    }

    #[test]
    fn idle_menu_offers_a_manual_check() {
        assert_eq!(UpdateState::default().menu_entry(), ("アップデートを確認…".into(), MenuAction::Check));
        assert!(UpdateState::default().installing().is_none());
    }
}
