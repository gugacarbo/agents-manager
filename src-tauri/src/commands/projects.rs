use super::{home, public_configs, registry, registry_lock, reject_account_path, run_blocking};
use agents_manager_core::domain::{AgentKind, ConfigFileEntry, ProjectSummary};
use agents_manager_core::error::CoreError;
use std::path::Path;

#[tauri::command]
#[specta::specta]
pub async fn list_projects() -> Result<Vec<ProjectSummary>, CoreError> {
    run_blocking(|| {
        let _guard = registry_lock()?;
        agents_manager_core::projects::list_projects(&registry()?, &home()?)
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn register_project(root_path: String) -> Result<ProjectSummary, CoreError> {
    run_blocking(move || {
        let root = Path::new(&root_path);
        reject_account_path(root)?;
        let _guard = registry_lock()?;
        agents_manager_core::projects::register_project(&registry()?, root)
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn remove_project(project_id: String) -> Result<(), CoreError> {
    run_blocking(move || {
        let _guard = registry_lock()?;
        agents_manager_core::projects::remove_project(&registry()?, &project_id)
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn list_project_configs(
    project_id: String,
    kind: AgentKind,
) -> Result<Vec<ConfigFileEntry>, CoreError> {
    run_blocking(move || {
        // The registry lock covers only the project lookup; discovery reads
        // the project tree and must not hold it.
        let project = {
            let _guard = registry_lock()?;
            agents_manager_core::projects::list_projects(&registry()?, &home()?)?
                .into_iter()
                .find(|project| project.id == project_id)
                .ok_or(CoreError::NotFound { target: project_id })?
        };
        if !project.available
            || !Path::new(&project.root_path)
                .canonicalize()
                .is_ok_and(|root| root == Path::new(&project.root_path))
        {
            // Unavailable is a distinct state from a legitimately empty project
            // (SPEC-0002 cases 3 vs 10): surface a typed error, not an empty list.
            return Err(CoreError::NotFound {
                target: format!("project unavailable: {}", project.id),
            });
        }
        let root = Path::new(&project.root_path);
        reject_account_path(root)?;
        public_configs(agents_manager_adapters::list_project_configs(kind, root))
    })
    .await
}
