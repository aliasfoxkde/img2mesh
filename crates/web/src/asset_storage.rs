//! OPFS asset storage for img2mesh browser application.
//!
//! Stores asset bytes in the Origin Private File System (OPFS) using
//! content-hash-based filenames for deduplication. Each project gets
//! a subdirectory under `img2mesh-assets/<project_id>/`.

use img2mesh_core::content_hash;
use js_sys::{Array, Function, Object, Promise, Reflect, Uint8Array};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

/// Classify a JS rejection value into an `AssetStorageError`.
///
/// OPFS write failures surface as `DOMException`s; a `QuotaExceededError`
/// name means the origin storage limit was reached, which callers should
/// report distinctly from generic file-system failures.
fn classify_js_error(value: JsValue) -> AssetStorageError {
    let name = Reflect::get(&value, &JsValue::from_str("name"))
        .ok()
        .and_then(|n| n.as_string());
    match name.as_deref() {
        Some("QuotaExceededError") | Some("NotSupportedError") => {
            AssetStorageError::QuotaExceeded(format!("{value:?}"))
        }
        _ => AssetStorageError::FileSystem(format!("{value:?}")),
    }
}

/// Write bytes to an OPFS file handle.
///
/// Prefers the synchronous `createSyncAccessHandle` path (Chrome) and falls
/// back to the standard `createWritable` stream (Safari/WebKit and older
/// engines) when the sync API is unavailable.
async fn write_file_bytes(file_handle: &JsValue, bytes: &[u8]) -> Result<(), AssetStorageError> {
    let create_sync = Reflect::get(file_handle, &JsValue::from_str("createSyncAccessHandle"))
        .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
    if let Ok(create_sync_fn) = create_sync.dyn_into::<Function>() {
        let sync_handle = create_sync_fn
            .call0(file_handle)
            .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
        let truncate = Reflect::get(&sync_handle, &JsValue::from_str("truncate"))
            .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
        let truncate_fn: Function = truncate
            .dyn_into()
            .map_err(|_| AssetStorageError::FileSystem("truncate is not a function".into()))?;
        truncate_fn
            .call0(&sync_handle)
            .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
        let write = Reflect::get(&sync_handle, &JsValue::from_str("write"))
            .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
        let write_fn: Function = write
            .dyn_into()
            .map_err(|_| AssetStorageError::FileSystem("write is not a function".into()))?;
        let uint8 = Uint8Array::from(bytes);
        write_fn
            .call1(&sync_handle, &uint8)
            .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
        let close = Reflect::get(&sync_handle, &JsValue::from_str("close"))
            .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
        let close_fn: Function = close
            .dyn_into()
            .map_err(|_| AssetStorageError::FileSystem("close is not a function".into()))?;
        close_fn
            .call0(&sync_handle)
            .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
        return Ok(());
    }
    let create_writable = Reflect::get(file_handle, &JsValue::from_str("createWritable"))
        .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
    let create_writable_fn: Function = create_writable.dyn_into().map_err(|_| {
        AssetStorageError::FileSystem(
            "neither createSyncAccessHandle nor createWritable exists".into(),
        )
    })?;
    let promise: Promise = create_writable_fn
        .call0(file_handle)
        .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?
        .into();
    let writable = JsFuture::from(promise).await.map_err(classify_js_error)?;
    let write = Reflect::get(&writable, &JsValue::from_str("write"))
        .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
    let write_fn: Function = write
        .dyn_into()
        .map_err(|_| AssetStorageError::FileSystem("writable.write is not a function".into()))?;
    let uint8 = Uint8Array::from(bytes);
    let promise: Promise = write_fn
        .call1(&writable, &uint8)
        .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?
        .into();
    JsFuture::from(promise).await.map_err(classify_js_error)?;
    let close = Reflect::get(&writable, &JsValue::from_str("close"))
        .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
    let close_fn: Function = close
        .dyn_into()
        .map_err(|_| AssetStorageError::FileSystem("writable.close is not a function".into()))?;
    let promise: Promise = close_fn
        .call0(&writable)
        .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?
        .into();
    JsFuture::from(promise)
        .await
        .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
    Ok(())
}

