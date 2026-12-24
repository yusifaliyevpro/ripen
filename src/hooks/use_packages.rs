use ink_tui::prelude::*;

use crate::types::OutdatedPackage;

/// The packages and which of them are selected.
#[derive(Clone)]
pub struct Packages {
    pub list: Shared<Vec<OutdatedPackage>>,
    set_list: SetState<Shared<Vec<OutdatedPackage>>>,
}

pub fn use_packages() -> Packages {
    let (list, set_list) = use_state(|| Shared::new(Vec::new()));
    Packages { list, set_list }
}

/// Changes the list of [`use_packages`].
#[derive(Clone, Copy)]
pub struct ChangePackages(SetState<Shared<Vec<OutdatedPackage>>>);

impl Packages {
    pub fn change(&self) -> ChangePackages {
        ChangePackages(self.set_list)
    }
}

impl ChangePackages {
    pub fn set(self, packages: Vec<OutdatedPackage>) {
        self.0.set(Shared::new(packages));
    }

    fn update(self, change: impl Fn(&mut Vec<OutdatedPackage>) + 'static) {
        self.0.update(move |packages| {
            let mut packages = packages.to_vec();
            change(&mut packages);
            Shared::new(packages)
        });
    }

    pub fn toggle_one(self, index: usize) {
        self.update(move |packages| {
            if let Some(package) = packages.get_mut(index) {
                package.selected = !package.selected;
            }
        });
    }

    /// Select all of them, or none if they already are.
    pub fn toggle_many(self, indices: Vec<usize>) {
        self.update(move |packages| {
            let are_selected = indices.iter().all(|index| packages.get(*index).is_some_and(|package| package.selected));
            for index in &indices {
                if let Some(package) = packages.get_mut(*index) {
                    package.selected = !are_selected;
                }
            }
        });
    }

    pub fn choose_version(self, index: usize, version: String, published_at: String) {
        self.update(move |packages| {
            if let Some(package) = packages.get_mut(index) {
                package.target_version = Some(version.clone());
                package.target_published_at = Some(published_at.clone());
                package.selected = true;
            }
        });
    }
}
