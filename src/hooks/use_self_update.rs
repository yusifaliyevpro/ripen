use ink_tui::prelude::*;

use crate::services::SERVICES;
use crate::types::{Installation, PackageManager};
use crate::versions::is_newer_version;

const PACKAGE: &str = "ripencli";
/// Not on the website: whoever owned its address later could change what people run.
const RELEASES: &str = "https://github.com/yusifaliyevpro/ripen/releases/latest/download";

impl Installation {
    /// The command that updates ripen the way it was installed.
    pub fn update_command(self, version: &str, sfw_firewall: bool) -> String {
        let command = match self {
            Self::PackageManager(manager) => {
                let action = if manager == PackageManager::Yarn { "global add" } else { "add -g" };
                format!("{manager} {action} {PACKAGE}@{version}")
            }
            Self::Cargo { has_binstall } => {
                format!("cargo {} {PACKAGE}@{version}", if has_binstall { "binstall" } else { "install" })
            }
            Self::PnpmRelease => format!("pnpm add -g ripen@gh-release:yusifaliyevpro/ripen@{version}"),
            Self::PnpmCrate => format!("pnpm add -g crate:{PACKAGE}@{version}"),
            // The scripts replace ripen where it is.
            Self::Download if cfg!(windows) => {
                return format!("powershell -c \"irm {RELEASES}/install.ps1 | iex\"");
            }
            Self::Download => return format!("curl -fsSL {RELEASES}/install.sh | sh"),
        };
        if sfw_firewall { format!("sfw {command}") } else { command }
    }
}

#[derive(Clone)]
pub struct SelfUpdate {
    pub latest_version: Option<String>,
    pub has_update: bool,
    installation: Installation,
}

impl SelfUpdate {
    pub fn command(&self, sfw_firewall: bool) -> String {
        self.installation.update_command(self.latest_version.as_deref().unwrap_or("latest"), sfw_firewall)
    }
}

/// Decides right away with what an earlier run found out, and checks for the next run.
pub fn use_self_update(current_version: &str, installation: Installation) -> SelfUpdate {
    let services = use_context(&SERVICES);
    let (latest_version, _) = use_state(|| services.load_cached_latest_version());

    use_effect(
        move || {
            spawn(async move {
                if let Some(latest) = services.latest_version(PACKAGE).await {
                    services.save_cached_latest_version(&latest);
                }
            });
        },
        (),
    );

    SelfUpdate {
        has_update: latest_version.as_ref().is_some_and(|latest| is_newer_version(current_version, latest)),
        installation,
        latest_version,
    }
}
