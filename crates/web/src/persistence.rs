//! Browser persistence: IndexedDB project store for img2mesh.
//!
//! Stores project manifests and their associated files in IndexedDB.
//! Database schema (version 1):
//! - `projects` store: out-of-line keys, key = project_id, value = manifest JSON string.
//! - `files` store: out-of-line keys, key = `<project_id>/<relative_path>`,
//!   value = raw file bytes (Uint8Array).

use img2mesh_core::ProjectManifest;
use js_sys::{Array, Function, Promise};
use wasm_bindgen::JsCast;
use wasm_bindgen::JsValue;
use wasm_bindgen::closure::Closure;
use wasm_bindgen_futures::JsFuture;
use web_sys::{
    IdbDatabase, IdbFactory, IdbKeyRange, IdbOpenDbRequest, IdbRequest, IdbTransactionMode,
};

const DB_NAME: &str = "img2mesh-projects";
const DB_VERSION: u32 = 1;
const PROJECTS_STORE: &str = "projects";
const FILES_STORE: &str = "files";

/// A project summary for the project list UI.
#[derive(Debug, Clone)]
pub struct ProjectSummary {
    pub project_id: String,
    pub name: String,
    pub created_at: String,
    pub capture_count: usize,
    pub artifact_count: usize,
}

/// A loaded project with its manifest and stored files.
#[derive(Debug)]
pub struct LoadedProject {
    pub manifest: ProjectManifest,
    pub files: Vec<(String, Vec<u8>)>,
}

/// Errors from persistence operations.
#[derive(Debug)]
pub enum PersistenceError {
    /// IndexedDB operation failed.
    IndexedDb(JsValue),
    /// Project not found.
    NotFound(String),
    /// Serialization/deserialization error.
    Serialization(String),
    /// Other error.
    Other(String),
}