/// Read every byte from an OPFS file handle.
///
/// Prefers `createSyncAccessHandle` and falls back to `getFile` +
/// `arrayBuffer` when the sync API is unavailable.
async fn read_file_bytes(file_handle: &JsValue) -> Result<Vec<u8>, AssetStorageError> {
    let create_sync = Reflect::get(file_handle, &JsValue::from_str("createSyncAccessHandle"))
        .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
    if let Ok(create_sync_fn) = create_sync.dyn_into::<Function>() {
        let sync_handle = create_sync_fn
            .call0(file_handle)
            .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
        let get_size = Reflect::get(&sync_handle, &JsValue::from_str("getSize"))
            .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
        let get_size_fn: Function = get_size
            .dyn_into()
            .map_err(|_| AssetStorageError::FileSystem("getSize is not a function".into()))?;
        let size = get_size_fn
            .call0(&sync_handle)
            .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?
            .as_f64()
            .unwrap_or(0.0) as usize;
        let read = Reflect::get(&sync_handle, &JsValue::from_str("read"))
            .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
        let read_fn: Function = read
            .dyn_into()
            .map_err(|_| AssetStorageError::FileSystem("read is not a function".into()))?;
        let buffer = Uint8Array::new_with_length(size as u32);
        read_fn
            .call1(&sync_handle, &buffer)
            .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
        let close = Reflect::get(&sync_handle, &JsValue::from_str("close"))
            .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
        let close_fn: Function = close
            .dyn_into()
            .map_err(|_| AssetStorageError::FileSystem("close is not a function".into()))?;
        close_fn
            .call0(&sync_handle)
            .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
        return Ok(buffer.to_vec());
    }
    let get_file = Reflect::get(file_handle, &JsValue::from_str("getFile"))
        .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
    let get_file_fn: Function = get_file.dyn_into().map_err(|_| {
        AssetStorageError::FileSystem("neither createSyncAccessHandle nor getFile exists".into())
    })?;
    let promise: Promise = get_file_fn
        .call0(file_handle)
        .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?
        .into();
    let file = JsFuture::from(promise)
        .await
        .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
    let array_buffer = Reflect::get(&file, &JsValue::from_str("arrayBuffer"))
        .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
    let array_buffer_fn: Function = array_buffer
        .dyn_into()
        .map_err(|_| AssetStorageError::FileSystem("file.arrayBuffer is not a function".into()))?;
    let promise: Promise = array_buffer_fn
        .call0(&file)
        .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?
        .into();
    let buffer = JsFuture::from(promise)
        .await
        .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
    let uint8 = Uint8Array::new(&buffer.into());
    Ok(uint8.to_vec())
}

const ASSETS_ROOT: &str = "img2mesh-assets";

/// Errors from OPFS asset storage operations.
#[derive(Debug)]
pub enum AssetStorageError {
    /// OPFS is not available in this browser.
    OpfsUnavailable(String),
    /// File system operation failed.
    FileSystem(String),
    /// The origin storage quota was exceeded.
    QuotaExceeded(String),
}

impl std::fmt::Display for AssetStorageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::OpfsUnavailable(e) => write!(f, "OPFS unavailable: {e}"),
            Self::FileSystem(e) => write!(f, "File system error: {e}"),
            Self::QuotaExceeded(e) => write!(f, "Storage quota exceeded: {e}"),
        }
    }
}

impl std::error::Error for AssetStorageError {}

/// Get the OPFS root directory, or error if unavailable.
///
/// Uses the standard `navigator.storage.getDirectory()` entry point; the
/// legacy `window.storage.getDirectory()` probe fails on browsers that only
/// implement the navigator form.
async fn get_opfs_root() -> Result<JsValue, AssetStorageError> {
    let window =
        web_sys::window().ok_or_else(|| AssetStorageError::OpfsUnavailable("No window".into()))?;
    let navigator = Reflect::get(&window, &JsValue::from_str("navigator"))
        .map_err(|e| AssetStorageError::OpfsUnavailable(format!("{e:?}")))?;
    let storage = Reflect::get(&navigator, &JsValue::from_str("storage"))
        .map_err(|e| AssetStorageError::OpfsUnavailable(format!("{e:?}")))?;
    let get_directory = Reflect::get(&storage, &JsValue::from_str("getDirectory"))
        .map_err(|e| AssetStorageError::OpfsUnavailable(format!("{e:?}")))?;
    let get_directory_fn: Function = get_directory
        .dyn_into()
        .map_err(|_| AssetStorageError::OpfsUnavailable("getDirectory is not a function".into()))?;
    let promise: Promise = get_directory_fn
        .call0(&storage)
        .map_err(|e| AssetStorageError::OpfsUnavailable(format!("{e:?}")))?
        .into();
    let result = JsFuture::from(promise)
        .await
        .map_err(|e| AssetStorageError::OpfsUnavailable(format!("{e:?}")))?;
    Ok(result)
}

