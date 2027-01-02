//! 3D viewer adapter using Three.js via JavaScript interop.
//!
//! This module provides a typed Rust interface to Three.js for rendering
//! meshes, point clouds and Gaussian splats. Geometry is built in Rust and
//! uploaded through typed array buffers; only the final GPU upload crosses
//! the JS boundary.
//!
//! Three.js is loaded as an ES module (`three.module.min.js`) because the
//! legacy UMD `three.min.js` build was removed from recent three.js releases.

use img2mesh_core::viewer::{
    SceneSettings, ViewerAssetHandle, ViewerAssetKind, ViewerCapabilities,
};
use js_sys::{Array, Function, Object, Reflect};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

const THREE_MODULE_URL: &str =
    "https://cdn.jsdelivr.net/npm/three@0.169.0/build/three.module.min.js";

/// Vertex shader for the dedicated Gaussian splat point-sprite renderer.
/// Point size is driven by the per-splat anisotropic scale attribute.
const SPLAT_VERTEX_SHADER: &str = r#"
attribute vec3 aScale;
attribute vec3 aColor;
attribute float aOpacity;
varying vec3 vColor;
varying float vOpacity;
void main() {
    vColor = aColor;
    vOpacity = aOpacity;
    vec4 mvPosition = modelViewMatrix * vec4(position, 1.0);
    float splatRadius = max(aScale.x, max(aScale.y, aScale.z));
    gl_PointSize = clamp(splatRadius * 300.0 / -mvPosition.z, 1.0, 64.0);
    gl_Position = projectionMatrix * mvPosition;
}
"#;

/// Fragment shader for the dedicated Gaussian splat point-sprite renderer.
/// Renders a soft Gaussian-disc sprite with per-splat opacity.
const SPLAT_FRAGMENT_SHADER: &str = r#"
varying vec3 vColor;
varying float vOpacity;
void main() {
    vec2 uv = gl_PointCoord - vec2(0.5);
    float d = length(uv) * 2.0;
    float falloff = exp(-d * d * 4.0);
    if (falloff < 0.01) discard;
    gl_FragColor = vec4(vColor, vOpacity * falloff);
}
"#;

/// Orbit camera state shared between event handlers and the render loop.
#[derive(Debug)]
struct OrbitState {
    target: [f64; 3],
    radius: f64,
    /// Azimuth angle in radians.
    theta: f64,
    /// Polar angle in radians (0 = top, pi = bottom).
    phi: f64,
    dragging: bool,
    last_x: f64,
    last_y: f64,
}

impl OrbitState {
    fn new() -> Self {
        Self {
            target: [0.0, 0.0, 0.0],
            radius: 5.0,
            theta: std::f64::consts::FRAC_PI_4,
            phi: 1.1,
            dragging: false,
            last_x: 0.0,
            last_y: 0.0,
        }
    }

    /// Compute camera position from spherical coordinates and apply it.
    fn apply_to_camera(&self, camera: &Object) {
        let (sin_phi, cos_phi) = self.phi.sin_cos();
        let (sin_theta, cos_theta) = self.theta.sin_cos();
        let x = self.target[0] + self.radius * sin_phi * sin_theta;
        let y = self.target[1] + self.radius * cos_phi;
        let z = self.target[2] + self.radius * sin_phi * cos_theta;

        // Object3D.position is a non-writable own property holding a
        // Vector3; assigning an array is silently ignored. Use .set().
        if let Ok(pos) = Reflect::get(camera, &JsValue::from_str("position"))
            && let Ok(set_fn) = Reflect::get(&pos, &JsValue::from_str("set"))
            && let Ok(set_fn) = set_fn.dyn_into::<Function>()
        {
            let args = Array::new();
            args.push(&JsValue::from_f64(x));
            args.push(&JsValue::from_f64(y));
            args.push(&JsValue::from_f64(z));
            let _ = set_fn.apply(&pos, &args);
        }

        // lookAt with three numeric arguments (a plain array is not a
        // Vector3 and would be ignored).
        if let Some(func) = Reflect::get(camera, &JsValue::from_str("lookAt"))
            .ok()
            .and_then(|f| f.dyn_into::<Function>().ok())
        {
            let args = Array::new();
            args.push(&JsValue::from_f64(self.target[0]));
            args.push(&JsValue::from_f64(self.target[1]));
            args.push(&JsValue::from_f64(self.target[2]));
            let _ = func.apply(camera, &args);
        }
    }
}

/// Shared handle for the Three.js animation-loop closure.
type RenderClosure = Rc<RefCell<Option<Closure<dyn FnMut()>>>>;

/// Three.js viewer instance.
pub struct ThreeJsViewer {
    window: web_sys::Window,
    three: Object,
    scene: Object,
    camera: Object,
    renderer: Object,
    canvas: web_sys::HtmlCanvasElement,
    /// The canvas's parent element. Three.js `setSize` writes inline
    /// `width`/`height` styles onto the canvas, so measuring the canvas
    /// itself creates a feedback loop (a 1px canvas measures 1px). The
    /// container is the stable layout source for sizing.
    container: web_sys::HtmlElement,
    orbit: Rc<RefCell<OrbitState>>,
    animation_id: Option<i32>,
    render_closure: Option<RenderClosure>,
    pointer_down: Option<Closure<dyn FnMut(web_sys::PointerEvent)>>,
    pointer_move: Option<Closure<dyn FnMut(web_sys::PointerEvent)>>,
    pointer_up: Option<Closure<dyn FnMut(web_sys::PointerEvent)>>,
    wheel: Option<Closure<dyn FnMut(web_sys::WheelEvent)>>,
    grid: Option<Object>,
    axes: Option<Object>,
    ambient_light: Option<Object>,
    directional_light: Option<Object>,
    current_asset: Option<Object>,
    disposed: bool,
}

impl ThreeJsViewer {
    /// Initialize the viewer with a canvas element.
    pub async fn new(canvas_id: &str) -> Result<Self, String> {
        let window = web_sys::window().ok_or("No window available")?;
        let three = Self::load_three_js(&window).await?;

        let scene = Self::call_constructor(&three, "Scene")?;
        let camera = Self::call_constructor_with_args(
            &three,
            "PerspectiveCamera",
            &[
                JsValue::from_f64(50.0),
                JsValue::from_f64(1.0),
                JsValue::from_f64(0.1),
                JsValue::from_f64(1000.0),
            ],
        )?;
        let document = window.document().ok_or("No document")?;
        let canvas_element = document
            .get_element_by_id(canvas_id)
            .ok_or_else(|| format!("Canvas element '{canvas_id}' not found"))?;
        let canvas = canvas_element
            .dyn_into::<web_sys::HtmlCanvasElement>()
            .map_err(|_| "Element is not a canvas".to_string())?;
        let container = canvas
            .parent_element()
            .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok())
            .ok_or_else(|| "Canvas has no HTML parent container".to_string())?;

