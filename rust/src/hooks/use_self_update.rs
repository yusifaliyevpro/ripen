use ink_tui::prelude::*;

use crate::services::SERVICES;
use crate::types::PackageManager;
use crate::versions::is_newer_version;

const PACKAGE: &str = "ripencli";

#[derive(Clone)]
pub struct SelfUpdate {
    pub latest_version: Option<String>,
    pub has_update: bool,
    pub command: String,
}

/// Decides right away with what an earlier run found out, and checks for the next run.
pub fn use_self_update(current_version: &str, install_manager: PackageManager) -> SelfUpdate {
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

    let version = latest_version.as_deref().unwrap_or("latest");
    let action = if install_manager == PackageManager::Yarn { "global add" } else { "add -g" };
    SelfUpdate {
        has_update: latest_version.as_ref().is_some_and(|latest| is_newer_version(current_version, latest)),
        command: format!("{install_manager} {action} {PACKAGE}@{version}"),
        latest_version,
    }
}
