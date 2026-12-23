//! Private registry file of the Meta accounts.

use super::*;
use crate::account_store::RegistryFile;

pub(crate) fn private_store() -> Result<PathBuf, String> {
    crate::commands::data_dir()
        .map(|path| path.join("meta-accounts"))
        .map_err(|_| "Could not locate the Meta account store.".to_owned())
}

impl RegistryFile for Registry {
    const UNREADABLE: &'static str = "Could not open the Meta account store.";
    const UNSAVED: &'static str = "Could not save Meta accounts.";
}