        // Render into the page's existing canvas instead of creating a new
        // one: a <canvas> element cannot host child elements, so appending
        // the renderer's domElement inside it would never be laid out.
        let renderer_options = js_sys::Object::new();
        js_sys::Reflect::set(
            &renderer_options,
            &JsValue::from_str("canvas"),
            &canvas.clone().into(),
        )
        .map_err(|e| format!("Failed to set renderer canvas: {e:?}"))?;
        js_sys::Reflect::set(
            &renderer_options,
            &JsValue::from_str("antialias"),
            &JsValue::from_bool(true),
        )
        .map_err(|e| format!("Failed to set renderer antialias: {e:?}"))?;
        let renderer =
            Self::call_constructor_with_args(&three, "WebGLRenderer", &[renderer_options.into()])?;

        // Size the renderer to the container's content box. Measuring the
        // canvas itself would read back the inline styles Three.js writes
        // (a 1px canvas measures 1px), so the container is the source.
        let width = Self::container_content_width(&container).max(1) as f64;
        let height = Self::container_content_height(&container).max(1) as f64;
        let _ = Self::call_method_void(
            &renderer,
            "setSize",
            &[JsValue::from_f64(width), JsValue::from_f64(height)],
        );
        let _ = Self::call_method_void(
            &renderer,
            "setPixelRatio",
            &[JsValue::from_f64(window.device_pixel_ratio())],
        );

        // Set up lights.
        let ambient = Self::call_constructor_with_args(
            &three,
            "AmbientLight",
            &[JsValue::from_f64(0xffffff as f64), JsValue::from_f64(0.3)],
        )?;
        let _ = Self::call_method(&scene, "add", &[ambient.clone().into()]);

        let directional = Self::call_constructor_with_args(
            &three,
            "DirectionalLight",
            &[JsValue::from_f64(0xffffff as f64), JsValue::from_f64(0.7)],
        )?;
        // position is a non-writable Vector3 property; use .set().
        if let Ok(pos) = Reflect::get(&directional, &JsValue::from_str("position"))
            && let Ok(set_fn) = Reflect::get(&pos, &JsValue::from_str("set"))
            && let Ok(set_fn) = set_fn.dyn_into::<Function>()
        {
            let args = Array::new();
            args.push(&JsValue::from_f64(1.0));
            args.push(&JsValue::from_f64(-1.0));
            args.push(&JsValue::from_f64(-1.0));
            let _ = set_fn.apply(&pos, &args);
        }
        let _ = Self::call_method(&scene, "add", &[directional.clone().into()]);

        // Set up grid and axes.
        let grid = Self::call_constructor_with_args(
            &three,
            "GridHelper",
            &[JsValue::from_f64(10.0), JsValue::from_f64(10.0)],
        )?;
        let _ = Self::call_method(&scene, "add", &[grid.clone().into()]);

        let axes =
            Self::call_constructor_with_args(&three, "AxesHelper", &[JsValue::from_f64(5.0)])?;
        let _ = Self::call_method(&scene, "add", &[axes.clone().into()]);

        let orbit = Rc::new(RefCell::new(OrbitState::new()));
        orbit.borrow().apply_to_camera(&camera);

        let mut viewer = Self {
            window: window.clone(),
            three,
            scene,
            camera,
            renderer,
            canvas,
            container,
            orbit,
            animation_id: None,
            render_closure: None,
            pointer_down: None,
            pointer_move: None,
            pointer_up: None,
            wheel: None,
            grid: Some(grid),
            axes: Some(axes),
            ambient_light: Some(ambient),
            directional_light: Some(directional),
            current_asset: None,
            disposed: false,
        };