/// Get or create the assets root directory.
async fn get_assets_root() -> Result<JsValue, AssetStorageError> {
    let root = get_opfs_root().await?;
    let options = Object::new();
    Reflect::set(&options, &JsValue::from_str("create"), &JsValue::TRUE)
        .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
    let get_directory_handle = Reflect::get(&root, &JsValue::from_str("getDirectoryHandle"))
        .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
    let get_directory_handle_fn: Function = get_directory_handle.dyn_into().map_err(|_| {
        AssetStorageError::FileSystem("getDirectoryHandle is not a function".into())
    })?;
    let promise: Promise = get_directory_handle_fn
        .call2(&root, &JsValue::from_str(ASSETS_ROOT), &options)
        .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?
        .into();
    let result = JsFuture::from(promise)
        .await
        .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
    Ok(result)
}

/// Get or create a project's asset directory.
async fn get_project_dir(project_id: &str) -> Result<JsValue, AssetStorageError> {
    let assets_root = get_assets_root().await?;
    let options = Object::new();
    Reflect::set(&options, &JsValue::from_str("create"), &JsValue::TRUE)
        .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
    let get_directory_handle = Reflect::get(&assets_root, &JsValue::from_str("getDirectoryHandle"))
        .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
    let get_directory_handle_fn: Function = get_directory_handle.dyn_into().map_err(|_| {
        AssetStorageError::FileSystem("getDirectoryHandle is not a function".into())
    })?;
    let promise: Promise = get_directory_handle_fn
        .call2(&assets_root, &JsValue::from_str(project_id), &options)
        .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?
        .into();
    let result = JsFuture::from(promise)
        .await
        .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
    Ok(result)
}

/// Write an asset to OPFS, keyed by its content hash.
///
/// Returns the content hash (algorithm-qualified, e.g. `sha256:<hex>`).
pub async fn write_asset(project_id: &str, bytes: &[u8]) -> Result<String, AssetStorageError> {
    let hash = content_hash(bytes);
    let project_dir = get_project_dir(project_id).await?;
    let options = Object::new();
    Reflect::set(&options, &JsValue::from_str("create"), &JsValue::TRUE)
        .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
    let get_file_handle = Reflect::get(&project_dir, &JsValue::from_str("getFileHandle"))
        .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
    let get_file_handle_fn: Function = get_file_handle
        .dyn_into()
        .map_err(|_| AssetStorageError::FileSystem("getFileHandle is not a function".into()))?;
    let promise: Promise = get_file_handle_fn
        .call2(&project_dir, &JsValue::from_str(&hash), &options)
        .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?
        .into();
    let file_handle = JsFuture::from(promise).await.map_err(classify_js_error)?;
    write_file_bytes(&file_handle, bytes).await?;
    Ok(hash)
}

/// Read an asset from OPFS by its content hash.
///
/// Returns `None` if the asset does not exist.
pub async fn read_asset(
    project_id: &str,
    hash: &str,
) -> Result<Option<Vec<u8>>, AssetStorageError> {
    let project_dir = get_project_dir(project_id).await?;
    let options = Object::new();
    Reflect::set(&options, &JsValue::from_str("create"), &JsValue::FALSE)
        .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
    let get_file_handle = Reflect::get(&project_dir, &JsValue::from_str("getFileHandle"))
        .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
    let get_file_handle_fn: Function = get_file_handle
        .dyn_into()
        .map_err(|_| AssetStorageError::FileSystem("getFileHandle is not a function".into()))?;
    let promise: Promise = get_file_handle_fn
        .call2(&project_dir, &JsValue::from_str(hash), &options)
        .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?
        .into();
    let file_handle = match JsFuture::from(promise).await {
        Ok(handle) => handle,
        Err(_) => return Ok(None),
    };
    Ok(Some(read_file_bytes(&file_handle).await?))
}

/// Delete an asset from OPFS by its content hash.
///
/// Returns `Ok(true)` if the asset was deleted, `Ok(false)` if it did not exist.
pub async fn delete_asset(project_id: &str, hash: &str) -> Result<bool, AssetStorageError> {
    let project_dir = get_project_dir(project_id).await?;
    let remove_entry = Reflect::get(&project_dir, &JsValue::from_str("removeEntry"))
        .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
    let remove_entry_fn: Function = remove_entry
        .dyn_into()
        .map_err(|_| AssetStorageError::FileSystem("removeEntry is not a function".into()))?;
    let options = Object::new();
    Reflect::set(&options, &JsValue::from_str("recursive"), &JsValue::FALSE)
        .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
    let promise: Promise = remove_entry_fn
        .call2(&project_dir, &JsValue::from_str(hash), &options)
        .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?
        .into();
    match JsFuture::from(promise).await {
        Ok(_) => Ok(true),
        Err(_) => Ok(false),
    }
}

