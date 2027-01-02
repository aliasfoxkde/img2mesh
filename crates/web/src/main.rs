mod asset_storage;
mod persistence;
mod viewer_adapter;

use img2mesh_core::image_decode::decode_image;
use img2mesh_core::{BinaryMask, RuntimeCapabilities, TriangleMesh, extrude_binary_mask};
use js_sys::Array;
use leptos::prelude::*;
use pulldown_cmark::{Event as MarkdownEvent, Options, Parser, html};
use std::cell::Cell;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{Blob, CanvasRenderingContext2d, Event, HtmlCanvasElement, HtmlInputElement, Url};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    Home,
    Studio,
    Docs,
}

/// A locally generated relief OBJ download: an object-URL plus mesh statistics.
#[derive(Clone)]
struct ReliefDownload {
    url: String,
    vertices: usize,
    triangles: usize,
}

/// Parse the GCP observations textarea into core observations.
fn parse_georef_gcps(json: &str) -> Result<Vec<img2mesh_core::geospatial::GcpObservation>, String> {
    let observations: Vec<img2mesh_core::geospatial::GcpObservation> =
        serde_json::from_str(json).map_err(|e| format!("Invalid GCP JSON: {e}"))?;
    if observations.is_empty() {
        return Err("GCP observation set is empty".to_string());
    }
    for (index, observation) in observations.iter().enumerate() {
        if observation.gcp_id.trim().is_empty() {
            return Err(format!("GCP #{index} has an empty id"));
        }
    }
    Ok(observations)
}

/// Trigger a browser download of `bytes` as `file_name` via a temporary
/// object URL. Returns an error message suitable for a status line.
fn download_bytes(file_name: &str, bytes: &[u8]) -> Result<(), String> {
    let uint8 = js_sys::Uint8Array::from(bytes);
    let parts = Array::new();
    parts.push(&uint8);
    let blob = Blob::new_with_u8_array_sequence(parts.as_ref())
        .map_err(|e| format!("Could not create the download Blob: {e:?}"))?;
    let url = Url::create_object_url_with_blob(&blob)
        .map_err(|e| format!("Could not create the download URL: {e:?}"))?;
    let document = web_sys::window()
        .and_then(|w| w.document())
        .ok_or_else(|| "No document available for download".to_string())?;
    let anchor = document
        .create_element("a")
        .map_err(|e| format!("Could not create the download anchor: {e:?}"))?;
    let anchor = JsCast::dyn_into::<web_sys::HtmlAnchorElement>(anchor)
        .map_err(|_| "Download anchor is not an HTML anchor".to_string())?;
    anchor.set_href(&url);
    anchor.set_download(file_name);
    anchor.click();
    // The object URL stays alive until page unload; revoking synchronously
    // can cancel the download in some engines.
    Ok(())
}

/// Human-readable byte size for resource indicators (B/KB/MB/GB).
fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

/// Reduce a user-supplied file name to a single safe path segment.
///
/// Strips directory components and characters that are unsafe in project
/// manifest paths (separators, control characters, `:`). Returns `None` when
/// nothing safe remains, so callers can fall back to a generated name.
fn sanitize_file_name(name: Option<&String>) -> Option<String> {
    let name = name?.trim();
    let base = name.rsplit(['/', '\\']).next()?.trim();
    let cleaned: String = base
        .chars()
        .filter(|c| !c.is_control() && *c != ':')
        .collect();
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        return None;
    }
    Some(cleaned)
}

/// Load raw model bytes into the viewer, detecting the artifact family.
///
/// Mesh formats (GLB/OBJ/STL) go through the mesh loader; PLY files carrying
/// `f_dc_0` are Gaussian splats, other PLY/XYZ files are point clouds.
/// `mtl` carries optional Wavefront MTL library bytes for OBJ materials.
fn load_model_bytes(
    viewer: &mut viewer_adapter::ThreeJsViewer,
    data: &[u8],
    name: &str,
    mtl: &[u8],
) -> Result<(), String> {
    if img2mesh_core::artifact_io::detect_mesh_format(data).is_some() {
        return viewer.load_mesh_bytes(data, name, mtl);
    }
    if name.to_ascii_lowercase().ends_with(".splat") {
        let (rendered, culled) = viewer.load_splat_bytes(data, name)?;
        if culled > 0 {
            web_sys::console::log_1(
                &format!("Splat loader: rendered {rendered}, culled {culled}").into(),
            );
        }
        return Ok(());
    }
    if data.starts_with(b"ply") {
        let head = &data[..data.len().min(4096)];
        if String::from_utf8_lossy(head).contains("f_dc_0") {
            let (rendered, culled) = viewer.load_splat_bytes(data, name)?;
            if culled > 0 {
                web_sys::console::log_1(
                    &format!("Splat loader: rendered {rendered}, culled {culled}").into(),
                );
            }
            return Ok(());
        }
        return viewer.load_point_cloud_bytes(data, name);
    }
    viewer.load_point_cloud_bytes(data, name)
}