        viewer.setup_controls();
        // Start the continuous render loop so the scene is actually drawn.
        viewer.start_render_loop()?;
        Ok(viewer)
    }

    /// Load Three.js as an ES module from CDN.
    async fn load_three_js(window: &web_sys::Window) -> Result<Object, String> {
        // Check if THREE is already loaded.
        if let Ok(three) = Reflect::get(window, &JsValue::from_str("THREE"))
            && !three.is_undefined()
            && !three.is_null()
        {
            return three
                .dyn_into::<Object>()
                .map_err(|_| "THREE is not an object".to_string());
        }

        // Dynamic import of the ES module. `js_sys::eval` runs in global scope
        // where dynamic import() is allowed; it returns a Promise.
        let import_expr = format!("import('{THREE_MODULE_URL}')");
        let promise_value = js_sys::eval(&import_expr)
            .map_err(|e| format!("Failed to start Three.js import: {e:?}"))?;
        let promise = js_sys::Promise::from(promise_value);
        let module = JsFuture::from(promise)
            .await
            .map_err(|e| format!("Three.js import failed: {e:?}"))?;
        // ES module namespace objects have a null prototype, so
        // `dyn_into::<Object>` (an `instanceof Object` check) rejects them.
        // Copy the exports into a plain object via Reflect instead.
        let module = if module.is_object() {
            let plain = js_sys::Object::new();
            let keys = js_sys::Reflect::own_keys(&module)
                .map_err(|e| format!("Failed to read Three.js exports: {e:?}"))?;
            for i in 0..keys.length() {
                let key = keys.get(i);
                let value = js_sys::Reflect::get(&module, &key)
                    .map_err(|e| format!("Failed to read Three.js export: {e:?}"))?;
                js_sys::Reflect::set(plain.as_ref(), &key, &value)
                    .map_err(|e| format!("Failed to copy Three.js export: {e:?}"))?;
            }
            plain
        } else {
            return Err("Three.js module is not an object".to_string());
        };

        // Expose on window for later access.
        let _ = Reflect::set(window, &JsValue::from_str("THREE"), &module);
        Ok(module)
    }

    /// Call a constructor from the Three.js module.
    fn call_constructor(module: &Object, name: &str) -> Result<Object, String> {
        Self::call_constructor_with_args(module, name, &[])
    }

    /// Call a constructor with arguments.
    fn call_constructor_with_args(
        module: &Object,
        name: &str,
        args: &[JsValue],
    ) -> Result<Object, String> {
        let constructor = Reflect::get(module, &JsValue::from_str(name))
            .map_err(|e| format!("Failed to get {name}: {e:?}"))?;
        let constructor_fn = constructor
            .dyn_into::<Function>()
            .map_err(|_| format!("{name} is not a function"))?;

        let array = Array::new();
        for arg in args {
            array.push(arg);
        }

        let result = Reflect::construct(&constructor_fn, &array)
            .map_err(|e| format!("Failed to construct {name}: {e:?}"))?;
        result
            .dyn_into::<Object>()
            .map_err(|_| format!("{name} did not return an object"))
    }

    /// Call a method on an object.
    fn call_method(obj: &Object, method: &str, args: &[JsValue]) -> Result<Object, String> {
        let method_fn = Reflect::get(obj, &JsValue::from_str(method))
            .map_err(|e| format!("Failed to get method {method}: {e:?}"))?;
        let method_fn = method_fn
            .dyn_into::<Function>()
            .map_err(|_| format!("{method} is not a function"))?;

        let args_array = Array::new();
        for arg in args {
            args_array.push(arg);
        }

        let result = method_fn
            .apply(obj, &args_array)
            .map_err(|e| format!("Failed to call {method}: {e:?}"))?;
        result
            .dyn_into::<Object>()
            .map_err(|_| format!("{method} did not return an object"))
    }

    /// Call a method that may return undefined (e.g. scene.add).
    fn call_method_void(obj: &Object, method: &str, args: &[JsValue]) -> Result<(), String> {
        let method_fn = Reflect::get(obj, &JsValue::from_str(method))
            .map_err(|e| format!("Failed to get method {method}: {e:?}"))?;
        let method_fn = method_fn
            .dyn_into::<Function>()
            .map_err(|_| format!("{method} is not a function"))?;

        let args_array = Array::new();
        for arg in args {
            args_array.push(arg);
        }

        method_fn
            .apply(obj, &args_array)
            .map_err(|e| format!("Failed to call {method}: {e:?}"))?;
        Ok(())
    }

    // ---------------------------------------------------------------------
    // Geometry builders
    // ---------------------------------------------------------------------

    /// Build a Float32Array from a slice of f32 values.
    fn float32_array(values: &[f32]) -> js_sys::Float32Array {
        let array = js_sys::Float32Array::new_with_length(values.len() as u32);
        for (i, v) in values.iter().enumerate() {
            array.set_index(i as u32, *v);
        }
        array
    }

    /// Build a Uint32Array from a slice of u32 values.
    fn uint32_array(values: &[u32]) -> js_sys::Uint32Array {
        let array = js_sys::Uint32Array::new_with_length(values.len() as u32);
        for (i, v) in values.iter().enumerate() {
            array.set_index(i as u32, *v);
        }
        array
    }

    /// Create a BufferGeometry from positions, optional normals, optional UVs
    /// and optional triangle indices.
    fn build_geometry(
        &self,
        positions: &[[f64; 3]],
        normals: &[[f32; 3]],
        uvs: &[[f32; 2]],
        triangles: &[[u32; 3]],
    ) -> Result<Object, String> {
        let geometry = Self::call_constructor(&self.three, "BufferGeometry")?;

        // Positions: flatten to f32.
        let mut pos_flat = Vec::with_capacity(positions.len() * 3);
        for p in positions {
            pos_flat.push(p[0] as f32);
            pos_flat.push(p[1] as f32);
            pos_flat.push(p[2] as f32);
        }
        let pos_array = Self::float32_array(&pos_flat);
        let pos_attr = Self::call_constructor_with_args(
            &self.three,
            "BufferAttribute",
            &[pos_array.into(), JsValue::from_f64(3.0)],
        )?;
        Self::call_method_void(
            &geometry,
            "setAttribute",
            &[JsValue::from_str("position"), pos_attr.into()],
        )?;

        // Normals (optional).
        if !normals.is_empty() && normals.len() == positions.len() {
            let mut norm_flat = Vec::with_capacity(normals.len() * 3);
            for n in normals {
                norm_flat.push(n[0]);
                norm_flat.push(n[1]);
                norm_flat.push(n[2]);
            }
            let norm_array = Self::float32_array(&norm_flat);
            let norm_attr = Self::call_constructor_with_args(
                &self.three,
                "BufferAttribute",
                &[norm_array.into(), JsValue::from_f64(3.0)],
            )?;
            Self::call_method_void(
                &geometry,
                "setAttribute",
                &[JsValue::from_str("normal"), norm_attr.into()],
            )?;
        } else {
            // Compute normals if not provided.
            let _ = Self::call_method(&geometry, "computeVertexNormals", &[]);
        }

        // UVs (optional).
        if !uvs.is_empty() && uvs.len() == positions.len() {
            let mut uv_flat = Vec::with_capacity(uvs.len() * 2);
            for uv in uvs {
                uv_flat.push(uv[0]);
                uv_flat.push(uv[1]);
            }
            let uv_array = Self::float32_array(&uv_flat);
            let uv_attr = Self::call_constructor_with_args(
                &self.three,
                "BufferAttribute",
                &[uv_array.into(), JsValue::from_f64(2.0)],
            )?;
            Self::call_method_void(
                &geometry,
                "setAttribute",
                &[JsValue::from_str("uv"), uv_attr.into()],
            )?;
        }

        // Indices (optional).
        if !triangles.is_empty() {
            let mut idx_flat = Vec::with_capacity(triangles.len() * 3);
            for tri in triangles {
                idx_flat.push(tri[0]);
                idx_flat.push(tri[1]);
                idx_flat.push(tri[2]);
            }
            let idx_array = Self::uint32_array(&idx_flat);
            let idx_attr = Self::call_constructor_with_args(
                &self.three,
                "BufferAttribute",
                &[idx_array.into(), JsValue::from_f64(1.0)],
            )?;
            Self::call_method_void(&geometry, "setIndex", &[idx_attr.into()])?;
        }

        Ok(geometry)
    }

    /// Remove the currently loaded asset from the scene and dispose it.
    fn clear_current_asset(&mut self) {
        if let Some(asset) = self.current_asset.take() {
            let _ = Self::call_method_void(&self.scene, "remove", &[asset.clone().into()]);
            // Dispose geometry and material.
            if let Ok(geometry) = Reflect::get(&asset, &JsValue::from_str("geometry"))
                .and_then(|g| g.dyn_into::<Object>())
            {
                let _ = Self::call_method(&geometry, "dispose", &[]);
            }
            if let Ok(material) = Reflect::get(&asset, &JsValue::from_str("material")) {
                // Multi-material meshes carry an array of materials.
                if let Ok(materials) = material.clone().dyn_into::<Array>() {
                    for i in 0..materials.length() {
                        if let Ok(single) = materials.get(i).dyn_into::<Object>() {
                            let _ = Self::call_method(&single, "dispose", &[]);
                        }
                    }
                } else if let Ok(single) = material.dyn_into::<Object>() {
                    let _ = Self::call_method(&single, "dispose", &[]);
                }
            }
        }
    }

    /// Load a mesh asset from an asset handle (OBJ text source).
    pub fn load_mesh(&mut self, handle: &ViewerAssetHandle) -> Result<(), String> {
        if handle.kind != ViewerAssetKind::Mesh {
            return Err(format!("Expected mesh asset, got {:?}", handle.kind));
        }

        // Parse the OBJ data using the core parser.
        let mesh = img2mesh_core::artifact_io::parse_mesh(
            handle.source.as_bytes(),
            img2mesh_core::artifact_io::MeshFormat::Obj,
        )
        .map_err(|e| format!("Failed to parse mesh: {e}"))?;

        let name = handle
            .display_name
            .as_deref()
            .unwrap_or(handle.asset_id.as_str());
        self.add_mesh_object(&mesh, name, &[])
    }

    /// Load a mesh from raw bytes, detecting GLB/OBJ/STL from the content.
    ///
    /// `mtl` carries optional Wavefront MTL library bytes; when the OBJ
    /// references materials by name, they are resolved against this library
    /// (names missing from the library get deterministic fallback colors).
    pub fn load_mesh_bytes(
        &mut self,
        data: &[u8],
        display_name: &str,
        mtl: &[u8],
    ) -> Result<(), String> {
        let format = img2mesh_core::artifact_io::detect_mesh_format(data)
            .ok_or_else(|| "Could not detect mesh format from file content".to_string())?;
        let mesh = img2mesh_core::artifact_io::parse_mesh(data, format)
            .map_err(|e| format!("Failed to parse mesh: {e}"))?;
        let library = if mtl.is_empty() {
            Vec::new()
        } else {
            img2mesh_core::artifact_io::parse_mtl(mtl)
                .map_err(|e| format!("Failed to parse MTL library: {e}"))?
        };
        self.add_mesh_object(&mesh, display_name, &library)
    }

    /// Convert an RGB color in 0..1 to a CSS hex string for Three.js.
    fn rgb_to_hex(color: [f32; 3]) -> String {
        let to_u8 = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u8;
        format!(
            "#{:02x}{:02x}{:02x}",
            to_u8(color[0]),
            to_u8(color[1]),
            to_u8(color[2])
        )
    }

    /// Build a Three.js Mesh from a parsed mesh and add it to the scene.
    ///
    /// When the mesh carries per-triangle `usemtl` assignments, consecutive
    /// triangles sharing a material are grouped with `BufferGeometry.addGroup`
    /// and rendered with one `MeshStandardMaterial` per resolved material.
    fn add_mesh_object(
        &mut self,
        mesh: &img2mesh_core::artifact_io::ImportedMesh,
        name: &str,
        library: &[img2mesh_core::artifact_io::MtlMaterial],
    ) -> Result<(), String> {
        self.clear_current_asset();

        let geometry =
            self.build_geometry(&mesh.vertices, &mesh.normals, &mesh.uvs, &mesh.triangles)?;

        let has_materials = mesh.face_materials.iter().any(|m| m.is_some());
        let mesh_object = if has_materials {
            let (indices, materials) =
                img2mesh_core::artifact_io::resolve_face_materials(&mesh.face_materials, library);

            // Group consecutive triangles by material index.
            let mut groups: Vec<(usize, usize, usize)> = Vec::new(); // (material, start, count)
            let mut current = indices.first().copied().unwrap_or(0);
            let mut start = 0usize;
            for (i, &index) in indices.iter().enumerate() {
                if index != current {
                    groups.push((current, start, i - start));
                    current = index;
                    start = i;
                }
            }
            if !indices.is_empty() {
                groups.push((current, start, indices.len() - start));
            }
            for (material_index, start, count) in &groups {
                Self::call_method_void(
                    &geometry,
                    "addGroup",
                    &[
                        JsValue::from_f64(*start as f64 * 3.0),
                        JsValue::from_f64(*count as f64 * 3.0),
                        JsValue::from_f64(*material_index as f64),
                    ],
                )?;
            }

            let materials_array = Array::new();
            for material in &materials {
                let material_options = js_sys::Object::new();
                Reflect::set(
                    &material_options,
                    &JsValue::from_str("color"),
                    &JsValue::from_str(&Self::rgb_to_hex(material.color)),
                )
                .map_err(|e| format!("Failed to set material color: {e:?}"))?;
                Reflect::set(
                    &material_options,
                    &JsValue::from_str("roughness"),
                    &JsValue::from_f64(0.3),
                )
                .map_err(|e| format!("Failed to set material roughness: {e:?}"))?;
                if material.opacity < 1.0 {
                    Reflect::set(
                        &material_options,
                        &JsValue::from_str("transparent"),
                        &JsValue::from_bool(true),
                    )
                    .map_err(|e| format!("Failed to set material transparency: {e:?}"))?;
                    Reflect::set(
                        &material_options,
                        &JsValue::from_str("opacity"),
                        &JsValue::from_f64(material.opacity as f64),
                    )
                    .map_err(|e| format!("Failed to set material opacity: {e:?}"))?;
                }
                let material_object = Self::call_constructor_with_args(
                    &self.three,
                    "MeshStandardMaterial",
                    &[material_options.into()],
                )?;
                let _ = Reflect::set(
                    &material_object,
                    &JsValue::from_str("side"),
                    &JsValue::from_f64(2.0), // DoubleSide
                );
                materials_array.push(&material_object);
            }

            Self::call_constructor_with_args(
                &self.three,
                "Mesh",
                &[geometry.into(), materials_array.into()],
            )?
        } else {
            // MeshStandardMaterial takes a single options object, not
            // positional (color, roughness) arguments.
            let material_options = js_sys::Object::new();
            js_sys::Reflect::set(
                &material_options,
                &JsValue::from_str("color"),
                &JsValue::from_str("#6fa9ff"),
            )
            .map_err(|e| format!("Failed to set material color: {e:?}"))?;
            js_sys::Reflect::set(
                &material_options,
                &JsValue::from_str("roughness"),
                &JsValue::from_f64(0.3),
            )
            .map_err(|e| format!("Failed to set material roughness: {e:?}"))?;
            let material = Self::call_constructor_with_args(
                &self.three,
                "MeshStandardMaterial",
                &[material_options.into()],
            )?;
            let _ = Reflect::set(
                &material,
                &JsValue::from_str("side"),
                &JsValue::from_f64(2.0), // DoubleSide
            );

            Self::call_constructor_with_args(
                &self.three,
                "Mesh",
                &[geometry.into(), material.into()],
            )?
        };
        let _ = Reflect::set(
            &mesh_object,
            &JsValue::from_str("name"),
            &JsValue::from_str(name),
        );

        Self::call_method_void(&self.scene, "add", &[mesh_object.clone().into()])?;
        self.current_asset = Some(mesh_object);
        Ok(())
    }

    /// Load a point cloud from raw bytes, detecting PLY, LAS or XYZ from the content.
    pub fn load_point_cloud_bytes(
        &mut self,
        data: &[u8],
        _display_name: &str,
    ) -> Result<(), String> {
        if data.starts_with(b"LASF") {
            let cloud = img2mesh_core::las::parse_las(data)
                .map_err(|e| format!("Failed to parse LAS: {e}"))?;
            let dense = cloud.to_dense_point_cloud();
            return self.load_point_cloud_data(&dense.positions, &dense.colors);
        }
        let format = if data.starts_with(b"ply") {
            img2mesh_core::artifact_io::PointCloudFormat::Ply
        } else {
            img2mesh_core::artifact_io::PointCloudFormat::Xyz
        };
        let cloud = img2mesh_core::artifact_io::parse_point_cloud(data, format)
            .map_err(|e| format!("Failed to parse point cloud: {e}"))?;
        self.load_point_cloud_data(&cloud.positions, &cloud.colors)
    }

    /// Load point cloud data directly.
    pub fn load_point_cloud_data(
        &mut self,
        positions: &[[f64; 3]],
        colors: &[[f32; 3]],
    ) -> Result<(), String> {
        self.clear_current_asset();

        let geometry = self.build_geometry(positions, &[], &[], &[])?;

        let material = Self::call_constructor(&self.three, "PointsMaterial")?;
        let _ = Reflect::set(
            &material,
            &JsValue::from_str("size"),
            &JsValue::from_f64(0.05),
        );
        let _ = Reflect::set(
            &material,
            &JsValue::from_str("sizeAttenuation"),
            &JsValue::from_bool(true),
        );

        // Vertex colors if available.
        if !colors.is_empty() && colors.len() == positions.len() {
            let mut color_flat = Vec::with_capacity(colors.len() * 3);
            for c in colors {
                color_flat.push(c[0]);
                color_flat.push(c[1]);
                color_flat.push(c[2]);
            }
            let color_array = Self::float32_array(&color_flat);
            let color_attr = Self::call_constructor_with_args(
                &self.three,
                "BufferAttribute",
                &[color_array.into(), JsValue::from_f64(3.0)],
            )?;
            Self::call_method_void(
                &geometry,
                "setAttribute",
                &[JsValue::from_str("color"), color_attr.into()],
            )?;
            let _ = Reflect::set(
                &material,
                &JsValue::from_str("vertexColors"),
                &JsValue::from_bool(true),
            );
        }

        let points = Self::call_constructor_with_args(
            &self.three,
            "Points",
            &[geometry.into(), material.into()],
        )?;

        Self::call_method_void(&self.scene, "add", &[points.clone().into()])?;
        self.current_asset = Some(points);
        Ok(())
    }

    /// Load Gaussian splats from raw bytes with the dedicated splat renderer.
    ///
    /// Supports PLY (ASCII) and `.splat` (32-byte LE records) formats,
    /// detected automatically from the content.
    ///
    /// Returns the number of splats rendered and the number culled.
    pub fn load_splat_bytes(
        &mut self,
        data: &[u8],
        display_name: &str,
    ) -> Result<(usize, usize), String> {
        let cloud = img2mesh_core::gaussian_splat::parse_splat_data(data)
            .map_err(|e| format!("Failed to parse splats: {e}"))?;
        self.load_splat_cloud(&cloud, display_name)
    }

    /// Render a splat cloud with a dedicated point-sprite shader.
    ///
    /// Each splat gets per-splat size (from anisotropic scale), opacity and
    /// color as vertex attributes, blended with a soft Gaussian falloff.
    /// This is a point-sprite approximation of 3DGS: it does not project
    /// oriented ellipses or depth-sort splats. Full sorted 3DGS rendering
    /// remains a documented limitation.
    ///
    /// # Culling and diagnostics
    ///
    /// Splats with opacity below 0.01 are culled. The method returns the
    /// number of splats rendered and the number culled.
    pub fn load_splat_cloud(
        &mut self,
        cloud: &img2mesh_core::gaussian_splat::GaussianSplatCloud,
        display_name: &str,
    ) -> Result<(usize, usize), String> {
        self.clear_current_asset();

        let total_count = cloud.splats.len();
        let mut positions = Vec::with_capacity(total_count * 3);
        let mut scales = Vec::with_capacity(total_count * 3);
        let mut colors = Vec::with_capacity(total_count * 3);
        let mut opacities = Vec::with_capacity(total_count);
        let mut culled = 0usize;
        for s in &cloud.splats {
            // Cull nearly-transparent splats.
            if s.opacity < 0.01 {
                culled += 1;
                continue;
            }
            positions.push(s.position[0]);
            positions.push(s.position[1]);
            positions.push(s.position[2]);
            scales.extend_from_slice(&s.scale);
            colors.extend_from_slice(&s.color);
            opacities.push(s.opacity);
        }
        let count = positions.len() / 3;

        let geometry = Self::call_constructor(&self.three, "BufferGeometry")?;
        let pos_attr = Self::call_constructor_with_args(
            &self.three,
            "BufferAttribute",
            &[
                Self::float32_array(&positions).into(),
                JsValue::from_f64(3.0),
            ],
        )?;
        Self::call_method_void(
            &geometry,
            "setAttribute",
            &[JsValue::from_str("position"), pos_attr.into()],
        )?;
        let scale_attr = Self::call_constructor_with_args(
            &self.three,
            "BufferAttribute",
            &[Self::float32_array(&scales).into(), JsValue::from_f64(3.0)],
        )?;
        Self::call_method_void(
            &geometry,
            "setAttribute",
            &[JsValue::from_str("aScale"), scale_attr.into()],
        )?;
        let color_attr = Self::call_constructor_with_args(
            &self.three,
            "BufferAttribute",
            &[Self::float32_array(&colors).into(), JsValue::from_f64(3.0)],
        )?;
        Self::call_method_void(
            &geometry,
            "setAttribute",
            &[JsValue::from_str("aColor"), color_attr.into()],
        )?;
        let opacity_attr = Self::call_constructor_with_args(
            &self.three,
            "BufferAttribute",
            &[
                Self::float32_array(&opacities).into(),
                JsValue::from_f64(1.0),
            ],
        )?;
        Self::call_method_void(
            &geometry,
            "setAttribute",
            &[JsValue::from_str("aOpacity"), opacity_attr.into()],
        )?;

        // Dedicated splat shader material: per-splat size/opacity/color.
        let params = Object::new();
        Reflect::set(
            &params,
            &JsValue::from_str("vertexShader"),
            &JsValue::from_str(SPLAT_VERTEX_SHADER),
        )
        .map_err(|e| format!("Failed to set splat vertex shader: {e:?}"))?;
        Reflect::set(
            &params,
            &JsValue::from_str("fragmentShader"),
            &JsValue::from_str(SPLAT_FRAGMENT_SHADER),
        )
        .map_err(|e| format!("Failed to set splat fragment shader: {e:?}"))?;
        Reflect::set(&params, &JsValue::from_str("transparent"), &JsValue::TRUE)
            .map_err(|e| format!("Failed to set splat transparency: {e:?}"))?;
        Reflect::set(&params, &JsValue::from_str("depthWrite"), &JsValue::FALSE)
            .map_err(|e| format!("Failed to set splat depth write: {e:?}"))?;
        let material =
            Self::call_constructor_with_args(&self.three, "ShaderMaterial", &[params.into()])?;

        let points = Self::call_constructor_with_args(
            &self.three,
            "Points",
            &[geometry.into(), material.into()],
        )?;
        let _ = Reflect::set(
            &points,
            &JsValue::from_str("name"),
            &JsValue::from_str(display_name),
        );

        Self::call_method_void(&self.scene, "add", &[points.clone().into()])?;
        self.current_asset = Some(points);
        Ok((count, culled))
    }

    // ---------------------------------------------------------------------
    // Settings and camera
    // ---------------------------------------------------------------------

    /// Update scene settings.
    pub fn update_settings(&mut self, settings: &SceneSettings) -> Result<(), String> {
        // Background color.
        let bg_color = Self::call_constructor(&self.three, "Color")?;
        let set_rgb = Reflect::get(&bg_color, &JsValue::from_str("setRGB"))
            .map_err(|e| format!("Failed to get setRGB: {e:?}"))?
            .dyn_into::<Function>()
            .map_err(|_| "setRGB is not a function".to_string())?;
        let args = Array::new();
        args.push(&JsValue::from_f64(settings.background_color[0] as f64));
        args.push(&JsValue::from_f64(settings.background_color[1] as f64));
        args.push(&JsValue::from_f64(settings.background_color[2] as f64));
        set_rgb
            .apply(&bg_color, &args)
            .map_err(|e| format!("Failed to call setRGB: {e:?}"))?;
        let _ = Reflect::set(&self.scene, &JsValue::from_str("background"), &bg_color);

        // Grid and axes visibility.
        if let Some(grid) = &self.grid {
            let _ = Reflect::set(
                grid,
                &JsValue::from_str("visible"),
                &JsValue::from_bool(settings.show_grid),
            );
        }
        if let Some(axes) = &self.axes {
            let _ = Reflect::set(
                axes,
                &JsValue::from_str("visible"),
                &JsValue::from_bool(settings.show_axes),
            );
        }

        // Lighting intensity.
        if let Some(ambient) = &self.ambient_light {
            let _ = Reflect::set(
                ambient,
                &JsValue::from_str("intensity"),
                &JsValue::from_f64(settings.lighting.ambient_intensity as f64),
            );
        }
        if let Some(directional) = &self.directional_light {
            let _ = Reflect::set(
                directional,
                &JsValue::from_str("intensity"),
                &JsValue::from_f64(settings.lighting.directional_intensity as f64),
            );
            let dir = Array::new();
            dir.push(&JsValue::from_f64(
                settings.lighting.directional_direction[0] as f64,
            ));
            dir.push(&JsValue::from_f64(
                settings.lighting.directional_direction[1] as f64,
            ));
            dir.push(&JsValue::from_f64(
                settings.lighting.directional_direction[2] as f64,
            ));
            let _ = Reflect::set(directional, &JsValue::from_str("position"), &dir);
        }

        // Point cloud settings.
        if let Some(asset) = &self.current_asset
            && let Ok(material) = Reflect::get(asset, &JsValue::from_str("material"))
                .and_then(|m| m.dyn_into::<Object>())
        {
            let _ = Reflect::set(
                &material,
                &JsValue::from_str("size"),
                &JsValue::from_f64(settings.point_cloud.point_size as f64 * 0.025),
            );
        }

        // Mesh render mode.
        if let Some(asset) = &self.current_asset
            && let Ok(material) = Reflect::get(asset, &JsValue::from_str("material"))
                .and_then(|m| m.dyn_into::<Object>())
        {
            match settings.mesh.render_mode.as_str() {
                "wireframe" => {
                    let _ = Reflect::set(
                        &material,
                        &JsValue::from_str("wireframe"),
                        &JsValue::from_bool(true),
                    );
                }
                _ => {
                    let _ = Reflect::set(
                        &material,
                        &JsValue::from_str("wireframe"),
                        &JsValue::from_bool(false),
                    );
                }
            }
        }

        Ok(())
    }

    /// Reset the camera to default settings.
    pub fn reset_camera(&mut self) {
        let mut orbit = self.orbit.borrow_mut();
        orbit.target = [0.0, 0.0, 0.0];
        orbit.radius = 5.0;
        orbit.theta = std::f64::consts::FRAC_PI_4;
        orbit.phi = 1.1;
        orbit.apply_to_camera(&self.camera);
    }

    /// Frame the current asset by fitting the camera to its bounding box.
    pub fn frame_asset(&mut self) {
        let Some(asset) = &self.current_asset else {
            return;
        };

        // Get geometry and compute its bounding box.
        let Ok(geometry) = Reflect::get(asset, &JsValue::from_str("geometry"))
            .and_then(|g| g.dyn_into::<Object>())
        else {
            return;
        };
        let _ = Self::call_method_void(&geometry, "computeBoundingBox", &[]);

        // Read geometry.boundingBox (a Box3 with min/max Vector3).
        let Some(bbox) = Reflect::get(&geometry, &JsValue::from_str("boundingBox"))
            .ok()
            .and_then(|b| b.dyn_into::<Object>().ok())
        else {
            return;
        };
        let Some(min) = Reflect::get(&bbox, &JsValue::from_str("min"))
            .ok()
            .and_then(|m| m.dyn_into::<Object>().ok())
        else {
            return;
        };
        let Some(max) = Reflect::get(&bbox, &JsValue::from_str("max"))
            .ok()
            .and_then(|m| m.dyn_into::<Object>().ok())
        else {
            return;
        };

        let get_coord = |obj: &Object, key: &str| -> f64 {
            Reflect::get(obj, &JsValue::from_str(key))
                .ok()
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0)
        };
        let center = [
            (get_coord(&min, "x") + get_coord(&max, "x")) / 2.0,
            (get_coord(&min, "y") + get_coord(&max, "y")) / 2.0,
            (get_coord(&min, "z") + get_coord(&max, "z")) / 2.0,
        ];
        let size = [
            get_coord(&max, "x") - get_coord(&min, "x"),
            get_coord(&max, "y") - get_coord(&min, "y"),
            get_coord(&max, "z") - get_coord(&min, "z"),
        ];
        let max_dim = size.iter().copied().fold(0.0_f64, f64::max).max(0.1);

        let mut orbit = self.orbit.borrow_mut();
        orbit.target = center;
        orbit.radius = max_dim * 2.0;
        orbit.apply_to_camera(&self.camera);
    }

    /// Content-box width of an element (clientWidth minus horizontal padding).
    fn container_content_width(el: &web_sys::HtmlElement) -> u32 {
        let style = web_sys::window()
            .and_then(|w| w.get_computed_style(el).ok())
            .flatten();
        let padding = |key: &str| -> f64 {
            style
                .as_ref()
                .and_then(|s| s.get_property_value(key).ok())
                .and_then(|v| v.parse::<f64>().ok())
                .unwrap_or(0.0)
                .max(0.0)
        };
        let horizontal = padding("padding-left") + padding("padding-right");
        (el.client_width() as f64 - horizontal).max(0.0) as u32
    }

    /// Content-box height of an element (clientHeight minus vertical padding).
    fn container_content_height(el: &web_sys::HtmlElement) -> u32 {
        let style = web_sys::window()
            .and_then(|w| w.get_computed_style(el).ok())
            .flatten();
        let padding = |key: &str| -> f64 {
            style
                .as_ref()
                .and_then(|s| s.get_property_value(key).ok())
                .and_then(|v| v.parse::<f64>().ok())
                .unwrap_or(0.0)
                .max(0.0)
        };
        let vertical = padding("padding-top") + padding("padding-bottom");
        (el.client_height() as f64 - vertical).max(0.0) as u32
    }

    /// Re-sync the drawing buffer and camera aspect to the container's
    /// current content size. No-op while the panel is hidden (zero size).
    ///
    /// The container (not the canvas) is measured: Three.js `setSize` writes
    /// inline `width`/`height` styles onto the canvas, so reading the canvas
    /// back would return the previously-set size and never grow.
    pub fn sync_size(&mut self) {
        let width = Self::container_content_width(&self.container);
        let height = Self::container_content_height(&self.container);
        if width == 0 || height == 0 {
            return;
        }
        let _ = Self::call_method_void(
            &self.renderer,
            "setSize",
            &[
                JsValue::from_f64(width as f64),
                JsValue::from_f64(height as f64),
            ],
        );
        let _ = Reflect::set(
            &self.camera,
            &JsValue::from_str("aspect"),
            &JsValue::from_f64(width as f64 / height as f64),
        );
        if let Ok(update) = Reflect::get(&self.camera, &JsValue::from_str("updateProjectionMatrix"))
            && let Ok(update_fn) = update.dyn_into::<Function>()
        {
            let _ = update_fn.apply(&self.camera, &Array::new());
        }
    }

    // ---------------------------------------------------------------------
    // Render loop
    // ---------------------------------------------------------------------

    /// Start the continuous render loop.
    pub fn start_render_loop(&mut self) -> Result<(), String> {
        if self.disposed {
            return Err("Viewer is disposed".to_string());
        }

        let scene = self.scene.clone();
        let camera = self.camera.clone();
        let renderer = self.renderer.clone();

        let closure_rc: RenderClosure = Rc::new(RefCell::new(None));
        {
            let closure_clone = Rc::clone(&closure_rc);
            let window_for_closure = self.window.clone();
            let closure = Closure::wrap(Box::new(move || {
                // Render the scene.
                let _ = Self::call_method_void(
                    &renderer,
                    "render",
                    &[scene.clone().into(), camera.clone().into()],
                );
                // Schedule the next frame.
                if let Some(c) = closure_clone.borrow().as_ref() {
                    let _ = window_for_closure.request_animation_frame(c.as_ref().unchecked_ref());
                }
            }) as Box<dyn FnMut()>);
            *closure_rc.borrow_mut() = Some(closure);
        }

        if let Some(c) = closure_rc.borrow().as_ref() {
            let id = self
                .window
                .request_animation_frame(c.as_ref().unchecked_ref())
                .map_err(|e| format!("Failed to request animation frame: {e:?}"))?;
            self.animation_id = Some(id);
        }

        self.render_closure = Some(closure_rc);
        Ok(())
    }

    // ---------------------------------------------------------------------
    // Orbit controls
    // ---------------------------------------------------------------------

    /// Set up pointer and wheel event listeners for orbit controls.
    fn setup_controls(&mut self) {
        let orbit = Rc::clone(&self.orbit);
        let camera = self.camera.clone();

        // Pointer down: start dragging.
        let orbit_down = Rc::clone(&orbit);
        let down_closure = Closure::wrap(Box::new(move |event: web_sys::PointerEvent| {
            let mut state = orbit_down.borrow_mut();
            state.dragging = true;
            state.last_x = event.client_x() as f64;
            state.last_y = event.client_y() as f64;
        }) as Box<dyn FnMut(web_sys::PointerEvent)>);
        let _ = self
            .canvas
            .add_event_listener_with_callback("pointerdown", down_closure.as_ref().unchecked_ref());
        self.pointer_down = Some(down_closure);

        // Pointer move: orbit camera.
        let orbit_move = Rc::clone(&orbit);
        let camera_move = camera.clone();
        let move_closure = Closure::wrap(Box::new(move |event: web_sys::PointerEvent| {
            let mut state = orbit_move.borrow_mut();
            if !state.dragging {
                return;
            }
            let dx = event.client_x() as f64 - state.last_x;
            let dy = event.client_y() as f64 - state.last_y;
            state.last_x = event.client_x() as f64;
            state.last_y = event.client_y() as f64;

            state.theta -= dx * 0.01;
            state.phi -= dy * 0.01;
            // Clamp phi to avoid flipping.
            state.phi = state.phi.clamp(0.01, std::f64::consts::PI - 0.01);

            state.apply_to_camera(&camera_move);
        }) as Box<dyn FnMut(web_sys::PointerEvent)>);
        let _ = self
            .canvas
            .add_event_listener_with_callback("pointermove", move_closure.as_ref().unchecked_ref());
        self.pointer_move = Some(move_closure);

        // Pointer up: stop dragging.
        let orbit_up = Rc::clone(&orbit);
        let up_closure = Closure::wrap(Box::new(move |_event: web_sys::PointerEvent| {
            orbit_up.borrow_mut().dragging = false;
        }) as Box<dyn FnMut(web_sys::PointerEvent)>);
        let _ = self
            .canvas
            .add_event_listener_with_callback("pointerup", up_closure.as_ref().unchecked_ref());
        self.pointer_up = Some(up_closure);

        // Wheel: zoom.
        let orbit_wheel = Rc::clone(&orbit);
        let camera_wheel = camera.clone();
        let wheel_closure = Closure::wrap(Box::new(move |event: web_sys::WheelEvent| {
            let mut state = orbit_wheel.borrow_mut();
            let delta: f64 = if event.delta_y() > 0.0 { 1.0 } else { -1.0 };
            state.radius *= (1.0 + delta * 0.1).exp();
            state.radius = state.radius.clamp(0.1, 1000.0);
            state.apply_to_camera(&camera_wheel);
        }) as Box<dyn FnMut(web_sys::WheelEvent)>);
        let _ = self
            .canvas
            .add_event_listener_with_callback("wheel", wheel_closure.as_ref().unchecked_ref());
        self.wheel = Some(wheel_closure);
    }

    // ---------------------------------------------------------------------
    // Capabilities and disposal
    // ---------------------------------------------------------------------

    /// Get viewer capabilities.
    pub fn get_capabilities(&self) -> Result<ViewerCapabilities, String> {
        // Check WebGL2 support.
        let webgl2 = Reflect::get(&self.window, &JsValue::from_str("WebGL2RenderingContext"))
            .map(|v| !v.is_undefined() && !v.is_null())
            .unwrap_or(false);

        // Check WebGPU support.
        let webgpu = Reflect::get(&self.window, &JsValue::from_str("gpu"))
            .map(|v| !v.is_undefined() && !v.is_null())
            .unwrap_or(false);

        // Query max texture size from the renderer.
        let max_texture_size = Reflect::get(&self.renderer, &JsValue::from_str("capabilities"))
            .ok()
            .and_then(|caps| caps.dyn_into::<Object>().ok())
            .and_then(|caps| {
                Reflect::get(&caps, &JsValue::from_str("getMaxTextureSize"))
                    .ok()
                    .and_then(|f| f.dyn_into::<Function>().ok())
                    .and_then(|f| f.call0(&caps).ok())
                    .and_then(|v| v.as_f64())
            })
            .unwrap_or(4096.0) as u32;

        Ok(ViewerCapabilities {
            webgl2,
            webgpu,
            max_texture_size,
            max_vertex_uniforms: None,
            mesh_formats: vec!["obj".to_string(), "stl".to_string()],
            point_cloud_formats: vec!["ply".to_string(), "xyz".to_string()],
            splat_formats: vec!["ply".to_string()],
        })
    }

    /// Dispose the viewer and release all resources.
    pub fn dispose(&mut self) {
        if self.disposed {
            return;
        }
        self.disposed = true;

        // Cancel the animation frame.
        if let Some(id) = self.animation_id.take() {
            let _ = self.window.cancel_animation_frame(id);
        }

        // Break the render closure reference cycle: drop the Closure (which
        // holds the inner Rc clone) before dropping the outer Rc.
        if let Some(closure_rc) = self.render_closure.take() {
            *closure_rc.borrow_mut() = None;
        }

        // Remove event listeners.
        if let Some(closure) = self.pointer_down.take() {
            let _ = self.canvas.remove_event_listener_with_callback(
                "pointerdown",
                closure.as_ref().unchecked_ref(),
            );
        }
        if let Some(closure) = self.pointer_move.take() {
            let _ = self.canvas.remove_event_listener_with_callback(
                "pointermove",
                closure.as_ref().unchecked_ref(),
            );
        }
        if let Some(closure) = self.pointer_up.take() {
            let _ = self
                .canvas
                .remove_event_listener_with_callback("pointerup", closure.as_ref().unchecked_ref());
        }
        if let Some(closure) = self.wheel.take() {
            let _ = self
                .canvas
                .remove_event_listener_with_callback("wheel", closure.as_ref().unchecked_ref());
        }

        // Clear the current asset.
        self.clear_current_asset();

        // Dispose grid and axes.
        if let Some(grid) = self.grid.take() {
            let _ = Self::call_method(&grid, "dispose", &[]);
        }
        if let Some(axes) = self.axes.take() {
            let _ = Self::call_method(&axes, "dispose", &[]);
        }

        // Dispose the renderer.
        let _ = Self::call_method(&self.renderer, "dispose", &[]);
    }
}

impl Drop for ThreeJsViewer {
    fn drop(&mut self) {
        self.dispose();
    }
}