/// List all asset hashes in a project's OPFS directory.
pub async fn list_assets(project_id: &str) -> Result<Vec<String>, AssetStorageError> {
    let project_dir = get_project_dir(project_id).await?;
    let entries = Reflect::get(&project_dir, &JsValue::from_str("entries"))
        .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
    let entries_fn: Function = entries
        .dyn_into()
        .map_err(|_| AssetStorageError::FileSystem("entries is not a function".into()))?;
    let iterator = entries_fn
        .call0(&project_dir)
        .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
    let mut hashes = Vec::new();
    let next = Reflect::get(&iterator, &JsValue::from_str("next"))
        .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
    let next_fn: Function = next
        .dyn_into()
        .map_err(|_| AssetStorageError::FileSystem("next is not a function".into()))?;
    loop {
        // The iterator's next() returns a Promise that resolves to {done, value}.
        let result_promise: Promise = next_fn
            .call0(&iterator)
            .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?
            .into();
        let result = JsFuture::from(result_promise)
            .await
            .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
        let done = Reflect::get(&result, &JsValue::from_str("done"))
            .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
        if done.as_bool().unwrap_or(false) {
            break;
        }
        let value = Reflect::get(&result, &JsValue::from_str("value"))
            .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
        let entry_array: Array = value
            .dyn_into()
            .map_err(|_| AssetStorageError::FileSystem("entry is not an array".into()))?;
        if let Some(name) = entry_array.get(0).as_string() {
            hashes.push(name);
        }
    }
    Ok(hashes)
}

/// Storage quota information for the OPFS asset store.
#[derive(Debug, Clone)]
pub struct StorageQuota {
    /// Total bytes used by all assets across all projects.
    pub used_bytes: u64,
    /// Number of projects with stored assets.
    pub project_count: usize,
    /// Total number of stored assets.
    pub asset_count: usize,
}

/// Inspect storage usage across all projects.
pub async fn inspect_storage() -> Result<StorageQuota, AssetStorageError> {
    let assets_root = get_assets_root().await?;
    let entries = Reflect::get(&assets_root, &JsValue::from_str("entries"))
        .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
    let entries_fn: Function = entries
        .dyn_into()
        .map_err(|_| AssetStorageError::FileSystem("entries is not a function".into()))?;
    let iterator = entries_fn
        .call0(&assets_root)
        .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
    let next = Reflect::get(&iterator, &JsValue::from_str("next"))
        .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
    let next_fn: Function = next
        .dyn_into()
        .map_err(|_| AssetStorageError::FileSystem("next is not a function".into()))?;
    let mut project_count = 0;
    let mut asset_count = 0;
    let mut used_bytes = 0u64;
    loop {
        // The iterator's next() returns a Promise that resolves to {done, value}.
        let result_promise: Promise = next_fn
            .call0(&iterator)
            .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?
            .into();
        let result = JsFuture::from(result_promise)
            .await
            .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
        let done = Reflect::get(&result, &JsValue::from_str("done"))
            .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
        if done.as_bool().unwrap_or(false) {
            break;
        }
        let value = Reflect::get(&result, &JsValue::from_str("value"))
            .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
        let entry_array: Array = value
            .dyn_into()
            .map_err(|_| AssetStorageError::FileSystem("entry is not an array".into()))?;
        let _name = entry_array.get(0).as_string().unwrap_or_default();
        let handle = entry_array.get(1);
        // Skip non-directory entries (e.g. stray files in the assets root).
        let kind = Reflect::get(&handle, &JsValue::from_str("kind"))
            .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?
            .as_string()
            .unwrap_or_default();
        if kind != "directory" {
            continue;
        }
        project_count += 1;
        let project_entries = Reflect::get(&handle, &JsValue::from_str("entries"))
            .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
        let project_entries_fn: Function = project_entries
            .dyn_into()
            .map_err(|_| AssetStorageError::FileSystem("entries is not a function".into()))?;
        let project_iterator = project_entries_fn
            .call0(&handle)
            .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
        let project_next = Reflect::get(&project_iterator, &JsValue::from_str("next"))
            .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
        let project_next_fn: Function = project_next
            .dyn_into()
            .map_err(|_| AssetStorageError::FileSystem("next is not a function".into()))?;
        loop {
            let entry_promise: Promise = project_next_fn
                .call0(&project_iterator)
                .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?
                .into();
            let entry_result = JsFuture::from(entry_promise)
                .await
                .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
            let entry_done = Reflect::get(&entry_result, &JsValue::from_str("done"))
                .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
            if entry_done.as_bool().unwrap_or(false) {
                break;
            }
            let entry_value = Reflect::get(&entry_result, &JsValue::from_str("value"))
                .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
            let file_entry: Array = entry_value
                .dyn_into()
                .map_err(|_| AssetStorageError::FileSystem("file entry is not an array".into()))?;
            let file_handle = file_entry.get(1);
            // FileSystemFileHandle has no getSize; use getFile().size instead.
            let get_file = Reflect::get(&file_handle, &JsValue::from_str("getFile"))
                .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
            let get_file_fn: Function = get_file
                .dyn_into()
                .map_err(|_| AssetStorageError::FileSystem("getFile is not a function".into()))?;
            let file_promise: Promise = get_file_fn
                .call0(&file_handle)
                .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?
                .into();
            let file = JsFuture::from(file_promise)
                .await
                .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
            let size = Reflect::get(&file, &JsValue::from_str("size"))
                .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?
                .as_f64()
                .unwrap_or(0.0) as u64;
            used_bytes += size;
            asset_count += 1;
        }
    }
    Ok(StorageQuota {
        used_bytes,
        project_count,
        asset_count,
    })
}