fn render_relief_preview(mesh: &TriangleMesh, yaw_degrees: f64) -> Result<(), String> {
    const WIDTH: u32 = 720;
    const HEIGHT: u32 = 420;
    const MAX_PREVIEW_TRIANGLES: usize = 12_000;

    let window = web_sys::window().ok_or_else(|| "Browser window is unavailable".to_string())?;
    let document = window
        .document()
        .ok_or_else(|| "Browser document is unavailable".to_string())?;
    let element = document
        .get_element_by_id("relief-preview")
        .ok_or_else(|| "Preview canvas is not mounted".to_string())?;
    let canvas = element
        .dyn_into::<HtmlCanvasElement>()
        .map_err(|_| "Preview element is not a canvas".to_string())?;
    canvas.set_width(WIDTH);
    canvas.set_height(HEIGHT);

    let context = canvas
        .get_context("2d")
        .map_err(|error| {
            error
                .as_string()
                .unwrap_or_else(|| "Could not access 2D canvas".into())
        })?
        .ok_or_else(|| "2D canvas context is unavailable".to_string())?
        .dyn_into::<CanvasRenderingContext2d>()
        .map_err(|_| "Canvas returned an unexpected rendering context".to_string())?;

    context.set_fill_style_str("#0b1421");
    context.fill_rect(0.0, 0.0, f64::from(WIDTH), f64::from(HEIGHT));
    context.set_stroke_style_str("rgba(139, 181, 230, 0.72)");
    context.set_line_width(0.8);

    if mesh.triangles.is_empty() || mesh.vertices.is_empty() {
        return Ok(());
    }

    let extent = mesh
        .vertices
        .iter()
        .flat_map(|vertex| vertex.iter())
        .map(|value| f64::from(value.abs()))
        .fold(0.0_f64, f64::max)
        .max(1.0);
    let scale = (f64::from(HEIGHT) * 0.36) / extent;
    let yaw = yaw_degrees.to_radians();
    let tilt: f64 = 0.58;
    let (sin_yaw, cos_yaw) = yaw.sin_cos();
    let (sin_tilt, cos_tilt) = tilt.sin_cos();

    let projected = mesh
        .vertices
        .iter()
        .map(|vertex| {
            let x = f64::from(vertex[0]);
            let y = f64::from(vertex[1]);
            let z = f64::from(vertex[2]);
            let rotated_x = x * cos_yaw - y * sin_yaw;
            let rotated_y = x * sin_yaw + y * cos_yaw;
            let screen_y = rotated_y * cos_tilt - z * sin_tilt;
            let depth = rotated_y * sin_tilt + z * cos_tilt;
            (
                f64::from(WIDTH) * 0.5 + rotated_x * scale,
                f64::from(HEIGHT) * 0.5 - screen_y * scale,
                depth,
            )
        })
        .collect::<Vec<_>>();

    let stride = mesh.triangles.len().div_ceil(MAX_PREVIEW_TRIANGLES).max(1);
    let mut faces = mesh
        .triangles
        .iter()
        .enumerate()
        .step_by(stride)
        .filter_map(|(index, triangle)| {
            let a = projected.get(triangle[0] as usize)?;
            let b = projected.get(triangle[1] as usize)?;
            let c = projected.get(triangle[2] as usize)?;
            Some(((a.2 + b.2 + c.2) / 3.0, index))
        })
        .collect::<Vec<_>>();
    faces.sort_by(|left, right| {
        left.0
            .partial_cmp(&right.0)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    for (_, index) in faces {
        let [a, b, c] = mesh.triangles[index];
        let Some(a) = projected.get(a as usize) else {
            continue;
        };
        let Some(b) = projected.get(b as usize) else {
            continue;
        };
        let Some(c) = projected.get(c as usize) else {
            continue;
        };
        context.begin_path();
        context.move_to(a.0, a.1);
        context.line_to(b.0, b.1);
        context.line_to(c.0, c.1);
        context.close_path();
        context.set_fill_style_str("rgba(93, 155, 235, 0.34)");
        context.fill();
        context.stroke();
    }

    Ok(())
}

#[cfg(target_arch = "wasm32")]
fn main() {
    console_error_panic_hook::set_once();
    // Offline app shell: the service worker caches the hashed wasm/js/css
    // assets so a reload without network still opens the local toolkit.
    if let Some(window) = web_sys::window() {
        let container = window.navigator().service_worker();
        let handler = wasm_bindgen::closure::Closure::<dyn FnMut(JsValue)>::new(|_| {});
        let _ = container.register("sw.js").catch(&handler);
        handler.forget();
    }
    leptos::mount::mount_to_body(App);
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    eprintln!("img2mesh-web is a browser application; build for wasm32-unknown-unknown.");
}

#[component]
fn App() -> impl IntoView {
    let (page, set_page) = signal(Page::Home);
    view! {
        <div class="app-root">
            <header class="topbar">
                <button class="brand" on:click=move |_| set_page.set(Page::Home) aria-label="img2mesh home">
                    <span class="brand-mark"><span></span><span></span><span></span></span>
                    <span class="brand-name">"img2mesh"</span><span class="brand-version">"OPEN 3D"</span>
                </button>
                <nav class="top-nav" aria-label="Main navigation">
                    <button class:active=move || page.get() == Page::Home on:click=move |_| set_page.set(Page::Home)>"Overview"</button>
                    <button class:active=move || page.get() == Page::Docs on:click=move |_| set_page.set(Page::Docs)>"Documentation"</button>
                    <button class:active=move || page.get() == Page::Studio on:click=move |_| set_page.set(Page::Studio)>"Studio"</button>
                </nav>
                <div class="top-actions">
                    <a class="text-link" href="https://github.com/aliasfoxkde/img2mesh" target="_blank" rel="noreferrer">"GitHub ↗"</a>
                    <button class="button button-small button-primary" on:click=move |_| set_page.set(Page::Studio)>"Open Studio"</button>
                </div>
            </header>
            <main class="page-content">
                {move || match page.get() {
                    Page::Home => view! { <Landing set_page=set_page /> }.into_any(),
                    Page::Studio => view! { <Studio set_page=set_page /> }.into_any(),
                    Page::Docs => view! { <Documentation set_page=set_page /> }.into_any(),
                }}
            </main>
            <footer class="site-footer">
                <span>"img2mesh · Free and open source"</span>
                <span>"Browser-first. Local by default. Built with Rust."</span>
            </footer>
        </div>
    }
}

#[component]
fn Landing(set_page: WriteSignal<Page>) -> impl IntoView {
    let output_count = RuntimeCapabilities::current().output_kinds.len();
    view! {
        <section class="hero-section">
            <div class="hero-copy">
                <div class="eyebrow"><span class="status-dot"></span>"OPEN-SOURCE 3D RECONSTRUCTION"</div>
                <h1>"From photographs to "<span class="gradient-text">"3D worlds."</span></h1>
                <p class="hero-description">"A browser-first photogrammetry toolkit for building, inspecting and exporting real 3D assets. Powered by Rust and WebAssembly, with optional local and AI compute."</p>
                <div class="hero-actions">
                    <button class="button button-primary button-large" on:click=move |_| set_page.set(Page::Studio)>"Open the studio ↗"</button>
                    <button class="button button-secondary button-large" on:click=move |_| set_page.set(Page::Docs)>"Explore documentation"</button>
                </div>
                <div class="hero-notes">
                    <span><i class="mini-check"></i>"Free and open source"</span>
                    <span><i class="mini-check"></i>"Local-first workflow"</span>
                    <span><i class="mini-check"></i>"Rust + WebAssembly"</span>
                </div>
            </div>
            <div class="hero-visual" aria-label="Abstract 3D reconstruction preview">
                <div class="visual-glow"></div>
                <div class="visual-topline"><span>"RECONSTRUCTION VIEWPORT"</span><span class="live-indicator">"● PREVIEW"</span></div>
                <div class="visual-grid">
                    <div class="axis axis-x"></div><div class="axis axis-y"></div><div class="axis axis-z"></div>
                    <div class="mesh-object">
                        <div class="mesh-face face-front"></div><div class="mesh-face face-side"></div><div class="mesh-face face-top"></div>
                        <div class="mesh-wire wire-one"></div><div class="mesh-wire wire-two"></div><div class="mesh-wire wire-three"></div>
                        <div class="mesh-node node-a"></div><div class="mesh-node node-b"></div><div class="mesh-node node-c"></div>
                    </div>
                </div>
                <div class="visual-bottomline"><span>"MESH · POINT CLOUD · GAUSSIAN SPLAT"</span><span>"01 / 03"</span></div>
            </div>
        </section>

        <section class="section-block">
            <div class="section-heading">
                <div><div class="eyebrow">"ONE WORKSPACE · THREE REPRESENTATIONS"</div><h2>"Choose the shape of your data."</h2></div>
                <p>"Different reconstruction results need different structures, tools and viewers. img2mesh treats each as a first-class output."</p>
            </div>
            <div class="output-grid">
                <article class="output-card">
                    <div class="output-icon icon-mesh"><span></span><span></span><span></span></div>
                    <div class="card-kicker">"01 / SURFACE"</div><h3>"3D Meshes"</h3>
                    <p>"Connected vertices and faces for editable objects, surface reconstruction, materials and 3D printing."</p>
                    <div class="format-tags"><span>"GLB / glTF"</span><span>"OBJ"</span><span>"PLY"</span><span>"STL"</span></div>
                </article>
                <article class="output-card">
                    <div class="output-icon icon-cloud"><span></span><span></span><span></span><span></span><span></span></div>
                    <div class="card-kicker">"02 / SAMPLES"</div><h3>"Point Clouds"</h3>
                    <p>"Unstructured 3D samples with optional color, normals, confidence, classification and geospatial coordinates."</p>
                    <div class="format-tags"><span>"PLY"</span><span>"PCD"</span><span>"LAS / LAZ"</span><span>"XYZ"</span></div>
                </article>
                <article class="output-card">
                    <div class="output-icon icon-splat"><span></span><span></span><span></span><span></span></div>
                    <div class="card-kicker">"03 / RADIANCE"</div><h3>"Gaussian Splats"</h3>
                    <p>"View-dependent radiance scenes built from oriented 3D Gaussians, opacity, color and spherical harmonics."</p>
                    <div class="format-tags"><span>"PLY"</span><span>"SOG"</span><span>"SPZ"</span><span>"glTF"</span></div>
                </article>
            </div>
        </section>

        <section class="feature-band">
            <div class="feature-band-copy">
                <div class="eyebrow">"ONE IMAGE. A COMPLETE OBJECT."</div><h2>"Go beyond the pixels."</h2>
                <p>"The Image-to-3D workflow is designed to infer plausible hidden geometry — the back, sides, top and bottom — from a single photograph. Deterministic relief remains available without AI; generative inference is optional and clearly marked."</p>
                <button class="button button-secondary" on:click=move |_| set_page.set(Page::Docs)>"How Image-to-3D works"</button>
            </div>
            <div class="inference-steps">
                <div class="inference-step"><span class="step-number">"01"</span><div><b>"Observe"</b><small>"Input image, mask and metadata"</small></div><span class="step-state">"SOURCE"</span></div>
                <div class="inference-step"><span class="step-number">"02"</span><div><b>"Infer"</b><small>"Predict unseen surfaces and shape"</small></div><span class="step-state">"AI / LOCAL"</span></div>
                <div class="inference-step"><span class="step-number">"03"</span><div><b>"Inspect"</b><small>"Review geometry and provenance"</small></div><span class="step-state">"EDIT"</span></div>
                <div class="inference-step"><span class="step-number">"04"</span><div><b>"Export"</b><small>"Mesh and downstream artifacts"</small></div><span class="step-state">"3D"</span></div>
            </div>
        </section>

        <section class="section-block compact-section">
            <div class="section-heading">
                <div><div class="eyebrow">"BUILT FOR A MODULAR WORKFLOW"</div><h2>"Compute where it makes sense."</h2></div>
                <p>"The interface stays useful without a server. Demanding stages can opt into local binaries or remote workers when users choose."</p>
            </div>
            <div class="runtime-grid">
                <div><strong>"Browser"</strong><span>"CSR · WASM · Web Workers"</span><p>"Capture intake, metadata, projects, previews and bounded reconstruction."</p></div>
                <div><strong>"Local"</strong><span>"Rust · CLI · GPU"</span><p>"Large datasets, native acceleration, reproducible batch jobs and offline workflows."</p></div>
                <div><strong>"Remote"</strong><span>"Optional API · Workers"</span><p>"Heavy MVS and high-end inference with explicit transfer, consent and retention."</p></div>
            </div>
        </section>

        <section class="final-cta">
            <div><div class="eyebrow">"START WITH YOUR CAPTURE"</div><h2>"Your images. Your models. Your machine."</h2><p>"Create a local project and explore the application foundation."</p></div>
            <button class="button button-primary button-large" on:click=move |_| set_page.set(Page::Studio)>"Launch Studio ↗"</button>
        </section>
        <p class="implementation-note">{format!("The runtime contract declares {output_count} distinct output families. Capture intake, project persistence, the reconstruction pipeline and the 3D viewer all run locally in this browser build.")}</p>
    }
}

#[component]
fn Studio(set_page: WriteSignal<Page>) -> impl IntoView {
    let (project_name, set_project_name) = signal("Untitled capture".to_string());
    let (capture_names, set_capture_names) = signal(Vec::<String>::new());
    let (model_names, set_model_names) = signal(Vec::<String>::new());
    let (workspace_tab, set_workspace_tab) = signal("capture".to_string());
    let (project_status, set_project_status) = signal("Not saved".to_string());
    let (saved_projects, set_saved_projects) = signal(Vec::<persistence::ProjectSummary>::new());
    let (asset_status, set_asset_status) = signal("No assets stored".to_string());
    let (storage_quota, set_storage_quota) = signal(None::<asset_storage::StorageQuota>);
    let (storage_estimate, set_storage_estimate) = signal(None::<asset_storage::StorageEstimate>);
    let (asset_list, set_asset_list) = signal(Vec::<String>::new());
    // Narrow screens hide the sidebars by default; this toggles them.
    let (panels_open, set_panels_open) = signal(false);
    let (mask_json, set_mask_json) = signal(
        r#"{
  "width": 5,
  "height": 5,
  "pixels": [
    false, false, true, false, false,
    false, true, true, true, false,
    true, true, true, true, true,
    false, true, true, true, false,
    false, false, true, false, false
  ]
}"#
        .to_string(),
    );
    let (relief_depth, set_relief_depth) = signal("0.2".to_string());
    let (relief_status, set_relief_status) = signal(None::<String>);
    let (relief_download, set_relief_download) = signal(None::<ReliefDownload>);
    let (relief_mesh, set_relief_mesh) = signal(None::<TriangleMesh>);
    let (relief_yaw, set_relief_yaw) = signal(28.0_f64);
    let (segment_status, set_segment_status) = signal(None::<String>);
    let (decoded_images, set_decoded_images) =
        signal(Vec::<img2mesh_core::image_decode::DecodedImage>::new());
    let (image_decode_status, set_image_decode_status) = signal("No images decoded".to_string());
    let (viewer_status, set_viewer_status) = signal("Viewer not initialized".to_string());
    let (viewer_initialized, set_viewer_initialized) = signal(false);
    // Use thread_local to avoid Send/Sync issues with Leptos closures
    thread_local! {
        static VIEWER_HANDLE: std::cell::RefCell<Option<viewer_adapter::ThreeJsViewer>> =
            const { std::cell::RefCell::new(None) };
    }
    let (reconstruction_status, set_reconstruction_status) =
        signal("Ready to run reconstruction".to_string());
    let (reconstruction_qa_results, set_reconstruction_qa_results) =
        signal(Vec::<img2mesh_core::reconstruction::CaptureQaResult>::new());
    let (reconstruction_sfm_result, set_reconstruction_sfm_result) =
        signal(None::<img2mesh_core::reconstruction::SfMResult>);
    let (reconstruction_point_cloud, set_reconstruction_point_cloud) =
        signal(None::<img2mesh_core::reconstruction::DensePointCloud>);
    let (reconstruction_mesh, set_reconstruction_mesh) =
        signal(None::<img2mesh_core::reconstruction::MeshGenerationResult>);
    // Status line for reconstruction artifact exports (OBJ/PLY downloads).
    let (export_status, set_export_status) = signal(None::<String>);
    // Georeference panel state: GCP observations JSON, transform type,
    // fitted transform and status line.
    let (georef_gcps_json, set_georef_gcps_json) = signal(String::new());
    let (georef_transform_type, set_georef_transform_type) = signal("affine".to_string());
    // Optional target EPSG code: GCP target positions are converted from
    // WGS84 (4326) to the target CRS (e.g. 3857) before fitting.
    let (georef_target_epsg, set_georef_target_epsg) = signal(String::new());
    let (georef_fitted, set_georef_fitted) =
        signal(None::<img2mesh_core::geospatial::GeoreferencingTransform>);
    let (georef_status, set_georef_status) = signal(None::<String>);
    // Network connectivity: the app is local-first, so offline only changes
    // the indicator, never the available processing.
    let (network_online, set_network_online) = signal(true);
    if let Some(window) = web_sys::window() {
        set_network_online.set(window.navigator().on_line());
        let online_cb = wasm_bindgen::closure::Closure::<dyn Fn(Event)>::new({
            move |_| set_network_online.set(true)
        });
        let _ =
            window.add_event_listener_with_callback("online", online_cb.as_ref().unchecked_ref());
        online_cb.forget();
        let offline_cb = wasm_bindgen::closure::Closure::<dyn Fn(Event)>::new({
            move |_| set_network_online.set(false)
        });
        let _ =
            window.add_event_listener_with_callback("offline", offline_cb.as_ref().unchecked_ref());
        offline_cb.forget();
    }
    let (current_project_id, set_current_project_id) = signal(None::<String>);
    let (decoded_names, set_decoded_names) = signal(Vec::<String>::new());
    let (reconstruction_running, set_reconstruction_running) = signal(false);
    // 0.0–1.0 progress across the six pipeline stages, for the progress bar.
    let (reconstruction_progress, set_reconstruction_progress) = signal(0.0_f64);
    // Cancellation is checked cooperatively between pipeline stages.
    // Models imported before the viewer initializes are queued here.
    /// A queued model import: file name, model bytes, optional MTL library bytes.
    type PendingModel = (String, Vec<u8>, Vec<u8>);
    thread_local! {
        static PENDING_MODELS: std::cell::RefCell<Vec<PendingModel>> =
            const { std::cell::RefCell::new(Vec::new()) };
        static CANCEL_FLAG: Cell<bool> = const { Cell::new(false) };
    }

    let on_captures_changed = move |event: Event| {
        let Some(input) = event
            .target()
            .and_then(|target| target.dyn_into::<HtmlInputElement>().ok())
        else {
            return;
        };
        let Some(files) = input.files() else {
            return;
        };
        let names = (0..files.length())
            .filter_map(|index| files.item(index))
            .map(|file| file.name())
            .collect::<Vec<_>>();
        set_capture_names.set(names);

        // Decode images asynchronously, keeping file names aligned with results.
        let files_clone = files;
        wasm_bindgen_futures::spawn_local(async move {
            let mut decoded = Vec::new();
            let mut decoded_names = Vec::new();
            let mut errors = Vec::new();

            for i in 0..files_clone.length() {
                if let Some(file) = files_clone.item(i) {
                    let name = file.name();
                    match wasm_bindgen_futures::JsFuture::from(file.array_buffer()).await {
                        Ok(array_buffer) => {
                            let bytes = js_sys::Uint8Array::new(&array_buffer).to_vec();
                            match decode_image(&bytes) {
                                Ok(decoded_img) => {
                                    decoded.push(decoded_img);
                                    decoded_names.push(name);
                                }
                                Err(e) => errors.push(format!("{name}: {e}")),
                            }
                        }
                        Err(_) => errors.push(format!("{name}: failed to read file")),
                    }
                }
            }

            if !decoded.is_empty() {
                let count = decoded.len();
                set_decoded_images.set(decoded);
                set_decoded_names.set(decoded_names);
                set_image_decode_status.set(format!("Decoded {count} images"));
            }
            if !errors.is_empty() {
                set_image_decode_status.set(format!("Decode errors: {}", errors.join(", ")));
            }
        });
    };
    let on_models_changed = move |event: Event| {
        let Some(input) = event
            .target()
            .and_then(|target| target.dyn_into::<HtmlInputElement>().ok())
        else {
            return;
        };
        let Some(files) = input.files() else {
            return;
        };
        let names = (0..files.length())
            .filter_map(|index| files.item(index))
            .map(|file| file.name())
            .collect::<Vec<_>>();
        set_model_names.set(names);

        // Read each file and load it into the viewer, or queue it until the
        // viewer initializes. MTL files in the same selection are collected
        // first so meshes can resolve their materials.
        let files_clone = files;
        wasm_bindgen_futures::spawn_local(async move {
            let mut loaded = 0usize;
            let mut queued = 0usize;
            let mut errors = Vec::new();
            let mut mtl_bytes: Vec<u8> = Vec::new();
            for i in 0..files_clone.length() {
                let Some(file) = files_clone.item(i) else {
                    continue;
                };
                let name = file.name();
                if !name.to_ascii_lowercase().ends_with(".mtl") {
                    continue;
                }
                match wasm_bindgen_futures::JsFuture::from(file.array_buffer()).await {
                    Ok(buffer) => {
                        mtl_bytes.extend_from_slice(&js_sys::Uint8Array::new(&buffer).to_vec())
                    }
                    Err(_) => errors.push(format!("{name}: failed to read file")),
                }
            }
            let mtl_used = !mtl_bytes.is_empty();
            for i in 0..files_clone.length() {
                let Some(file) = files_clone.item(i) else {
                    continue;
                };
                let name = file.name();
                if name.to_ascii_lowercase().ends_with(".mtl") {
                    continue; // consumed as a material library
                }
                let bytes = match wasm_bindgen_futures::JsFuture::from(file.array_buffer()).await {
                    Ok(buffer) => js_sys::Uint8Array::new(&buffer).to_vec(),
                    Err(_) => {
                        errors.push(format!("{name}: failed to read file"));
                        continue;
                    }
                };
                let mut handled = false;
                VIEWER_HANDLE.with(|h| {
                    if let Some(viewer) = h.borrow_mut().as_mut() {
                        match load_model_bytes(viewer, &bytes, &name, &mtl_bytes) {
                            Ok(()) => {
                                loaded += 1;
                                handled = true;
                            }
                            Err(e) => {
                                errors.push(format!("{name}: {e}"));
                                handled = true;
                            }
                        }
                    }
                });
                if !handled {
                    PENDING_MODELS.with(|p| {
                        p.borrow_mut()
                            .push((name.clone(), bytes, mtl_bytes.clone()))
                    });
                    queued += 1;
                }
            }
            let mut status = format!("Loaded {loaded} model file(s)");
            if mtl_used {
                status.push_str(" with MTL materials");
            }
            if queued > 0 {
                status.push_str(&format!("; {queued} queued until the viewer initializes"));
            }
            if !errors.is_empty() {
                status.push_str(&format!("; errors: {}", errors.join(", ")));
            }
            set_viewer_status.set(status);
        });
    };
    let on_generate_relief = move |_| {
        set_relief_status.set(Some("Validating mask and generating mesh locally…".into()));
        let mask = match serde_json::from_str::<BinaryMask>(&mask_json.get()) {
            Ok(mask) => mask,
            Err(error) => {
                set_relief_status.set(Some(format!("Invalid mask JSON: {error}")));
                return;
            }
        };
        let depth = match relief_depth.get().trim().parse::<f32>() {
            Ok(depth) => depth,
            Err(error) => {
                set_relief_status.set(Some(format!("Invalid extrusion depth: {error}")));
                return;
            }
        };
        let mesh = match extrude_binary_mask(&mask, depth) {
            Ok(mesh) => mesh,
            Err(error) => {
                set_relief_status.set(Some(format!("Relief generation failed: {error}")));
                return;
            }
        };
        let obj = mesh.to_obj();
        let parts = Array::new();
        parts.push(&JsValue::from_str(&obj));
        let blob = match Blob::new_with_str_sequence(parts.as_ref()) {
            Ok(blob) => blob,
            Err(error) => {
                set_relief_status.set(Some(format!(
                    "Could not create the OBJ download: {}",
                    error
                        .as_string()
                        .unwrap_or_else(|| "browser Blob error".into())
                )));
                return;
            }
        };
        let url = match Url::create_object_url_with_blob(&blob) {
            Ok(url) => url,
            Err(error) => {
                set_relief_status.set(Some(format!(
                    "Could not create the OBJ download URL: {}",
                    error
                        .as_string()
                        .unwrap_or_else(|| "browser URL error".into())
                )));
                return;
            }
        };
        if let Some(previous) = relief_download.get() {
            let _ = Url::revoke_object_url(&previous.url);
        }
        let vertices = mesh.vertices.len();
        let triangles = mesh.triangles.len();
        set_relief_mesh.set(Some(mesh.clone()));
        set_relief_download.set(Some(ReliefDownload {
            url,
            vertices,
            triangles,
        }));
        let preview_message = match render_relief_preview(&mesh, relief_yaw.get()) {
            Ok(()) => "A projected preview is shown below.".to_string(),
            Err(error) => format!("Preview unavailable: {error}"),
        };
        set_relief_status.set(Some(format!(
            "Generated {vertices} vertices and {triangles} triangles locally. {preview_message}"
        )));
    };
    let on_relief_yaw_changed = move |event: Event| {
        let Ok(angle) = event_target_value(&event).parse::<f64>() else {
            return;
        };
        set_relief_yaw.set(angle);
        if let Some(mesh) = relief_mesh.get()
            && let Err(error) = render_relief_preview(&mesh, angle)
        {
            set_relief_status.set(Some(format!("Preview update failed: {error}")));
        }
    };
    let on_segment_changed = move |event: Event| {
        let Some(input) = event
            .target()
            .and_then(|target| target.dyn_into::<HtmlInputElement>().ok())
        else {
            return;
        };
        let Some(files) = input.files() else {
            return;
        };
        let Some(file) = files.item(0) else {
            return;
        };
        let name = file.name();
        wasm_bindgen_futures::spawn_local(async move {
            let array_buffer = match wasm_bindgen_futures::JsFuture::from(file.array_buffer()).await
            {
                Ok(buffer) => buffer,
                Err(_) => {
                    set_segment_status.set(Some(format!("{name}: failed to read file")));
                    return;
                }
            };
            let bytes = js_sys::Uint8Array::new(&array_buffer).to_vec();
            let decoded = match decode_image(&bytes) {
                Ok(decoded) => decoded,
                Err(error) => {
                    set_segment_status.set(Some(format!("{name}: decode failed: {error}")));
                    return;
                }
            };
            let options = img2mesh_core::segmentation::SegmentationOptions::default();
            match img2mesh_core::segmentation::segment_subject(
                &decoded.pixels,
                decoded.dimensions,
                &options,
            ) {
                Ok((mask, report)) => match serde_json::to_string_pretty(&mask) {
                    Ok(json) => {
                        set_mask_json.set(json);
                        set_segment_status.set(Some(format!(
                            "Segmented {name}: {}×{} mask, {} object pixels, background {:?}, {} speck pixels removed{}",
                            report.mask_width,
                            report.mask_height,
                            report.object_pixels,
                            report.background_color,
                            report.removed_speck_pixels,
                            if report.downsampled {
                                ", downsampled"
                            } else {
                                ""
                            }
                        )));
                    }
                    Err(error) => {
                        set_segment_status.set(Some(format!("Mask serialization failed: {error}")));
                    }
                },
                Err(error) => {
                    set_segment_status.set(Some(format!("Segmentation failed: {error}")));
                }
            }
        });
    };
    let on_view_relief_in_viewer = move |_| {
        VIEWER_HANDLE.with(|h| {
            if let Some(viewer) = h.borrow_mut().as_mut() {
                if let Some(mesh) = relief_mesh.get() {
                    let obj = mesh.to_obj();
                    let handle = img2mesh_core::viewer::ViewerAssetHandle {
                        asset_id: "relief-mesh".to_string(),
                        kind: img2mesh_core::viewer::ViewerAssetKind::Mesh,
                        source: obj,
                        display_name: Some("Relief Mesh".to_string()),
                    };
                    match viewer.load_mesh(&handle) {
                        Ok(()) => {
                            viewer.frame_asset();
                            set_viewer_status
                                .set("Relief mesh loaded into the 3D viewer.".to_string());
                            set_workspace_tab.set("viewer".to_string());
                        }
                        Err(error) => {
                            set_viewer_status.set(format!("Failed to load relief mesh: {error}"));
                        }
                    }
                } else {
                    set_viewer_status.set("Generate a relief mesh first.".to_string());
                }
            } else {
                set_viewer_status
                    .set("Viewer not initialized. Open the 3D Viewer tab first.".to_string());
            }
        });
    };
    let on_save_project = move |_| {
        wasm_bindgen_futures::spawn_local(async move {
            let name = project_name.get();
            // Reuse the current project ID so repeated saves update one project.
            let project_id = current_project_id
                .get()
                .unwrap_or_else(|| format!("project-{}", js_sys::Date::now() as i64));
            let decoded = decoded_images.get();
            let names = decoded_names.get();
            let manifest = img2mesh_core::ProjectManifest {
                schema_version: 1,
                project_id: project_id.clone(),
                name: name.clone(),
                created_at: js_sys::Date::now().to_string(),
                coordinate_frame: Default::default(),
                captures: decoded
                    .iter()
                    .enumerate()
                    .map(|(i, img)| img2mesh_core::CaptureAsset {
                        // Content hashes are algorithm-qualified (`sha256:<hex>`);
                        // manifest IDs are path segments, so the qualifier colon
                        // must not leak into the ID.
                        id: format!(
                            "capture-{}",
                            img.content_hash
                                .strip_prefix("sha256:")
                                .unwrap_or(&img.content_hash)
                        ),
                        // File names become manifest path segments; strip any
                        // directory components and unsafe characters so the
                        // manifest always validates and exports safely.
                        file_name: sanitize_file_name(names.get(i))
                            .unwrap_or_else(|| format!("image_{i}")),
                        media_type: match img.format {
                            img2mesh_core::image_decode::ImageFormatKind::Jpeg => "image/jpeg",
                            img2mesh_core::image_decode::ImageFormatKind::Png => "image/png",
                            img2mesh_core::image_decode::ImageFormatKind::WebP => "image/webp",
                        }
                        .to_string(),
                        size_bytes: img.original_bytes.len() as u64,
                        content_hash: Some(img.content_hash.clone()),
                    })
                    .collect(),
                artifacts: vec![],
            };
            // Store the original capture bytes alongside the manifest.
            let files: Vec<(String, Vec<u8>)> = decoded
                .iter()
                .enumerate()
                .map(|(i, img)| {
                    let file_name =
                        sanitize_file_name(names.get(i)).unwrap_or_else(|| format!("image_{i}"));
                    (file_name, img.original_bytes.clone())
                })
                .collect();
            match persistence::save_project(&manifest, &files).await {
                Ok(()) => {
                    set_current_project_id.set(Some(project_id.clone()));
                    set_project_status.set(format!("Saved: {name}"));
                    if let Ok(projects) = persistence::list_projects().await {
                        set_saved_projects.set(projects)
                    }
                }
                Err(e) => set_project_status.set(format!("Save failed: {e}")),
            }
        });
    };
    let on_load_projects = move |_| {
        wasm_bindgen_futures::spawn_local(async move {
            match persistence::list_projects().await {
                Ok(projects) => set_saved_projects.set(projects),
                Err(e) => set_project_status.set(format!("Load failed: {e}")),
            }
        });
    };
    let on_reopen_project = move |project_id: String| {
        wasm_bindgen_futures::spawn_local(async move {
            match persistence::load_project(&project_id).await {
                Ok(loaded) => {
                    set_current_project_id.set(Some(project_id.clone()));
                    set_project_name.set(loaded.manifest.name.clone());
                    let mut decoded = Vec::new();
                    let mut names = Vec::new();
                    for (file_name, bytes) in &loaded.files {
                        match decode_image(bytes) {
                            Ok(img) => {
                                decoded.push(img);
                                names.push(file_name.clone());
                            }
                            Err(e) => set_project_status.set(format!(
                                "Reopened {project_id}: {file_name} could not be decoded ({e})"
                            )),
                        }
                    }
                    let count = names.len();
                    set_decoded_images.set(decoded);
                    set_decoded_names.set(names.clone());
                    set_capture_names.set(names);
                    set_image_decode_status.set(format!("Reopened {count} images"));
                    set_project_status.set(format!("Reopened: {}", loaded.manifest.name));
                }
                Err(e) => set_project_status.set(format!("Reopen failed: {e}")),
            }
        });
    };
    let on_delete_project = move |project_id: String| {
        wasm_bindgen_futures::spawn_local(async move {
            match persistence::delete_project(&project_id).await {
                Ok(()) => {
                    let _ = asset_storage::delete_project_assets(&project_id).await;
                    if current_project_id.get().as_deref() == Some(project_id.as_str()) {
                        set_current_project_id.set(None);
                    }
                    set_project_status.set(format!("Deleted project {project_id}"));
                    if let Ok(projects) = persistence::list_projects().await {
                        set_saved_projects.set(projects)
                    }
                }
                Err(e) => set_project_status.set(format!("Delete failed: {e}")),
            }
        });
    };
    let on_export_archive = move |_| {
        wasm_bindgen_futures::spawn_local(async move {
            let Some(project_id) = current_project_id.get() else {
                set_project_status.set("Save the project before exporting an archive".into());
                return;
            };
            let loaded = match persistence::load_project(&project_id).await {
                Ok(loaded) => loaded,
                Err(e) => {
                    set_project_status.set(format!("Archive export failed: {e}"));
                    return;
                }
            };
            // Remap stored files (keyed by file name) to the archive layout
            // `captures/<capture-id>/<file-name>`.
            let paths: Vec<String> = loaded
                .manifest
                .captures
                .iter()
                .map(|capture| format!("captures/{}/{}", capture.id, capture.file_name))
                .collect();
            let mut archive_files: Vec<img2mesh_core::ArchiveFile<'_>> = Vec::new();
            let mut missing = Vec::new();
            for (capture, path) in loaded.manifest.captures.iter().zip(paths.iter()) {
                match loaded
                    .files
                    .iter()
                    .find(|(stored_path, _)| stored_path == &capture.file_name)
                {
                    Some((_, bytes)) => {
                        archive_files.push(img2mesh_core::ArchiveFile { path, bytes })
                    }
                    None => missing.push(capture.file_name.clone()),
                }
            }
            if !missing.is_empty() {
                set_project_status.set(format!(
                    "Archive export failed: missing capture files: {}",
                    missing.join(", ")
                ));
                return;
            }
            match img2mesh_core::build_project_archive(&loaded.manifest, &archive_files) {
                Ok(zip_bytes) => {
                    let file_name = format!(
                        "{}-project.img2mesh.zip",
                        sanitize_file_name(Some(&loaded.manifest.name))
                            .unwrap_or_else(|| "img2mesh".into())
                    );
                    match download_bytes(&file_name, &zip_bytes) {
                        Ok(()) => set_project_status.set(format!(
                            "Exported archive: {file_name} ({} bytes)",
                            zip_bytes.len()
                        )),
                        Err(e) => set_project_status.set(format!("Archive download failed: {e}")),
                    }
                }
                Err(e) => set_project_status.set(format!("Archive export failed: {e}")),
            }
        });
    };
    let on_import_archive_changed = move |event: Event| {
        let Some(input) = event
            .target()
            .and_then(|target| target.dyn_into::<HtmlInputElement>().ok())
        else {
            return;
        };
        let Some(file) = input.files().and_then(|files| files.item(0)) else {
            return;
        };
        let file_name = file.name();
        wasm_bindgen_futures::spawn_local(async move {
            let bytes = match wasm_bindgen_futures::JsFuture::from(file.array_buffer()).await {
                Ok(array_buffer) => js_sys::Uint8Array::new(&array_buffer).to_vec(),
                Err(_) => {
                    set_project_status.set(format!("Import failed: could not read {file_name}"));
                    return;
                }
            };
            let archive = match img2mesh_core::read_project_archive(&bytes) {
                Ok(archive) => archive,
                Err(e) => {
                    set_project_status.set(format!("Import failed: {file_name}: {e}"));
                    return;
                }
            };
            // Import as a new project with a fresh ID so archives never
            // overwrite an existing project silently.
            let project_id = format!("project-{}", js_sys::Date::now() as i64);
            let mut manifest = archive.manifest.clone();
            manifest.project_id = project_id.clone();
            // IndexedDB stores files keyed by file name (what the reopen
            // handler expects); archive paths are remapped back here.
            let mut files: Vec<(String, Vec<u8>)> = Vec::new();
            for capture in &manifest.captures {
                match archive.captures.get(&capture.id) {
                    Some(capture_bytes) => {
                        files.push((capture.file_name.clone(), capture_bytes.clone()))
                    }
                    None => {
                        set_project_status.set(format!(
                            "Import failed: capture {} has no stored file",
                            capture.id
                        ));
                        return;
                    }
                }
            }
            if let Err(e) = persistence::save_project(&manifest, &files).await {
                set_project_status.set(format!("Import failed to save: {e}"));
                return;
            }
            // Mirror the captures into OPFS asset storage.
            let mut stored = 0;
            for capture in &manifest.captures {
                if let Some(capture_bytes) = archive.captures.get(&capture.id)
                    && asset_storage::write_asset(&project_id, capture_bytes)
                        .await
                        .is_ok()
                {
                    stored += 1;
                }
            }
            // Load the imported captures into the working set.
            let mut decoded = Vec::new();
            let mut names = Vec::new();
            let mut decode_errors = Vec::new();
            for (name, capture_bytes) in &files {
                match decode_image(capture_bytes) {
                    Ok(img) => {
                        decoded.push(img);
                        names.push(name.clone());
                    }
                    Err(e) => decode_errors.push(format!("{name}: {e}")),
                }
            }
            set_current_project_id.set(Some(project_id.clone()));
            set_project_name.set(manifest.name.clone());
            set_decoded_images.set(decoded.clone());
            set_decoded_names.set(names.clone());
            set_capture_names.set(names);
            set_image_decode_status.set(format!(
                "Imported {} image(s) from {file_name}",
                decoded.len()
            ));
            let mut status = format!(
                "Imported: {} ({} captures, {stored} asset(s) stored)",
                manifest.name,
                manifest.captures.len()
            );
            if !decode_errors.is_empty() {
                status.push_str(&format!(" Decode errors: {}.", decode_errors.join(", ")));
            }
            set_project_status.set(status);
            if let Ok(projects) = persistence::list_projects().await {
                set_saved_projects.set(projects)
            }
            if let Ok(quota) = asset_storage::inspect_storage().await {
                set_storage_quota.set(Some(quota))
            }
        });
    };
    let on_save_assets = move |_| {
        wasm_bindgen_futures::spawn_local(async move {
            let project_id = match current_project_id.get() {
                Some(id) => id,
                None => {
                    set_asset_status.set("Save the project first to get a project ID".into());
                    return;
                }
            };
            let decoded = decoded_images.get();
            if decoded.is_empty() {
                set_asset_status.set("No decoded capture images to store".into());
                return;
            }
            let mut saved = 0;
            for img in &decoded {
                match asset_storage::write_asset(&project_id, &img.original_bytes).await {
                    Ok(hash) => {
                        saved += 1;
                        set_asset_status.set(format!("Stored capture as {hash}"));
                    }
                    Err(e) => {
                        set_asset_status.set(format!("Failed to store capture: {e}"));
                        return;
                    }
                }
            }
            if let Ok(quota) = asset_storage::inspect_storage().await {
                set_storage_quota.set(Some(quota))
            }
            set_asset_status.set(format!("Stored {saved} asset(s) for project {project_id}"));
        });
    };
    let on_inspect_storage = move |_| {
        wasm_bindgen_futures::spawn_local(async move {
            match asset_storage::inspect_storage().await {
                Ok(quota) => {
                    set_storage_quota.set(Some(quota.clone()));
                    set_asset_status.set(format!(
                        "{} asset(s) in {} project(s), {} used",
                        quota.asset_count,
                        quota.project_count,
                        format_bytes(quota.used_bytes)
                    ));
                }
                Err(e) => set_asset_status.set(format!("Storage inspection failed: {e}")),
            }
            if let Ok(estimate) = asset_storage::storage_estimate().await {
                set_storage_estimate.set(Some(estimate));
            }
        });
    };
    let on_list_assets = move |_| {
        wasm_bindgen_futures::spawn_local(async move {
            let project_id = match current_project_id.get() {
                Some(id) => id,
                None => {
                    set_asset_status.set("Save the project first to get a project ID".into());
                    return;
                }
            };
            match asset_storage::list_assets(&project_id).await {
                Ok(hashes) => {
                    set_asset_list.set(hashes.clone());
                    set_asset_status
                        .set(format!("{} asset(s) stored for {project_id}", hashes.len()));
                }
                Err(e) => set_asset_status.set(format!("List failed: {e}")),
            }
        });
    };
    let on_delete_asset = move |hash: String| {
        wasm_bindgen_futures::spawn_local(async move {
            let project_id = match current_project_id.get() {
                Some(id) => id,
                None => return,
            };
            match asset_storage::delete_asset(&project_id, &hash).await {
                Ok(true) => {
                    set_asset_status.set(format!("Deleted asset {hash}"));
                    if let Ok(hashes) = asset_storage::list_assets(&project_id).await {
                        set_asset_list.set(hashes)
                    }
                }
                Ok(false) => set_asset_status.set(format!("Asset {hash} not found")),
                Err(e) => set_asset_status.set(format!("Delete failed: {e}")),
            }
        });
    };
    let on_verify_assets = move |_| {
        wasm_bindgen_futures::spawn_local(async move {
            let project_id = match current_project_id.get() {
                Some(id) => id,
                None => {
                    set_asset_status.set("Save the project first to get a project ID".into());
                    return;
                }
            };
            let mut hashes = asset_list.get();
            if hashes.is_empty() {
                // Verify is self-sufficient: list the project's assets first
                // instead of requiring a separate List assets click.
                match asset_storage::list_assets(&project_id).await {
                    Ok(listed) => {
                        set_asset_list.set(listed.clone());
                        hashes = listed;
                    }
                    Err(e) => {
                        set_asset_status.set(format!("List failed: {e}"));
                        return;
                    }
                }
            }
            if hashes.is_empty() {
                set_asset_status.set("No assets stored for this project".into());
                return;
            }
            let mut ok = 0;
            let mut problems = Vec::new();
            for hash in &hashes {
                match asset_storage::read_asset(&project_id, hash).await {
                    Ok(Some(bytes)) => {
                        if img2mesh_core::content_hash(&bytes) == *hash {
                            ok += 1;
                        } else {
                            problems.push(format!("{hash} (hash mismatch)"));
                        }
                    }
                    Ok(None) => problems.push(format!("{hash} (missing)")),
                    Err(e) => problems.push(format!("{hash} ({e})")),
                }
            }
            if problems.is_empty() {
                set_asset_status.set(format!("Verified {ok} asset(s): all hashes match"));
            } else {
                set_asset_status.set(format!(
                    "Verified {ok} asset(s); problems: {}",
                    problems.join(", ")
                ));
            }
        });
    };

    // Initialize viewer when tab is selected
    let on_viewer_tab_selected = move |_| {
        if !viewer_initialized.get() {
            wasm_bindgen_futures::spawn_local(async move {
                set_viewer_status.set("Initializing Three.js viewer…".to_string());

                // Initialize viewer (loads Three.js ES module internally)
                match viewer_adapter::ThreeJsViewer::new("viewer-canvas").await {
                    Ok(viewer) => {
                        VIEWER_HANDLE.with(|h| *h.borrow_mut() = Some(viewer));
                        set_viewer_initialized.set(true);
                        // Drain models imported before initialization.
                        let pending = PENDING_MODELS.with(|p| std::mem::take(&mut *p.borrow_mut()));
                        let mut loaded = 0usize;
                        let mut errors = Vec::new();
                        VIEWER_HANDLE.with(|h| {
                            if let Some(viewer) = h.borrow_mut().as_mut() {
                                for (name, bytes, mtl) in &pending {
                                    match load_model_bytes(viewer, bytes, name, mtl) {
                                        Ok(()) => loaded += 1,
                                        Err(e) => errors.push(format!("{name}: {e}")),
                                    }
                                }
                            }
                        });
                        let mut status = "Viewer initialized.".to_string();
                        if loaded > 0 {
                            status.push_str(&format!(" Loaded {loaded} queued model(s)."));
                        }
                        if !errors.is_empty() {
                            status.push_str(&format!(" Errors: {}.", errors.join(", ")));
                        }
                        if let Some(caps) = VIEWER_HANDLE
                            .with(|h| h.borrow().as_ref().and_then(|v| v.get_capabilities().ok()))
                        {
                            status.push_str(&format!(
                                " WebGL2: {}, WebGPU: {}, max texture {}px.",
                                if caps.webgl2 { "yes" } else { "no" },
                                if caps.webgpu { "yes" } else { "no" },
                                caps.max_texture_size
                            ));
                        }
                        set_viewer_status.set(status);
                    }
                    Err(e) => {
                        set_viewer_status.set(format!("Viewer initialization failed: {e}"));
                    }
                }
            });
        }
    };
    let on_cancel_reconstruction = move |_| {
        CANCEL_FLAG.with(|f| f.set(true));
        set_reconstruction_status.set("Cancelling reconstruction…".to_string());
    };
    let on_export_mesh = move |_| {
        let Some(mesh) = reconstruction_mesh.get() else {
            set_export_status.set(Some("No reconstructed mesh to export yet".to_string()));
            return;
        };
        let obj = img2mesh_core::artifact_io::export_mesh_obj(&mesh);
        let file_name = format!(
            "{}-mesh.obj",
            sanitize_file_name(Some(&project_name.get())).unwrap_or_else(|| "img2mesh".into())
        );
        match download_bytes(&file_name, obj.as_bytes()) {
            Ok(()) => set_export_status.set(Some(format!(
                "Exported {} vertices / {} triangles as {file_name}",
                mesh.vertices.len(),
                mesh.triangles.len()
            ))),
            Err(e) => set_export_status.set(Some(format!("Mesh export failed: {e}"))),
        }
    };
    let on_export_mesh_glb = move |_| {
        let Some(mesh) = reconstruction_mesh.get() else {
            set_export_status.set(Some("No reconstructed mesh to export yet".to_string()));
            return;
        };
        let glb = img2mesh_core::artifact_io::export_mesh_glb(&mesh);
        let file_name = format!(
            "{}-mesh.glb",
            sanitize_file_name(Some(&project_name.get())).unwrap_or_else(|| "img2mesh".into())
        );
        match download_bytes(&file_name, &glb) {
            Ok(()) => set_export_status.set(Some(format!(
                "Exported {} vertices / {} triangles as {file_name}",
                mesh.vertices.len(),
                mesh.triangles.len()
            ))),
            Err(e) => set_export_status.set(Some(format!("GLB export failed: {e}"))),
        }
    };
    let on_export_point_cloud = move |_| {
        let Some(cloud) = reconstruction_point_cloud.get() else {
            set_export_status.set(Some("No dense point cloud to export yet".to_string()));
            return;
        };
        let ply = img2mesh_core::artifact_io::export_point_cloud_ply(&cloud);
        let file_name = format!(
            "{}-cloud.ply",
            sanitize_file_name(Some(&project_name.get())).unwrap_or_else(|| "img2mesh".into())
        );
        match download_bytes(&file_name, &ply) {
            Ok(()) => set_export_status.set(Some(format!(
                "Exported {} points as {file_name}",
                cloud.positions.len()
            ))),
            Err(e) => set_export_status.set(Some(format!("Point cloud export failed: {e}"))),
        }
    };
    let on_export_splat = move |_| {
        let Some(cloud) = reconstruction_point_cloud.get() else {
            set_export_status.set(Some("No dense point cloud to export yet".to_string()));
            return;
        };
        // Convert dense point cloud to splat cloud with uniform scale.
        let splat_cloud = img2mesh_core::gaussian_splat::GaussianSplatCloud {
            splats: cloud
                .positions
                .iter()
                .enumerate()
                .map(|(i, pos)| img2mesh_core::gaussian_splat::GaussianSplat {
                    position: [pos[0] as f32, pos[1] as f32, pos[2] as f32],
                    scale: [0.01, 0.01, 0.01],
                    rotation: [1.0, 0.0, 0.0, 0.0],
                    color: cloud
                        .colors
                        .get(i)
                        .map(|c| [c[0], c[1], c[2]])
                        .unwrap_or([0.8, 0.8, 0.8]),
                    opacity: 1.0,
                })
                .collect(),
            coordinate_frame: cloud.coordinate_frame.clone(),
            bounding_box: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        };
        let splat_data = img2mesh_core::gaussian_splat::export_splat_bytes(&splat_cloud);
        let file_name = format!(
            "{}-splat.splat",
            sanitize_file_name(Some(&project_name.get())).unwrap_or_else(|| "img2mesh".into())
        );
        match download_bytes(&file_name, &splat_data) {
            Ok(()) => set_export_status.set(Some(format!(
                "Exported {} splats as {file_name}",
                splat_cloud.splats.len()
            ))),
            Err(e) => set_export_status.set(Some(format!("Splat export failed: {e}"))),
        }
    };
    // Fit a transform from the GCP observations and report residuals.
    let on_georef_fit = move |_| {
        let json = georef_gcps_json.get();
        let observations = match parse_georef_gcps(&json) {
            Ok(observations) => observations,
            Err(e) => {
                set_georef_status.set(Some(format!("Fit failed: {e}")));
                return;
            }
        };
        let transform_type = match georef_transform_type.get().as_str() {
            "helmert" => img2mesh_core::geospatial::TransformType::Helmert,
            _ => img2mesh_core::geospatial::TransformType::Affine,
        };
        // Optional target EPSG: convert GCP target positions from WGS84
        // (4326) into the target CRS before fitting.
        let target_epsg = georef_target_epsg.get().trim().parse::<u32>().ok();
        let target_crs = match target_epsg {
            Some(4326) | None => img2mesh_core::geospatial::CoordinateReferenceSystem {
                epsg_code: target_epsg,
                name: "Target frame".to_string(),
                crs_type: img2mesh_core::geospatial::CrsType::Geographic,
                wkt: None,
                proj_string: None,
            },
            Some(code) => img2mesh_core::geospatial::CoordinateReferenceSystem {
                epsg_code: Some(code),
                name: format!("EPSG:{code}"),
                crs_type: img2mesh_core::geospatial::CrsType::Projected,
                wkt: None,
                proj_string: None,
            },
        };
        let wgs84 = img2mesh_core::geospatial::CoordinateReferenceSystem {
            epsg_code: Some(4326),
            name: "WGS 84".to_string(),
            crs_type: img2mesh_core::geospatial::CrsType::Geographic,
            wkt: None,
            proj_string: None,
        };
        let observations = if target_crs.epsg_code.is_some() && target_crs.epsg_code != Some(4326) {
            match observations
                .iter()
                .map(|observation| {
                    let converted = img2mesh_core::geospatial::convert_crs_point(
                        observation.target_position,
                        &wgs84,
                        &target_crs,
                    )?;
                    Ok(img2mesh_core::geospatial::GcpObservation {
                        target_position: converted,
                        ..observation.clone()
                    })
                })
                .collect::<Result<Vec<_>, String>>()
            {
                Ok(converted) => converted,
                Err(e) => {
                    set_georef_status.set(Some(format!("CRS conversion failed: {e}")));
                    return;
                }
            }
        } else {
            observations
        };
        let parameters = match img2mesh_core::geospatial::fit_transform_parameters_weighted(
            &observations,
            transform_type,
        ) {
            Ok(parameters) => parameters,
            Err(e) => {
                set_georef_status.set(Some(format!("Fit failed: {e}")));
                return;
            }
        };
        let transform = img2mesh_core::geospatial::GeoreferencingTransform {
            source_crs: img2mesh_core::geospatial::CoordinateReferenceSystem {
                epsg_code: None,
                name: "Reconstruction frame".to_string(),
                crs_type: img2mesh_core::geospatial::CrsType::Local,
                wkt: None,
                proj_string: None,
            },
            target_crs,
            transform_type,
            parameters,
            residual_error_m: None,
        };
        match img2mesh_core::geospatial::compute_gcp_residuals(&transform, &observations) {
            Ok(report) => {
                set_georef_status.set(Some(format!(
                    "Fitted {} transform over {} GCPs: RMS {:.4}, max {:.4}",
                    georef_transform_type.get(),
                    report.point_count,
                    report.rms,
                    report.max
                )));
                set_georef_fitted.set(Some(transform));
            }
            Err(e) => set_georef_status.set(Some(format!("Residual computation failed: {e}"))),
        }
    };
    // Apply the fitted transform to the reconstruction point cloud.
    let on_georef_apply = move |_| {
        let transform = match georef_fitted.get() {
            Some(transform) => transform,
            None => {
                set_georef_status.set(Some("Fit a transform first".to_string()));
                return;
            }
        };
        let cloud = match reconstruction_point_cloud.get() {
            Some(cloud) => cloud,
            None => {
                set_georef_status.set(Some("Run reconstruction first".to_string()));
                return;
            }
        };
        match img2mesh_core::geospatial::transform_point_cloud(&transform, &cloud) {
            Ok(georeferenced) => {
                set_reconstruction_point_cloud.set(Some(georeferenced.clone()));
                VIEWER_HANDLE.with(|h| {
                    if let Some(viewer) = h.borrow_mut().as_mut() {
                        match viewer
                            .load_point_cloud_data(&georeferenced.positions, &georeferenced.colors)
                        {
                            Ok(()) => set_viewer_status
                                .set("Georeferenced point cloud loaded.".to_string()),
                            Err(e) => set_viewer_status
                                .set(format!("Failed to load georeferenced cloud: {e}")),
                        }
                    }
                });
                set_georef_status.set(Some(format!(
                    "Applied {} transform to {} points",
                    georef_transform_type.get(),
                    georeferenced.positions.len()
                )));
            }
            Err(e) => set_georef_status.set(Some(format!("Transform failed: {e}"))),
        }
    };
    let on_reset_camera = move |_| {
        VIEWER_HANDLE.with(|h| {
            if let Some(viewer) = h.borrow_mut().as_mut() {
                viewer.reset_camera();
                set_viewer_status.set("Camera reset to default position.".to_string());
            }
        });
    };
    let on_frame_asset = move |_| {
        VIEWER_HANDLE.with(|h| {
            if let Some(viewer) = h.borrow_mut().as_mut() {
                viewer.frame_asset();
                set_viewer_status.set("Camera framed to fit current asset.".to_string());
            }
        });
    };
    // The viewer panel stays mounted (hidden via CSS) so the canvas element
    // the renderer is bound to survives tab switches. Re-sync the drawing
    // buffer whenever the panel becomes visible again.
    Effect::new(move |_| {
        if workspace_tab.get() == "viewer" {
            VIEWER_HANDLE.with(|h| {
                if let Some(viewer) = h.borrow_mut().as_mut() {
                    viewer.sync_size();
                }
            });
        }
    });

    // Run full reconstruction pipeline
    let on_run_reconstruction = move |_| {
        CANCEL_FLAG.with(|f| f.set(false));
        set_reconstruction_running.set(true);
        set_reconstruction_progress.set(0.0);
        wasm_bindgen_futures::spawn_local(async move {
            set_reconstruction_status.set("Running reconstruction pipeline…".to_string());

            // Cooperative cancellation between stages.
            if CANCEL_FLAG.with(|f| f.get()) {
                set_reconstruction_status.set("Reconstruction cancelled.".to_string());
                set_reconstruction_running.set(false);
                return;
            }

            // Get decoded images
            let decoded = decoded_images.get();
            if decoded.is_empty() {
                set_reconstruction_status
                    .set("No images decoded. Please select images first.".to_string());
                set_reconstruction_running.set(false);
                return;
            }

            // Convert to image::DynamicImage for processing
            let mut images = Vec::new();
            for img in &decoded {
                match image::load_from_memory(&img.original_bytes) {
                    Ok(dynamic_img) => {
                        images.push((img.content_hash.clone(), dynamic_img));
                    }
                    Err(e) => {
                        set_reconstruction_status.set(format!("Failed to load image: {}", e));
                        set_reconstruction_running.set(false);
                        return;
                    }
                }
            }

            // Step 1: Capture QA
            if CANCEL_FLAG.with(|f| f.get()) {
                set_reconstruction_status.set("Reconstruction cancelled.".to_string());
                set_reconstruction_running.set(false);
                return;
            }
            set_reconstruction_status.set("Running capture QA…".to_string());
            set_reconstruction_progress.set(1.0 / 6.0);
            let qa_settings = img2mesh_core::reconstruction::CaptureQaSettings::default();
            match img2mesh_core::capture_qa::analyze_captures(&images, &qa_settings) {
                Ok(results) => {
                    let result_count = results.len();
                    set_reconstruction_qa_results.set(results);
                    set_reconstruction_status.set(format!(
                        "Capture QA complete: {} images analyzed",
                        result_count
                    ));
                }
                Err(e) => {
                    set_reconstruction_status.set(format!("Capture QA failed: {}", e));
                    set_reconstruction_running.set(false);
                    return;
                }
            }

            // Step 2: Feature extraction
            if CANCEL_FLAG.with(|f| f.get()) {
                set_reconstruction_status.set("Reconstruction cancelled.".to_string());
                set_reconstruction_running.set(false);
                return;
            }
            set_reconstruction_status.set("Extracting features…".to_string());
            set_reconstruction_progress.set(2.0 / 6.0);
            let feature_settings =
                img2mesh_core::reconstruction::FeatureExtractionSettings::default();
            let mut features = Vec::new();
            for (image_id, img) in &images {
                match img2mesh_core::sfm::extract_features(image_id, img, &feature_settings) {
                    Ok(feature_result) => features.push(feature_result),
                    Err(e) => {
                        set_reconstruction_status.set(format!("Feature extraction failed: {}", e));
                        set_reconstruction_running.set(false);
                        return;
                    }
                }
            }

            // Step 3: Feature matching
            if CANCEL_FLAG.with(|f| f.get()) {
                set_reconstruction_status.set("Reconstruction cancelled.".to_string());
                set_reconstruction_running.set(false);
                return;
            }
            set_reconstruction_status.set("Matching features…".to_string());
            set_reconstruction_progress.set(3.0 / 6.0);
            let mut matches = Vec::new();
            for i in 0..features.len() {
                for j in (i + 1)..features.len() {
                    match img2mesh_core::sfm::match_features(&features[i], &features[j]) {
                        Ok(match_result) => matches.push(match_result),
                        Err(e) => {
                            set_reconstruction_status
                                .set(format!("Feature matching failed: {}", e));
                            set_reconstruction_running.set(false);
                            return;
                        }
                    }
                }
            }

            // Step 4: SfM
            if CANCEL_FLAG.with(|f| f.get()) {
                set_reconstruction_status.set("Reconstruction cancelled.".to_string());
                set_reconstruction_running.set(false);
                return;
            }
            set_reconstruction_status.set("Running SfM…".to_string());
            set_reconstruction_progress.set(4.0 / 6.0);
            let sfm_settings = img2mesh_core::reconstruction::SfMSettings::default();
            match img2mesh_core::sfm::run_sfm(&features, &matches, &sfm_settings) {
                Ok(sfm_result) => {
                    let registered_count = sfm_result.registered_image_count;
                    set_reconstruction_sfm_result.set(Some(sfm_result));
                    set_reconstruction_status.set(format!(
                        "SfM complete: {} cameras registered",
                        registered_count
                    ));
                }
                Err(e) => {
                    set_reconstruction_status.set(format!("SfM failed: {}", e));
                    set_reconstruction_running.set(false);
                    return;
                }
            }

            // Step 5: Dense reconstruction
            if CANCEL_FLAG.with(|f| f.get()) {
                set_reconstruction_status.set("Reconstruction cancelled.".to_string());
                set_reconstruction_running.set(false);
                return;
            }
            set_reconstruction_status.set("Running dense reconstruction…".to_string());
            set_reconstruction_progress.set(5.0 / 6.0);
            let dense_settings =
                img2mesh_core::reconstruction::DenseReconstructionSettings::default();
            let mut depth_maps = Vec::new();
            for (image_id, img) in &images {
                match img2mesh_core::dense_reconstruction::estimate_depth(
                    image_id,
                    img,
                    &dense_settings,
                ) {
                    Ok(depth_map) => depth_maps.push(depth_map),
                    Err(e) => {
                        set_reconstruction_status.set(format!("Depth estimation failed: {}", e));
                        set_reconstruction_running.set(false);
                        return;
                    }
                }
            }

            match img2mesh_core::dense_reconstruction::run_dense_reconstruction(
                &depth_maps,
                &dense_settings,
            ) {
                Ok(point_cloud) => {
                    let point_count = point_cloud.positions.len();
                    set_reconstruction_point_cloud.set(Some(point_cloud));
                    set_reconstruction_status.set(format!(
                        "Dense reconstruction complete: {} points",
                        point_count
                    ));
                }
                Err(e) => {
                    set_reconstruction_status.set(format!("Dense reconstruction failed: {}", e));
                    set_reconstruction_running.set(false);
                    return;
                }
            }

            // Step 6: Mesh generation
            if CANCEL_FLAG.with(|f| f.get()) {
                set_reconstruction_status.set("Reconstruction cancelled.".to_string());
                set_reconstruction_running.set(false);
                return;
            }
            set_reconstruction_status.set("Generating mesh…".to_string());
            set_reconstruction_progress.set(5.5 / 6.0);
            let mesh_settings =
                img2mesh_core::reconstruction::SurfaceReconstructionSettings::default();
            if let Some(point_cloud) = reconstruction_point_cloud.get() {
                match img2mesh_core::mesh_generation::generate_mesh(&point_cloud, &mesh_settings) {
                    Ok(mesh) => {
                        let vertex_count = mesh.vertices.len();
                        let triangle_count = mesh.triangles.len();
                        set_reconstruction_mesh.set(Some(mesh));
                        set_reconstruction_status.set(format!(
                            "Mesh generation complete: {} vertices, {} triangles",
                            vertex_count, triangle_count
                        ));
                    }
                    Err(e) => {
                        set_reconstruction_status.set(format!("Mesh generation failed: {}", e));
                        set_reconstruction_running.set(false);
                        return;
                    }
                }
            }

            set_reconstruction_running.set(false);
            set_reconstruction_progress.set(1.0);
            set_reconstruction_status.set("Reconstruction pipeline complete!".to_string());
        });
    };

    // Run capture QA only
    let on_run_capture_qa = move |_| {
        if reconstruction_running.get() {
            return;
        }
        set_reconstruction_running.set(true);
        wasm_bindgen_futures::spawn_local(async move {
            set_reconstruction_status.set("Running capture QA…".to_string());

            let decoded = decoded_images.get();
            if decoded.is_empty() {
                set_reconstruction_status
                    .set("No images decoded. Please select images first.".to_string());
                set_reconstruction_running.set(false);
                return;
            }

            let mut images = Vec::new();
            for img in &decoded {
                match image::load_from_memory(&img.original_bytes) {
                    Ok(dynamic_img) => {
                        images.push((img.content_hash.clone(), dynamic_img));
                    }
                    Err(e) => {
                        set_reconstruction_status.set(format!("Failed to load image: {}", e));
                        set_reconstruction_running.set(false);
                        return;
                    }
                }
            }

            let qa_settings = img2mesh_core::reconstruction::CaptureQaSettings::default();
            match img2mesh_core::capture_qa::analyze_captures(&images, &qa_settings) {
                Ok(results) => {
                    let result_count = results.len();
                    set_reconstruction_qa_results.set(results);
                    set_reconstruction_status.set(format!(
                        "Capture QA complete: {} images analyzed",
                        result_count
                    ));
                }
                Err(e) => {
                    set_reconstruction_status.set(format!("Capture QA failed: {}", e));
                }
            }
            set_reconstruction_running.set(false);
        });
    };

    // Run SfM only
    let on_run_sfm = move |_| {
        if reconstruction_running.get() {
            return;
        }
        set_reconstruction_running.set(true);
        wasm_bindgen_futures::spawn_local(async move {
            set_reconstruction_status.set("Running SfM…".to_string());

            let decoded = decoded_images.get();
            if decoded.is_empty() {
                set_reconstruction_status
                    .set("No images decoded. Please select images first.".to_string());
                set_reconstruction_running.set(false);
                return;
            }

            let mut images = Vec::new();
            for img in &decoded {
                match image::load_from_memory(&img.original_bytes) {
                    Ok(dynamic_img) => {
                        images.push((img.content_hash.clone(), dynamic_img));
                    }
                    Err(e) => {
                        set_reconstruction_status.set(format!("Failed to load image: {}", e));
                        set_reconstruction_running.set(false);
                        return;
                    }
                }
            }

            // Feature extraction
            let feature_settings =
                img2mesh_core::reconstruction::FeatureExtractionSettings::default();
            let mut features = Vec::new();
            for (image_id, img) in &images {
                match img2mesh_core::sfm::extract_features(image_id, img, &feature_settings) {
                    Ok(feature_result) => features.push(feature_result),
                    Err(e) => {
                        set_reconstruction_status.set(format!("Feature extraction failed: {}", e));
                        set_reconstruction_running.set(false);
                        return;
                    }
                }
            }

            // Feature matching
            let mut matches = Vec::new();
            for i in 0..features.len() {
                for j in (i + 1)..features.len() {
                    match img2mesh_core::sfm::match_features(&features[i], &features[j]) {
                        Ok(match_result) => matches.push(match_result),
                        Err(e) => {
                            set_reconstruction_status
                                .set(format!("Feature matching failed: {}", e));
                            set_reconstruction_running.set(false);
                            return;
                        }
                    }
                }
            }

            // SfM
            let sfm_settings = img2mesh_core::reconstruction::SfMSettings::default();
            match img2mesh_core::sfm::run_sfm(&features, &matches, &sfm_settings) {
                Ok(sfm_result) => {
                    let registered_count = sfm_result.registered_image_count;
                    set_reconstruction_sfm_result.set(Some(sfm_result));
                    set_reconstruction_status.set(format!(
                        "SfM complete: {} cameras registered",
                        registered_count
                    ));
                }
                Err(e) => {
                    set_reconstruction_status.set(format!("SfM failed: {}", e));
                }
            }
            set_reconstruction_running.set(false);
        });
    };

    // Load fixture assets into viewer
    let on_load_fixture = move |fixture_name: &'static str| {
        // Embed fixture data at compile time
        let fixture_data: &[u8] = match fixture_name {
            "tetrahedron.glb" => include_bytes!("../../../examples/fixtures/tetrahedron.glb"),
            "point-grid.ply" => include_bytes!("../../../examples/fixtures/point-grid.ply"),
            "splat-cluster.ply" => include_bytes!("../../../examples/fixtures/splat-cluster.ply"),
            _ => {
                set_viewer_status.set(format!("Unknown fixture: {fixture_name}"));
                return;
            }
        };

        VIEWER_HANDLE.with(|h| {
            if let Some(viewer) = h.borrow_mut().as_mut() {
                set_viewer_status.set(format!("Loading fixture: {fixture_name}…"));
                match load_model_bytes(viewer, fixture_data, fixture_name, &[]) {
                    Ok(()) => set_viewer_status.set(format!("Loaded fixture: {fixture_name}")),
                    Err(e) => set_viewer_status.set(format!("Failed to load fixture: {e}")),
                }
            } else {
                PENDING_MODELS.with(|p| {
                    p.borrow_mut()
                        .push((fixture_name.to_string(), fixture_data.to_vec(), Vec::new()))
                });
                set_viewer_status.set(format!(
                    "Viewer not initialized. Queued fixture {fixture_name}; click 'Initialize viewer'."
                ));
            }
        });
    };

    // Load reconstruction results into viewer
    let on_load_reconstruction_to_viewer = move |_| {
        VIEWER_HANDLE.with(|h| {
            if let Some(viewer) = h.borrow_mut().as_mut() {
                // Try mesh first, then point cloud
                if let Some(mesh) = reconstruction_mesh.get() {
                    set_viewer_status.set("Loading reconstruction mesh…".to_string());
                    let obj = img2mesh_core::artifact_io::export_mesh_obj(&mesh);
                    let handle = img2mesh_core::viewer::ViewerAssetHandle {
                        asset_id: "reconstruction-mesh".to_string(),
                        kind: img2mesh_core::viewer::ViewerAssetKind::Mesh,
                        source: obj,
                        display_name: Some("Reconstruction Mesh".to_string()),
                    };
                    match viewer.load_mesh(&handle) {
                        Ok(()) => set_viewer_status.set("Reconstruction mesh loaded.".to_string()),
                        Err(e) => set_viewer_status.set(format!("Failed to load mesh: {e}")),
                    }
                } else if let Some(cloud) = reconstruction_point_cloud.get() {
                    set_viewer_status.set("Loading reconstruction point cloud…".to_string());
                    match viewer.load_point_cloud_data(&cloud.positions, &cloud.colors) {
                        Ok(()) => {
                            set_viewer_status.set("Reconstruction point cloud loaded.".to_string())
                        }
                        Err(e) => set_viewer_status.set(format!("Failed to load point cloud: {e}")),
                    }
                } else {
                    set_viewer_status.set(
                        "No reconstruction results available. Run reconstruction first."
                            .to_string(),
                    );
                }
            } else {
                set_viewer_status
                    .set("Viewer not initialized. Click 'Initialize viewer' first.".to_string());
            }
        });
    };

    // Update viewer settings from UI controls
    let on_update_viewer_settings = move |_| {
        VIEWER_HANDLE.with(|h| {
            if let Some(viewer) = h.borrow_mut().as_mut() {
                // Read settings from DOM
                let bg_color_input = web_sys::window()
                    .and_then(|w| w.document())
                    .and_then(|d| d.get_element_by_id("viewer-bg-color"))
                    .and_then(|e| e.dyn_into::<web_sys::HtmlInputElement>().ok());
                let show_grid_input = web_sys::window()
                    .and_then(|w| w.document())
                    .and_then(|d| d.get_element_by_id("viewer-show-grid"))
                    .and_then(|e| e.dyn_into::<web_sys::HtmlInputElement>().ok());
                let show_axes_input = web_sys::window()
                    .and_then(|w| w.document())
                    .and_then(|d| d.get_element_by_id("viewer-show-axes"))
                    .and_then(|e| e.dyn_into::<web_sys::HtmlInputElement>().ok());

                let mut settings = img2mesh_core::viewer::SceneSettings::default();

                // Parse background color (hex format: #rrggbb)
                if let Some(input) = bg_color_input {
                    let hex = input.value();
                    if hex.len() == 7
                        && hex.starts_with('#')
                        && let Ok(r) = u8::from_str_radix(&hex[1..3], 16)
                        && let Ok(g) = u8::from_str_radix(&hex[3..5], 16)
                        && let Ok(b) = u8::from_str_radix(&hex[5..7], 16)
                    {
                        settings.background_color =
                            [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0];
                    }
                }

                if let Some(input) = show_grid_input {
                    settings.show_grid = input.checked();
                }
                if let Some(input) = show_axes_input {
                    settings.show_axes = input.checked();
                }

                match viewer.update_settings(&settings) {
                    Ok(()) => set_viewer_status.set("Viewer settings updated.".to_string()),
                    Err(e) => set_viewer_status.set(format!("Failed to update settings: {e}")),
                }
            }
        });
    };

    // Load relief mesh into viewer
    let on_load_relief_to_viewer = move |_| {
        if let Some(mesh) = relief_mesh.get() {
            VIEWER_HANDLE.with(|h| {
                if let Some(viewer) = h.borrow_mut().as_mut() {
                    set_viewer_status.set("Loading relief mesh into viewer…".to_string());

                    // Convert mesh to viewer asset handle
                    let handle = img2mesh_core::viewer::ViewerAssetHandle {
                        asset_id: "relief-mesh".to_string(),
                        kind: img2mesh_core::viewer::ViewerAssetKind::Mesh,
                        source: mesh.to_obj(),
                        display_name: Some("Relief Mesh".to_string()),
                    };

                    // Load mesh into viewer
                    match viewer.load_mesh(&handle) {
                        Ok(()) => {
                            set_viewer_status
                                .set("Mesh loaded. Use orbit controls to inspect.".to_string());
                        }
                        Err(e) => {
                            set_viewer_status.set(format!("Failed to load mesh: {e}"));
                        }
                    }
                } else {
                    set_viewer_status.set(
                        "Viewer not initialized. Click 'Initialize viewer' first.".to_string(),
                    );
                }
            });
        } else {
            set_viewer_status
                .set("No relief mesh available. Generate one in the Relief tab first.".to_string());
        }
    };

    // Report the origin storage estimate once on mount so the resource
    // indicator is populated without requiring a manual inspection.
    wasm_bindgen_futures::spawn_local(async move {
        if let Ok(estimate) = asset_storage::storage_estimate().await {
            set_storage_estimate.set(Some(estimate));
        }
    });

    // Populate the saved-project list on mount so reopening a project does
    // not require a manual refresh first.
    wasm_bindgen_futures::spawn_local(async move {
        if let Ok(projects) = persistence::list_projects().await {
            set_saved_projects.set(projects);
        }
    });

    view! {
        <section class="studio-shell">
            <div class="studio-header">
                <div><div class="eyebrow">"WORKSPACE / LOCAL PROJECT"</div><h1>"3D Studio"</h1><p>"Set up a project, add capture images or try deterministic silhouette relief."</p></div>
                <div class="studio-header-actions"><button class="button button-secondary" on:click=move |_| set_page.set(Page::Docs)>"Help & docs"</button><span class="local-pill" class:offline=move || !network_online.get()><i></i>{move || if network_online.get() { "LOCAL SESSION".to_string() } else { "OFFLINE · LOCAL SESSION".to_string() }}</span></div>
            </div>
            <div class="studio-layout" class:panels-open=move || panels_open.get()>
                <aside class="studio-sidebar">
                    <div class="panel-heading"><span>"PROJECT"</span><span class="panel-menu">"•••"</span></div>
                    <label class="field-label" for="project-name">"Project name"</label>
                    <input id="project-name" class="text-field" prop:value=move || project_name.get() on:input=move |event| set_project_name.set(event_target_value(&event)) />
                    <div class="sidebar-divider"></div>
                    <div class="panel-heading"><span>"WORKFLOW"</span><span class="count-label">{move || {
                        let step = match workspace_tab.get().as_str() {
                            "capture" => "01",
                            "reconstruct" => "02",
                            "relief" => "03",
                            "viewer" => "04",
                            _ => "01",
                        };
                        format!("{step} / 04")
                    }}</span></div>
                    <button class="workflow-item" class:workflow-active=move || workspace_tab.get() == "capture" on:click=move |_| set_workspace_tab.set("capture".into())><span class="workflow-index">"01"</span><span><b>"Capture images"</b><small>"Add photos and video frames"</small></span></button>
                    <button class="workflow-item" class:workflow-active=move || workspace_tab.get() == "reconstruct" on:click=move |_| set_workspace_tab.set("reconstruct".into())><span class="workflow-index">"02"</span><span><b>"Reconstruction"</b><small>"SfM, MVS and Image-to-3D"</small></span></button>
                    <button class="workflow-item" class:workflow-active=move || workspace_tab.get() == "relief" on:click=move |_| set_workspace_tab.set("relief".into())><span class="workflow-index">"03"</span><span><b>"Deterministic relief"</b><small>"Binary mask to OBJ mesh"</small></span></button>
                    <button class="workflow-item" class:workflow-active=move || workspace_tab.get() == "viewer" on:click=move |_| set_workspace_tab.set("viewer".into())><span class="workflow-index">"04"</span><span><b>"Inspect geometry"</b><small>"Mesh, cloud and splat viewer"</small></span></button>
                    <div class="sidebar-divider"></div>
                    <div class="panel-heading"><span>"PROJECT ACTIONS"</span></div>
                    <button class="button button-secondary" on:click=on_save_project>"Save project"</button>
                    <button class="button button-secondary" on:click=on_export_archive>"Export archive"</button>
                    <label class="button button-secondary" for="archive-input">"Import archive"</label>
                    <input id="archive-input" class="visually-hidden" type="file" accept=".zip" on:change=on_import_archive_changed />
                    <button class="button button-secondary" on:click=on_load_projects>"Refresh saved projects"</button>
                    <div class="project-status" aria-live="polite">{move || project_status.get()}</div>
                    {move || {
                        let projects = saved_projects.get();
                        if projects.is_empty() {
                            view! { <div class="empty-list"><p>"No saved projects yet."</p></div> }.into_any()
                        } else {
                            view! { <ul class="file-list">{projects.into_iter().map(|p| {
                                let project_id = p.project_id.clone();
                                let reopen_id = project_id.clone();
                                let delete_id = project_id.clone();
                                let counts =
                                    format!("{} captures · {} artifacts", p.capture_count, p.artifact_count);
                                view! {
                                    <li>
                                        <span class="file-type">"PRJ"</span>
                                        <span>{p.name}</span>
                                        <small>{counts}</small>
                                        <button class="button button-secondary" on:click=move |_| on_reopen_project(reopen_id.clone())>"Open"</button>
                                        <button class="button button-secondary" on:click=move |_| on_delete_project(delete_id.clone())>"Delete"</button>
                                    </li>
                                }
                            }).collect_view()}</ul> }.into_any()
                        }
                    }}
                    <div class="sidebar-divider"></div>
                    <div class="panel-heading"><span>"ASSET STORAGE"</span></div>
                    <button class="button button-secondary" on:click=on_save_assets>"Store capture assets"</button>
                    <button class="button button-secondary" on:click=on_list_assets>"List assets"</button>
                    <button class="button button-secondary" on:click=on_verify_assets>"Verify assets"</button>
                    <button class="button button-secondary" on:click=on_inspect_storage>"Inspect storage"</button>
                    <div class="project-status">{move || asset_status.get()}</div>
                    {move || storage_quota.get().map(|q| view! { <div class="project-status"><small>{format!("{} assets · {} projects · {} used", q.asset_count, q.project_count, format_bytes(q.used_bytes))}</small></div> })}
                    {move || storage_estimate.get().map(|e| {
                        let fraction = if e.quota_bytes > 0 {
                            (e.usage_bytes as f64 / e.quota_bytes as f64).min(1.0)
                        } else {
                            0.0
                        };
                        let label = if e.quota_bytes > 0 {
                            format!(
                                "{} of {} origin storage used",
                                format_bytes(e.usage_bytes),
                                format_bytes(e.quota_bytes)
                            )
                        } else {
                            format!("{} origin storage used", format_bytes(e.usage_bytes))
                        };
                        let aria_label = label.clone();
                        view! {
                            <div class="quota-indicator">
                                <div class="quota-bar" role="progressbar"
                                    aria-label=aria_label
                                    aria-valuenow={(fraction * 100.0).round() as i32}
                                    aria-valuemin="0" aria-valuemax="100">
                                    <div class="quota-fill" style=format!("width: {:.1}%", fraction * 100.0)></div>
                                </div>
                                <small>{label}</small>
                            </div>
                        }
                    })}
                    {move || {
                        let hashes = asset_list.get();
                        if hashes.is_empty() {
                            view! { <div></div> }.into_any()
                        } else {
                            view! { <ul class="file-list">{hashes.into_iter().map(|hash| {
                                let delete_hash = hash.clone();
                                view! {
                                    <li>
                                        <span class="file-type">"OPFS"</span>
                                        <small>{hash}</small>
                                        <button class="button button-secondary" on:click=move |_| on_delete_asset(delete_hash.clone())>"Delete"</button>
                                    </li>
                                }
                            }).collect_view()}</ul> }.into_any()
                        }
                    }}
                    <div class="sidebar-divider"></div>
                    <div class="panel-heading"><span>"OUTPUT TARGETS"</span></div>
                    <div class="target-row"><span class="target-dot mesh-dot"></span>"Mesh"</div>
                    <div class="target-row"><span class="target-dot cloud-dot"></span>"Point cloud"</div>
                    <div class="target-row"><span class="target-dot splat-dot"></span>"Gaussian splat"</div>
                </aside>

                <section class="workspace-main">
                    <div class="workspace-toolbar">
                        <div class="breadcrumb"><span>"Projects"</span><b>"/"</b><strong>{move || project_name.get()}</strong></div>
                        <div class="toolbar-right">
                            <button
                                class="button button-secondary panels-toggle"
                                aria-expanded=move || panels_open.get().to_string()
                                on:click=move |_| set_panels_open.update(|open| *open = !*open)
                            >
                                "Panels"
                            </button>
                            <span class="prototype-label">"FOUNDATION PROTOTYPE"</span>
                        </div>
                    </div>
                    <div class="workspace-tabs">
                        <button class:tab-active=move || workspace_tab.get() == "capture" on:click=move |_| set_workspace_tab.set("capture".into())>"Capture intake"</button>
                        <button class:tab-active=move || workspace_tab.get() == "reconstruct" on:click=move |_| set_workspace_tab.set("reconstruct".into())>"Reconstruction"</button>
                        <button class:tab-active=move || workspace_tab.get() == "relief" on:click=move |_| set_workspace_tab.set("relief".into())>"Relief tool"</button>
                        <button class:tab-active=move || workspace_tab.get() == "viewer" on:click=move |_| set_workspace_tab.set("viewer".into())>"3D Viewer"</button>
                    </div>
                    {move || if workspace_tab.get() == "capture" {
                        view! {
                            <div class="intake-area">
                                <div class="intake-card">
                                    <div class="upload-symbol">"＋"</div><h2>"Add capture images"</h2>
                                    <p>"Select overlapping photos of the same subject or scene. Files are read from your browser selection; this prototype does not upload them."</p>
                                    <label class="button button-primary" for="capture-input">"Choose images"</label>
                                    <input id="capture-input" class="visually-hidden" type="file" accept="image/*" multiple on:change=on_captures_changed />
                                    <div class="drop-hint">"JPG · PNG · WEBP"</div>
                                    <div class="project-status" aria-live="polite">{move || image_decode_status.get()}</div>
                                </div>
                                <div class="asset-list">
                                    <div class="asset-list-heading"><b>"Capture set"</b><span>{move || format!("{} selected", capture_names.get().len())}</span></div>
                                    {move || {
                                        let names = capture_names.get();
                                        if names.is_empty() {
                                            view! { <div class="empty-list"><span>"◫"</span><p>"Your selected images will appear here."</p></div> }.into_any()
                                        } else {
                                            view! { <ul class="file-list">{names.into_iter().map(|name| view! { <li><span class="file-type">"IMG"</span><span>{name}</span></li> }).collect_view()}</ul> }.into_any()
                                        }
                                    }}
                                </div>
                            </div>
                        }.into_any()
                    } else if workspace_tab.get() == "reconstruct" {
                        view! {
                            <div class="reconstruction-area">
                                <div class="reconstruction-intro">
                                    <div class="eyebrow">"MULTI-VIEW PHOTGRAMMETRY"</div>
                                    <h2>"Reconstruction Pipeline"</h2>
                                    <p>"Run the full reconstruction pipeline: capture QA, feature extraction, SfM, dense reconstruction and mesh generation. All processing runs locally in your browser."</p>
                                </div>
                                <div class="reconstruction-controls">
                                    <button class="button button-primary" disabled=move || reconstruction_running.get() on:click=on_run_reconstruction>
                                        "Run Reconstruction"
                                    </button>
                                    <button class="button button-secondary" on:click=on_run_capture_qa>
                                        "Capture QA Only"
                                    </button>
                                    <button class="button button-secondary" on:click=on_run_sfm>
                                        "SfM Only"
                                    </button>
                                    <button class="button button-secondary" on:click=on_cancel_reconstruction>
                                        "Cancel"
                                    </button>
                                </div>
                                <div class="reconstruction-status" aria-live="polite">
                                    <span>{move || reconstruction_status.get()}</span>
                                </div>
                                <div class="recon-progress" class:hidden=move || !reconstruction_running.get()>
                                    {move || {
                                        let percent = reconstruction_progress.get() * 100.0;
                                        view! {
                                            <div class="recon-progress-bar" role="progressbar"
                                                aria-valuenow={(percent).round() as i32}
                                                aria-valuemin="0" aria-valuemax="100"
                                                aria-label="Reconstruction pipeline progress">
                                                <div class="recon-progress-fill"
                                                    style=format!("width: {:.1}%", percent)>
                                                </div>
                                            </div>
                                            <small>{format!("stage progress {:.0}%", percent)}</small>
                                        }
                                    }}
                                </div>
                                <div class="reconstruction-results">
                                    <div class="result-card">
                                        <h3>"Capture QA"</h3>
                                        <div>{move || format!("{} images analyzed", reconstruction_qa_results.get().len())}</div>
                                    </div>
                                    <div class="result-card">
                                        <h3>"SfM"</h3>
                                        <div>{move || format!("{} cameras registered", reconstruction_sfm_result.get().map(|r| r.registered_image_count).unwrap_or(0))}</div>
                                    </div>
                                    <div class="result-card">
                                        <h3>"Dense Cloud"</h3>
                                        <div>{move || format!("{} points", reconstruction_point_cloud.get().map(|c| c.positions.len()).unwrap_or(0))}</div>
                                        <button class="button button-secondary" on:click=on_export_point_cloud>"Download PLY"</button>
                                        <button class="button button-secondary" on:click=on_export_splat>"Download .splat"</button>
                                    </div>
                                    <div class="result-card">
                                        <h3>"Mesh"</h3>
                                        <div>{move || format!("{} vertices, {} triangles",
                                            reconstruction_mesh.get().map(|m| m.vertices.len()).unwrap_or(0),
                                            reconstruction_mesh.get().map(|m| m.triangles.len()).unwrap_or(0)
                                        )}</div>
                                        <button class="button button-secondary" on:click=on_export_mesh>"Download OBJ"</button>
                                        <button class="button button-secondary" on:click=on_export_mesh_glb>"Download GLB"</button>
                                    </div>
                                </div>
                                {move || export_status.get().map(|status| view! {
                                    <div class="recon-status" aria-live="polite">{status}</div>
                                })}
                                <div class="georeference-panel">
                                    <h3>"Georeference"</h3>
                                    <p>"Fit a coordinate transform from ground control points and apply it to the reconstructed point cloud. Paste GCP observations as JSON: each entry needs `gcp_id`, `source_position` (reconstruction frame) and `target_position` (surveyed frame); `accuracy_m` is optional and weights the fit."</p>
                                    <div class="georef-controls">
                                        <label class="field-label" for="georef-gcps">"GCP observations (JSON)"</label>
                                        <textarea
                                            id="georef-gcps"
                                            class="text-field"
                                            rows="6"
                                            placeholder="[{\"gcp_id\": \"g1\", \"source_position\": [0, 0, 0], \"target_position\": [500000, 4420000, 12]}]"
                                            on:input=move |ev| set_georef_gcps_json.set(event_target_value(&ev))
                                        ></textarea>
                                        <label class="field-label" for="georef-epsg">"Target EPSG (optional, e.g. 3857)"</label>
                                        <input
                                            id="georef-epsg"
                                            class="text-field"
                                            type="number"
                                            placeholder="3857"
                                            on:input=move |ev| set_georef_target_epsg.set(event_target_value(&ev))
                                        />
                                        <label class="field-label" for="georef-type">"Transform type"</label>
                                        <select
                                            id="georef-type"
                                            class="text-field"
                                            on:change=move |ev| set_georef_transform_type.set(event_target_value(&ev))
                                        >
                                            <option value="affine">"Affine (3×4 matrix)"</option>
                                            <option value="helmert">"Helmert (7-parameter)"</option>
                                        </select>
                                        <button class="button button-secondary" on:click=on_georef_fit>"Fit transform"</button>
                                        <button class="button button-primary" on:click=on_georef_apply>"Apply to point cloud"</button>
                                    </div>
                                    {georef_status.get().map(|status| view! {
                                        <div class="recon-status" aria-live="polite">{status}</div>
                                    })}
                                    <small>"The CLI offers the same workflow: `img2mesh georeference` and `img2mesh fit-transform`. CRS conversion (e.g. EPSG:4326 → 3857) is available in the CLI; the browser panel fits transforms between the reconstruction frame and your surveyed coordinates."</small>
                                </div>
                            </div>
                        }.into_any()
                    } else {
                        view! {
                            <div class="relief-area">
                                <div class="relief-intro">
                                    <div class="eyebrow">"LOCAL / NO AI REQUIRED"</div>
                                    <h2>"Silhouette to 3D relief"</h2>
                                    <p>"Paste a row-major binary mask. The Rust/WASM core creates a closed, extruded OBJ mesh locally. This adds thickness and boundary walls; it does not predict the real back, top or hidden shape."</p>
                                </div>
                                <div class="relief-segment">
                                    <label class="asset-import-button" for="segment-input">"Segment an image into a mask"</label>
                                    <input id="segment-input" type="file" accept="image/jpeg,image/png,image/webp" hidden on:change=on_segment_changed />
                                </div>
                                {move || match segment_status.get() {
                                    Some(status) => view! { <div class="relief-status">{status}</div> }.into_any(),
                                    None => ().into_any(),
                                }}
                                <label class="field-label" for="mask-json">"Binary mask JSON"</label>
                                <textarea id="mask-json" class="mask-json" rows="12" prop:value=move || mask_json.get() on:input=move |event| set_mask_json.set(event_target_value(&event))></textarea>
                                <div class="relief-controls">
                                    <div><label class="field-label" for="relief-depth">"Extrusion depth"</label><input id="relief-depth" class="text-field" type="number" min="0.001" step="0.01" prop:value=move || relief_depth.get() on:input=move |event| set_relief_depth.set(event_target_value(&event)) /></div>
                                    <button class="button button-primary" on:click=on_generate_relief>"Generate OBJ locally"</button>
                                    <button class="button button-secondary" on:click=on_view_relief_in_viewer>"View in 3D viewer"</button>
                                </div>
                                <div class="relief-preview-panel">
                                    <div class="relief-preview-heading"><strong>"Mesh preview"</strong><span>"PROJECTED / LOCAL"</span></div>
                                    <canvas id="relief-preview" width="720" height="420" aria-label="Projected preview of generated relief mesh"></canvas>
                                    <label class="field-label" for="relief-yaw">"Orbit preview"</label>
                                    <input id="relief-yaw" type="range" min="-180" max="180" step="1" prop:value=move || relief_yaw.get().to_string() on:input=on_relief_yaw_changed />
                                </div>
                                <p class="drop-hint">"Maximum mask size: 512 × 512 pixels. true = foreground, false = background. Preview samples up to 12,000 triangles. A sample mask is preloaded. \"Segment an image\" runs a classical border-background flood fill locally (no AI); it works best on subjects with a reasonably uniform backdrop."</p>
                                {move || match relief_status.get() {
                                    Some(status) => view! { <div class="relief-status">{status}</div> }.into_any(),
                                    None => view! { <div class="relief-status muted">"Ready for a binary mask."</div> }.into_any(),
                                }}
                                {move || match relief_download.get() {
                                    Some(download) => view! {
                                        <div class="relief-result">
                                            <div><strong>{format!("{} vertices · {} triangles", download.vertices, download.triangles)}</strong><small>"Closed OBJ mesh · derived 2.5D geometry"</small></div>
                                            <a class="button button-secondary" href=download.url download="img2mesh-relief.obj">"Download OBJ"</a>
                                        </div>
                                    }.into_any(),
                                    None => ().into_any(),
                                }}
                            </div>
                        }.into_any()
                    }}
                    <div class="viewer-area" class:hidden=move || workspace_tab.get() != "viewer">
                        <div class="viewer-intro">
                            <div class="eyebrow">"THREE.JS / WEBGL2"</div>
                            <h2>"3D Viewer"</h2>
                            <p>"Inspect meshes, point clouds and Gaussian splats with a production Three.js renderer. Load assets from the relief tool or import existing 3D files."</p>
                        </div>
                        <div class="viewer-controls">
                            <button class="button button-secondary" on:click=on_viewer_tab_selected>"Initialize viewer"</button>
                            <button class="button button-secondary" on:click=on_load_relief_to_viewer>"Load relief mesh"</button>
                            <button class="button button-secondary" on:click=on_load_reconstruction_to_viewer>"Load reconstruction"</button>
                            <button class="button button-secondary" on:click=move |_| on_load_fixture("tetrahedron.glb")>"Fixture: GLB mesh"</button>
                            <button class="button button-secondary" on:click=move |_| on_load_fixture("point-grid.ply")>"Fixture: PLY cloud"</button>
                            <button class="button button-secondary" on:click=move |_| on_load_fixture("splat-cluster.ply")>"Fixture: splat PLY"</button>
                            <button class="button button-secondary" on:click=on_reset_camera>"Reset camera"</button>
                            <button class="button button-secondary" on:click=on_frame_asset>"Frame asset"</button>
                        </div>
                        <div class="viewer-canvas-container">
                            <canvas id="viewer-canvas" width="960" height="640" aria-label="3D viewer canvas"></canvas>
                        </div>
                        <div class="viewer-status" aria-live="polite">
                            <span>{move || viewer_status.get()}</span>
                        </div>
                        <div class="viewer-settings">
                            <div class="viewer-setting-group">
                                <label class="field-label" for="viewer-bg-color">"Background"</label>
                                <input id="viewer-bg-color" type="color" value="#1a1a1a" />
                            </div>
                            <div class="viewer-setting-group">
                                <label class="field-label" for="viewer-show-grid">"Show grid"</label>
                                <input id="viewer-show-grid" type="checkbox" checked />
                            </div>
                            <div class="viewer-setting-group">
                                <label class="field-label" for="viewer-show-axes">"Show axes"</label>
                                <input id="viewer-show-axes" type="checkbox" checked />
                            </div>
                            <button class="button button-secondary" on:click=on_update_viewer_settings>"Apply settings"</button>
                        </div>
                    </div>
                </section>

                <aside class="inspector-sidebar">
                    <div class="panel-heading"><span>"INSPECTOR"</span><span class="inspector-icon">"⌘"</span></div>
                    <div class="inspector-group">
                        <span class="inspector-label">"PROJECT STATUS"</span>
                        <strong>{move || project_status.get()}</strong>
                        <p>"Projects persist in this browser with IndexedDB; capture assets are stored in OPFS under content hashes."</p>
                    </div>
                    <div class="inspector-group"><span class="inspector-label">"SELECTED CAPTURES"</span><div class="inspector-metric">{move || capture_names.get().len()}<small>"images"</small></div></div>
                    <div class="inspector-group">
                        <span class="inspector-label">"3D ASSET IMPORT"</span>
                        <label class="asset-import-button" for="model-input">"＋ Import existing 3D asset"</label>
                        <input id="model-input" class="visually-hidden" type="file" accept=".glb,.gltf,.obj,.mtl,.ply,.stl,.splat" multiple on:change=on_models_changed />
                        <small class="format-note">"GLB · glTF · OBJ · MTL · PLY · STL · SPLAT"</small>
                        <div class="selected-models">{move || model_names.get().into_iter().map(|name| view!{<span>{name}</span>}).collect_view()}</div>
                    </div>
                    <div class="inspector-group"><span class="inspector-label">"RUNTIME"</span><div class="runtime-state"><i></i>"Browser only"</div><p>"No API or cloud worker connected."</p></div>
                    <div class="privacy-note"><span>"◇"</span><div><b>"Local by default"</b><small>"No files are transmitted by this prototype."</small></div></div>
                </aside>
            </div>
            <p class="workspace-disclaimer">"Everything runs locally: image decoding with EXIF/XMP preservation, IndexedDB/OPFS project persistence, the reconstruction pipeline (capture QA, SfM, dense reconstruction, mesh generation) and the Three.js viewer for meshes, point clouds and Gaussian splats. Deterministic relief extrusion exports OBJ locally."</p>
        </section>
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DocumentationPage {
    GettingStarted,
    ProductBrief,
    Requirements,
    Architecture,
    Pipeline,
    Outputs,
    SingleImage,
    ModelRuntime,
    Geospatial,
    NativeInterfaces,
    Roadmap,
    Lux3dResearch,
}

impl DocumentationPage {
    fn title(self) -> &'static str {
        match self {
            Self::GettingStarted => "Getting started",
            Self::ProductBrief => "Product overview",
            Self::Requirements => "Product requirements",
            Self::Architecture => "System architecture",
            Self::Pipeline => "Reconstruction pipeline",
            Self::Outputs => "3D outputs and formats",
            Self::SingleImage => "Single-image to 3D",
            Self::ModelRuntime => "AI model runtime",
            Self::Geospatial => "Drone and geospatial",
            Self::NativeInterfaces => "CLI, API and MCP",
            Self::Roadmap => "Roadmap",
            Self::Lux3dResearch => "Lux3D research",
        }
    }

    fn section(self) -> &'static str {
        match self {
            Self::GettingStarted | Self::ProductBrief | Self::Requirements => "START HERE",
            Self::Architecture | Self::Pipeline | Self::Outputs => "ARCHITECTURE",
            Self::SingleImage | Self::ModelRuntime => "AI & RECONSTRUCTION",
            Self::Geospatial | Self::NativeInterfaces => "INTEGRATION",
            Self::Roadmap | Self::Lux3dResearch => "DELIVERY & RESEARCH",
        }
    }

    fn markdown(self) -> &'static str {
        match self {
            Self::GettingStarted => include_str!("../../../docs/development/GETTING-STARTED.md"),
            Self::ProductBrief => include_str!("../../../docs/product/PRODUCT-BRIEF.md"),
            Self::Requirements => include_str!("../../../docs/product/REQUIREMENTS.md"),
            Self::Architecture => include_str!("../../../docs/architecture/OVERVIEW.md"),
            Self::Pipeline => include_str!("../../../docs/architecture/RECONSTRUCTION-PIPELINE.md"),
            Self::Outputs => include_str!("../../../docs/architecture/OUTPUT-REPRESENTATIONS.md"),
            Self::SingleImage => include_str!("../../../docs/architecture/SINGLE-IMAGE-TO-3D.md"),
            Self::ModelRuntime => include_str!("../../../docs/architecture/AI-MODEL-RUNTIME.md"),
            Self::Geospatial => include_str!("../../../docs/architecture/GEOREFERENCING.md"),
            Self::NativeInterfaces => include_str!("../../../docs/development/CLI-API-MCP.md"),
            Self::Roadmap => include_str!("../../../docs/planning/ROADMAP.md"),
            Self::Lux3dResearch => include_str!("../../../docs/research/LUX3D-TECHNICAL-REVIEW.md"),
        }
    }
}