impl std::fmt::Display for PersistenceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::IndexedDb(e) => write!(f, "IndexedDB error: {e:?}"),
            Self::NotFound(id) => write!(f, "Project not found: {id}"),
            Self::Serialization(e) => write!(f, "Serialization error: {e}"),
            Self::Other(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for PersistenceError {}

/// Convert an IndexedDB request to a promise that resolves with the result.
fn request_to_promise(request: &IdbRequest) -> Promise {
    let request_js: JsValue = request.clone().into();
    Promise::new(&mut |resolve, reject| {
        let resolve_js: JsValue = resolve.clone().into();
        let reject_js: JsValue = reject.clone().into();
        let ok_request = request_js.clone();
        let ok = Closure::once_into_js(move |_: &web_sys::Event| {
            let req: IdbRequest = ok_request.dyn_into().unwrap();
            let res: Function = resolve_js.dyn_into().unwrap();
            match req.result() {
                Ok(result) => {
                    let _ = res.call1(&JsValue::NULL, &result);
                }
                Err(e) => {
                    let _ = res.call1(&JsValue::NULL, &e);
                }
            }
        });
        request.set_onsuccess(ok.dyn_ref::<Function>());
        let err_request = request_js.clone();
        let err = Closure::once_into_js(move |_: &web_sys::Event| {
            let req: IdbRequest = err_request.dyn_into().unwrap();
            let rej: Function = reject_js.dyn_into().unwrap();
            match req.error() {
                Ok(Some(e)) => {
                    let _ = rej.call1(&JsValue::NULL, e.as_ref());
                }
                Ok(None) => {
                    let _ = rej.call0(&JsValue::NULL);
                }
                Err(e) => {
                    let _ = rej.call1(&JsValue::NULL, &e);
                }
            }
        });
        request.set_onerror(err.dyn_ref::<Function>());
    })
}

/// Open (or create) the img2mesh IndexedDB database.
pub async fn open_database() -> Result<IdbDatabase, PersistenceError> {
    let window = web_sys::window().ok_or_else(|| PersistenceError::Other("No window".into()))?;
    let factory: IdbFactory = window
        .indexed_db()
        .map_err(|e| PersistenceError::Other(format!("IndexedDB error: {e:?}")))?
        .ok_or_else(|| PersistenceError::Other("IndexedDB not available".into()))?;

    let request: IdbOpenDbRequest = factory
        .open_with_u32(DB_NAME, DB_VERSION)
        .map_err(PersistenceError::IndexedDb)?;

    // Set up upgrade handler to create object stores.
    let request_js: JsValue = request.clone().into();
    let upgrade = Closure::once_into_js(move || {
        let req: IdbOpenDbRequest = request_js.dyn_into().unwrap();
        let Some(tx) = req.transaction() else { return };
        let db = tx.db();
        let names = db.object_store_names();
        let has_projects =
            (0..names.length()).any(|i| names.get(i).as_deref() == Some(PROJECTS_STORE));
        let has_files = (0..names.length()).any(|i| names.get(i).as_deref() == Some(FILES_STORE));
        if !has_projects {
            let _ = db.create_object_store(PROJECTS_STORE);
        }
        if !has_files {
            let _ = db.create_object_store(FILES_STORE);
        }
    });
    request.set_onupgradeneeded(upgrade.dyn_ref::<Function>());

    let promise = request_to_promise(&request);
    let result = JsFuture::from(promise)
        .await
        .map_err(PersistenceError::IndexedDb)?;
    let db: IdbDatabase = result
        .dyn_into()
        .map_err(|_| PersistenceError::Other("Not a database".into()))?;
    Ok(db)
}

/// Read the manifest JSON for a project from the `projects` store.
///
/// Returns `None` if the project does not exist.
async fn read_manifest_json(
    db: &IdbDatabase,
    project_id: &str,
) -> Result<Option<String>, PersistenceError> {
    let tx = db
        .transaction_with_str_and_mode(PROJECTS_STORE, IdbTransactionMode::Readonly)
        .map_err(PersistenceError::IndexedDb)?;
    let store = tx
        .object_store(PROJECTS_STORE)
        .map_err(PersistenceError::IndexedDb)?;
    let request = store
        .get(&JsValue::from_str(project_id))
        .map_err(PersistenceError::IndexedDb)?;
    let result = JsFuture::from(request_to_promise(&request))
        .await
        .map_err(PersistenceError::IndexedDb)?;
    if result.is_undefined() || result.is_null() {
        return Ok(None);
    }
    Ok(result.as_string())
}

/// Save a project manifest and its files, replacing any previous copy.
///
/// The manifest is validated before it is stored. Files are keyed
/// `<project_id>/<relative_path>` in the `files` store; stale file entries for
/// the project are removed first so the stored set matches the manifest.
pub async fn save_project(
    manifest: &ProjectManifest,
    files: &[(String, Vec<u8>)],
) -> Result<(), PersistenceError> {
    manifest
        .validate()
        .map_err(|error| PersistenceError::Serialization(error.to_string()))?;
    let manifest_json = img2mesh_core::manifest_to_json(manifest)
        .map_err(|error| PersistenceError::Serialization(error.to_string()))?;

    let db = open_database().await?;

    // Save the manifest.
    let tx = db
        .transaction_with_str_and_mode(PROJECTS_STORE, IdbTransactionMode::Readwrite)
        .map_err(PersistenceError::IndexedDb)?;
    let store = tx
        .object_store(PROJECTS_STORE)
        .map_err(PersistenceError::IndexedDb)?;
    let request = store
        .put_with_key(
            &JsValue::from_str(&manifest_json),
            &JsValue::from_str(&manifest.project_id),
        )
        .map_err(PersistenceError::IndexedDb)?;
    JsFuture::from(request_to_promise(&request))
        .await
        .map_err(PersistenceError::IndexedDb)?;

    // Replace the project's file entries so the stored set matches the manifest.
    let files_tx = db
        .transaction_with_str_and_mode(FILES_STORE, IdbTransactionMode::Readwrite)
        .map_err(PersistenceError::IndexedDb)?;
    let files_store = files_tx
        .object_store(FILES_STORE)
        .map_err(PersistenceError::IndexedDb)?;
    let prefix = format!("{}/", manifest.project_id);

    // Delete stale file entries for this project.
    let keys_request = files_store
        .get_all_keys()
        .map_err(PersistenceError::IndexedDb)?;
    let keys_result = JsFuture::from(request_to_promise(&keys_request))
        .await
        .map_err(PersistenceError::IndexedDb)?;
    let keys_array: Array = keys_result
        .dyn_into()
        .map_err(|_| PersistenceError::Other("File key listing is not an array".into()))?;
    for index in 0..keys_array.length() {
        let key = keys_array.get(index);
        if let Some(key_str) = key.as_string()
            && key_str.starts_with(&prefix)
        {
            let del_request = files_store
                .delete(&JsValue::from_str(&key_str))
                .map_err(PersistenceError::IndexedDb)?;
            JsFuture::from(request_to_promise(&del_request))
                .await
                .map_err(PersistenceError::IndexedDb)?;
        }
    }

    // Write new file entries.
    for (path, bytes) in files {
        let key = format!("{prefix}{path}");
        let uint8 = js_sys::Uint8Array::from(bytes.as_slice());
        let put_request = files_store
            .put_with_key(&uint8, &JsValue::from_str(&key))
            .map_err(PersistenceError::IndexedDb)?;
        JsFuture::from(request_to_promise(&put_request))
            .await
            .map_err(PersistenceError::IndexedDb)?;
    }

    Ok(())
}

/// List stored projects, sorted by creation time descending.
pub async fn list_projects() -> Result<Vec<ProjectSummary>, PersistenceError> {
    let db = open_database().await?;
    let tx = db
        .transaction_with_str_and_mode(PROJECTS_STORE, IdbTransactionMode::Readonly)
        .map_err(PersistenceError::IndexedDb)?;
    let store = tx
        .object_store(PROJECTS_STORE)
        .map_err(PersistenceError::IndexedDb)?;
    let request = store.get_all().map_err(PersistenceError::IndexedDb)?;
    let result = JsFuture::from(request_to_promise(&request))
        .await
        .map_err(PersistenceError::IndexedDb)?;
    let array: Array = result
        .dyn_into()
        .map_err(|_| PersistenceError::Other("Project listing is not an array".into()))?;
    let mut summaries = Vec::new();
    for index in 0..array.length() {
        let value = array.get(index);
        let Some(manifest_json) = value.as_string() else {
            continue;
        };
        let manifest: ProjectManifest = serde_json::from_str(&manifest_json)
            .map_err(|error| PersistenceError::Serialization(error.to_string()))?;
        summaries.push(ProjectSummary {
            project_id: manifest.project_id.clone(),
            name: manifest.name,
            created_at: manifest.created_at,
            capture_count: manifest.captures.len(),
            artifact_count: manifest.artifacts.len(),
        });
    }
    summaries.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    Ok(summaries)
}

/// Load a project manifest and its stored files.
pub async fn load_project(project_id: &str) -> Result<LoadedProject, PersistenceError> {
    let db = open_database().await?;
    let Some(manifest_json) = read_manifest_json(&db, project_id).await? else {
        return Err(PersistenceError::NotFound(project_id.to_string()));
    };
    let manifest: ProjectManifest = serde_json::from_str(&manifest_json)
        .map_err(|error| PersistenceError::Serialization(error.to_string()))?;

    let tx = db
        .transaction_with_str_and_mode(FILES_STORE, IdbTransactionMode::Readonly)
        .map_err(PersistenceError::IndexedDb)?;
    let store = tx
        .object_store(FILES_STORE)
        .map_err(PersistenceError::IndexedDb)?;
    let prefix = format!("{project_id}/");

    // Fetch all files for this project in a single request. Using a key range
    // avoids the transaction auto-closing between a key listing and
    // individual gets (IndexedDB transactions end when no requests are
    // pending in the current task).
    let lower = JsValue::from_str(&prefix);
    let upper = JsValue::from_str(&format!("{prefix}\u{10FFFF}"));
    let range = IdbKeyRange::bound(&lower, &upper)
        .map_err(|e| PersistenceError::Other(format!("Invalid key range: {e:?}")))?;
    let range_js: JsValue = range.clone().into();
    let values_request = store
        .get_all_with_key(&range_js)
        .map_err(PersistenceError::IndexedDb)?;
    let keys_request = store
        .get_all_keys_with_key(&range_js)
        .map_err(PersistenceError::IndexedDb)?;
    let values_result = JsFuture::from(request_to_promise(&values_request))
        .await
        .map_err(PersistenceError::IndexedDb)?;
    let keys_result = JsFuture::from(request_to_promise(&keys_request))
        .await
        .map_err(PersistenceError::IndexedDb)?;
    let values_array: Array = values_result
        .dyn_into()
        .map_err(|_| PersistenceError::Other("File value listing is not an array".into()))?;
    let keys_array: Array = keys_result
        .dyn_into()
        .map_err(|_| PersistenceError::Other("File key listing is not an array".into()))?;

    let mut files = Vec::new();
    for index in 0..values_array.length() {
        let key = keys_array.get(index);
        let Some(key_str) = key.as_string() else {
            continue;
        };
        let bytes_value = values_array.get(index);
        let bytes = js_sys::Uint8Array::new(&bytes_value).to_vec();
        let relative = key_str
            .strip_prefix(&prefix)
            .unwrap_or(&key_str)
            .to_string();
        files.push((relative, bytes));
    }
    Ok(LoadedProject { manifest, files })
}

/// Delete a project and all of its stored files.
pub async fn delete_project(project_id: &str) -> Result<(), PersistenceError> {
    let db = open_database().await?;

    // Delete the manifest.
    let tx = db
        .transaction_with_str_and_mode(PROJECTS_STORE, IdbTransactionMode::Readwrite)
        .map_err(PersistenceError::IndexedDb)?;
    let store = tx
        .object_store(PROJECTS_STORE)
        .map_err(PersistenceError::IndexedDb)?;
    let request = store
        .delete(&JsValue::from_str(project_id))
        .map_err(PersistenceError::IndexedDb)?;
    JsFuture::from(request_to_promise(&request))
        .await
        .map_err(PersistenceError::IndexedDb)?;

    // Delete all files for this project.
    let files_tx = db
        .transaction_with_str_and_mode(FILES_STORE, IdbTransactionMode::Readwrite)
        .map_err(PersistenceError::IndexedDb)?;
    let files_store = files_tx
        .object_store(FILES_STORE)
        .map_err(PersistenceError::IndexedDb)?;
    let prefix = format!("{project_id}/");

    let keys_request = files_store
        .get_all_keys()
        .map_err(PersistenceError::IndexedDb)?;
    let keys_result = JsFuture::from(request_to_promise(&keys_request))
        .await
        .map_err(PersistenceError::IndexedDb)?;
    let keys_array: Array = keys_result
        .dyn_into()
        .map_err(|_| PersistenceError::Other("File key listing is not an array".into()))?;
    for index in 0..keys_array.length() {
        let key = keys_array.get(index);
        if let Some(key_str) = key.as_string()
            && key_str.starts_with(&prefix)
        {
            let del_request = files_store
                .delete(&JsValue::from_str(&key_str))
                .map_err(PersistenceError::IndexedDb)?;
            JsFuture::from(request_to_promise(&del_request))
                .await
                .map_err(PersistenceError::IndexedDb)?;
        }
    }

    Ok(())
}