/// Browser storage estimate for the whole origin (OPFS + IndexedDB + cache).
#[derive(Debug, Clone, Copy, Default)]
pub struct StorageEstimate {
    /// Bytes currently used by this origin, as reported by the browser.
    pub usage_bytes: u64,
    /// Quota granted to this origin in bytes; 0 when the browser does not
    /// report a quota.
    pub quota_bytes: u64,
}

/// Read `navigator.storage.estimate()` for the origin.
///
/// Returns zeros when the StorageManager API is unavailable (for example in
/// non-secure contexts), so callers can render a neutral indicator instead of
/// failing.
pub async fn storage_estimate() -> Result<StorageEstimate, AssetStorageError> {
    let window = web_sys::window()
        .ok_or_else(|| AssetStorageError::FileSystem("no browser window available".into()))?;
    let navigator = Reflect::get(&window, &JsValue::from_str("navigator"))
        .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
    let storage = Reflect::get(&navigator, &JsValue::from_str("storage"))
        .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
    let estimate = Reflect::get(&storage, &JsValue::from_str("estimate"))
        .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
    let estimate_fn: Function = estimate.dyn_into().map_err(|_| {
        AssetStorageError::FileSystem("navigator.storage.estimate is unavailable".into())
    })?;
    let promise: Promise = estimate_fn
        .call0(&storage)
        .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?
        .into();
    let result = JsFuture::from(promise)
        .await
        .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
    let usage = Reflect::get(&result, &JsValue::from_str("usage"))
        .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?
        .as_f64()
        .unwrap_or(0.0);
    let quota = Reflect::get(&result, &JsValue::from_str("quota"))
        .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?
        .as_f64()
        .unwrap_or(0.0);
    Ok(StorageEstimate {
        usage_bytes: usage.max(0.0) as u64,
        quota_bytes: quota.max(0.0) as u64,
    })
}

/// Delete all assets for a project.
pub async fn delete_project_assets(project_id: &str) -> Result<(), AssetStorageError> {
    let assets_root = get_assets_root().await?;
    let remove_entry = Reflect::get(&assets_root, &JsValue::from_str("removeEntry"))
        .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
    let remove_entry_fn: Function = remove_entry
        .dyn_into()
        .map_err(|_| AssetStorageError::FileSystem("removeEntry is not a function".into()))?;
    let options = Object::new();
    Reflect::set(&options, &JsValue::from_str("recursive"), &JsValue::TRUE)
        .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?;
    let promise: Promise = remove_entry_fn
        .call2(&assets_root, &JsValue::from_str(project_id), &options)
        .map_err(|e| AssetStorageError::FileSystem(format!("{e:?}")))?
        .into();
    match JsFuture::from(promise).await {
        Ok(_) => Ok(()),
        Err(_) => Ok(()),
    }
}