/// Convert trusted, repository-owned Markdown to HTML for the in-app help reader.
/// Raw HTML events are emitted as text so source Markdown cannot inject arbitrary DOM.
fn documentation_html(markdown: &str) -> String {
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_FOOTNOTES;
    let parser = Parser::new_ext(markdown, options).map(|event| match event {
        MarkdownEvent::Html(raw_html) | MarkdownEvent::InlineHtml(raw_html) => {
            MarkdownEvent::Text(raw_html)
        }
        other => other,
    });
    let mut output = String::new();
    html::push_html(&mut output, parser);
    output
}

#[component]
fn Documentation(set_page: WriteSignal<Page>) -> impl IntoView {
    let (selected, set_selected) = signal(DocumentationPage::GettingStarted);
    let content = move || documentation_html(selected.get().markdown());
    let page_title = move || selected.get().title();
    view! {
        <section class="docs-reader">
            <header class="docs-reader-header">
                <div>
                    <div class="eyebrow">"IMG2MESH / DOCUMENTATION"</div>
                    <h1>"Documentation"</h1>
                    <p>"Product guidance, capture workflows, architecture, formats, AI and development references."</p>
                </div>
                <button class="button button-secondary" on:click=move |_| set_page.set(Page::Studio)>"Open Studio"</button>
            </header>
            <div class="docs-reader-layout">
                <aside class="docs-reader-sidebar" aria-label="Documentation navigation">
                    <div class="docs-sidebar-caption">"START HERE"</div>
                    <button class:doc-active=move || selected.get() == DocumentationPage::GettingStarted on:click=move |_| set_selected.set(DocumentationPage::GettingStarted)>"Getting started"</button>
                    <button class:doc-active=move || selected.get() == DocumentationPage::ProductBrief on:click=move |_| set_selected.set(DocumentationPage::ProductBrief)>"Product overview"</button>
                    <button class:doc-active=move || selected.get() == DocumentationPage::Requirements on:click=move |_| set_selected.set(DocumentationPage::Requirements)>"Requirements"</button>

                    <div class="docs-sidebar-caption">"ARCHITECTURE"</div>
                    <button class:doc-active=move || selected.get() == DocumentationPage::Architecture on:click=move |_| set_selected.set(DocumentationPage::Architecture)>"System architecture"</button>
                    <button class:doc-active=move || selected.get() == DocumentationPage::Pipeline on:click=move |_| set_selected.set(DocumentationPage::Pipeline)>"Reconstruction pipeline"</button>
                    <button class:doc-active=move || selected.get() == DocumentationPage::Outputs on:click=move |_| set_selected.set(DocumentationPage::Outputs)>"3D outputs and formats"</button>

                    <div class="docs-sidebar-caption">"AI & RECONSTRUCTION"</div>
                    <button class:doc-active=move || selected.get() == DocumentationPage::SingleImage on:click=move |_| set_selected.set(DocumentationPage::SingleImage)>"Single-image to 3D"</button>
                    <button class:doc-active=move || selected.get() == DocumentationPage::ModelRuntime on:click=move |_| set_selected.set(DocumentationPage::ModelRuntime)>"AI model runtime"</button>

                    <div class="docs-sidebar-caption">"INTEGRATION"</div>
                    <button class:doc-active=move || selected.get() == DocumentationPage::Geospatial on:click=move |_| set_selected.set(DocumentationPage::Geospatial)>"Drone and geospatial"</button>
                    <button class:doc-active=move || selected.get() == DocumentationPage::NativeInterfaces on:click=move |_| set_selected.set(DocumentationPage::NativeInterfaces)>"CLI, API and MCP"</button>

                    <div class="docs-sidebar-caption">"DELIVERY & RESEARCH"</div>
                    <button class:doc-active=move || selected.get() == DocumentationPage::Roadmap on:click=move |_| set_selected.set(DocumentationPage::Roadmap)>"Roadmap"</button>
                    <button class:doc-active=move || selected.get() == DocumentationPage::Lux3dResearch on:click=move |_| set_selected.set(DocumentationPage::Lux3dResearch)>"Lux3D research"</button>
                    <a class="docs-sidebar-external" href="https://github.com/aliasfoxkde/img2mesh" target="_blank" rel="noreferrer">"Repository ↗"</a>
                </aside>
                <main class="docs-reader-content">
                    <div class="docs-content-topline">
                        <span>"REFERENCE / "{move || selected.get().section()}</span>
                        <a href="https://github.com/aliasfoxkde/img2mesh/tree/foundation/project-blueprint/docs" target="_blank" rel="noreferrer">"View source ↗"</a>
                    </div>
                    <div class="docs-article-header">
                        <h2>{page_title}</h2>
                        <span>"Maintained with the source"</span>
                    </div>
                    <article class="docs-article" inner_html=content></article>
                </main>
            </div>
            <p class="implementation-note">"This reader embeds selected Markdown sources at build time. The full engineering reference set remains available in the repository docs/ folder."</p>
        </section>
    }
}
