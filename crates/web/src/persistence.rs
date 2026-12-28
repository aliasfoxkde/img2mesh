//! Browser persistence: IndexedDB project store for img2mesh.
//!
//! Stores project manifests and their associated files in IndexedDB.
//! Database schema (version 1):
//! - `projects` store: in-line keys, value is `{project_id, manifest_json}`.
//! - `files` store: in-line keys, value is `{key, bytes}` where key is
//!   `<project_id>/<relative_path>`.

use img2mesh_core::ProjectManifest;
use js_sys::{Function, Promise};
use wasm_bindgen::JsCast;
use wasm_bindgen::JsValue;
use wasm_bindgen::closure::Closure;
use wasm_bindgen_futures::JsFuture;
use web_sys::{IdbDatabase, IdbFactory, IdbOpenDbRequest, IdbRequest};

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
    /// Map of relative path to file bytes.
    pub files: Vec<(String, Vec<u8>)>,
}

/// Errors from persistence operations.
#[derive(Debug)]
pub enum PersistenceError {
    IndexedDb(JsValue),
    Serialization(String),
    NotFound(String),
    Other(String),
}

impl std::fmt::Display for PersistenceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::IndexedDb(v) => {
                write!(f, "IndexedDB error: {}", v.as_string().unwrap_or_default())
            }
            Self::Serialization(s) => write!(f, "Serialization error: {s}"),
            Self::NotFound(id) => write!(f, "Project not found: {id}"),
            Self::Other(s) => write!(f, "{s}"),
        }
    }
}

impl std::error::Error for PersistenceError {}

/// Convert an IndexedDB request to a future that resolves with the result.
fn request_to_promise(request: &IdbRequest) -> Promise {
    let request_js: JsValue = request.clone().into();
    Promise::new(&mut |resolve, reject| {
        let ok_js = request_js.clone();
        let reject_ok = reject.clone();
        let ok = Closure::once_into_js(move |_: &web_sys::Event| {
            let req: IdbRequest = ok_js.dyn_into().unwrap();
            match req.result() {
                Ok(val) => {
                    let _ = resolve.call1(&JsValue::NULL, &val);
                }
                Err(e) => {
                    let _ = reject_ok.call1(&JsValue::NULL, &e);
                }
            }
        });
        request.set_onsuccess(ok.dyn_ref::<Function>());

        let err_js = request_js.clone();
        let err = Closure::once_into_js(move |_: &web_sys::Event| {
            let req: IdbRequest = err_js.dyn_into().unwrap();
            let e = req
                .error()
                .ok()
                .flatten()
                .map(|d| JsValue::from(d))
                .unwrap_or(JsValue::from_str("IndexedDB request failed"));
            let _ = reject.call1(&JsValue::NULL, &e);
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
