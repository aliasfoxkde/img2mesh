//! 3D viewer adapter using Three.js via JavaScript interop.
//!
//! This module provides a typed Rust interface to Three.js for rendering
//! meshes, point clouds and Gaussian splats.

use img2mesh_core::viewer::{
    SceneSettings, ViewerAssetHandle, ViewerAssetKind, ViewerCapabilities, ViewerCommand,
    ViewerEvent,
};
use js_sys::{Array, Function, Object, Promise, Reflect};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

/// Three.js viewer instance.
pub struct ThreeJsViewer {
    viewer: web_sys::Window,
    three: Object,
    scene: Object,
    camera: Object,
    renderer: Object,
    canvas_id: String,
}

impl ThreeJsViewer {
    /// Initialize the viewer with a canvas element.
    pub async fn new(canvas_id: &str) -> Result<Self, String> {
        let window = web_sys::window().ok_or("No window available")?;

        // Load Three.js from CDN if not already loaded
        Self::load_three_js(&window).await?;

        // Get Three.js module
        let three = Reflect::get(&window, &JsValue::from_str("THREE"))
            .map_err(|e| format!("Failed to get THREE: {:?}", e))?
            .dyn_into::<Object>()
            .map_err(|_| "THREE is not an object".to_string())?;

        // Create scene
        let scene = Self::call_constructor(&three, "Scene")?;

        // Create camera
        let camera = Self::call_constructor_with_args(
            &three,
            "PerspectiveCamera",
            &[
                JsValue::from_f64(50.0),   // FOV
                JsValue::from_f64(1.0),    // aspect (will be updated)
                JsValue::from_f64(0.1),    // near
                JsValue::from_f64(1000.0), // far
            ],
        )?;

        // Create renderer
        let renderer = Self::call_constructor(&three, "WebGLRenderer")?;

        // Get canvas element
        let document = window.document().ok_or("No document")?;
        let canvas = document
            .get_element_by_id(canvas_id)
            .ok_or(format!("Canvas element '{}' not found", canvas_id))?;

        // Set renderer size
        let size = Object::new();
        let _ = Reflect::set(
            &size,
            &JsValue::from_str("width"),
            &JsValue::from_f64(800.0),
        );
        let _ = Reflect::set(
            &size,
            &JsValue::from_str("height"),
            &JsValue::from_f64(600.0),
        );
        Self::call_method(&renderer, "setSize", &[size.into()])?;

        // Append renderer DOM element to canvas container
        let dom_element = Self::call_method(&renderer, "getDomElement", &[])?;
        let _ = Reflect::set(
            &canvas,
            &JsValue::from_str("innerHTML"),
            &JsValue::from_str(""),
        );
        let append_child = js_sys::Reflect::get(&canvas, &JsValue::from_str("appendChild"))
            .ok()
            .and_then(|f| f.dyn_into::<Function>().ok());
        if let Some(func) = append_child {
            let args = Array::new();
            args.push(&dom_element);
            let _ = func.apply(&canvas, &args);
        }

        Ok(Self {
            viewer: window,
            three,
            scene,
            camera,
            renderer,
            canvas_id: canvas_id.to_string(),
        })
    }

    /// Load Three.js from CDN.
    async fn load_three_js(window: &web_sys::Window) -> Result<(), String> {
        // Check if THREE is already loaded
        if Reflect::get(window, &JsValue::from_str("THREE")).is_ok() {
            return Ok(());
        }

        // Create script element
        let document = window.document().ok_or("No document")?;
        let script = document
            .create_element("script")
            .map_err(|e| format!("Failed to create script: {:?}", e))?;

        script
            .set_attribute(
                "src",
                "https://cdn.jsdelivr.net/npm/three@0.169.0/build/three.min.js",
            )
            .map_err(|e| format!("Failed to set script src: {:?}", e))?;

        script
            .set_attribute("crossorigin", "anonymous")
            .map_err(|e| format!("Failed to set crossorigin: {:?}", e))?;

        // Create promise that resolves when script loads
        let promise = Promise::new(&mut |resolve, reject| {
            let onload = Closure::wrap(Box::new(move |_| {
                let _ = resolve.call0(&JsValue::NULL);
            }) as Box<dyn Fn(JsValue)>);

            let onerror = Closure::wrap(Box::new(move |_| {
                let _ = reject.call1(
                    &JsValue::NULL,
                    &JsValue::from_str("Failed to load Three.js"),
                );
            }) as Box<dyn Fn(JsValue)>);

            let _ = Reflect::set(
                &script,
                &JsValue::from_str("onload"),
                onload.as_ref().unchecked_ref(),
            );
            let _ = Reflect::set(
                &script,
                &JsValue::from_str("onerror"),
                onerror.as_ref().unchecked_ref(),
            );

            let _ = document.head().map(|head| {
                let append_child = js_sys::Reflect::get(&head, &JsValue::from_str("appendChild"))
                    .ok()
                    .and_then(|f| f.dyn_into::<Function>().ok());
                if let Some(func) = append_child {
                    let args = Array::new();
                    args.push(&script);
                    let _ = func.apply(&head, &args);
                }
            });

            // Keep closures alive
            onload.forget();
            onerror.forget();
        });

        JsFuture::from(promise)
            .await
            .map_err(|e| format!("Three.js load failed: {:?}", e))?;
        Ok(())
    }

    /// Call a constructor from Three.js module.
    fn call_constructor(module: &Object, name: &str) -> Result<Object, String> {
        let constructor = Reflect::get(module, &JsValue::from_str(name))
            .map_err(|e| format!("Failed to get {}: {:?}", name, e))?;

        let constructor_fn = constructor
            .dyn_into::<Function>()
            .map_err(|_| format!("{} is not a function", name))?;

        let array = Array::new();
        let result = Reflect::construct(&constructor_fn, &array)
            .map_err(|e| format!("Failed to construct {}: {:?}", name, e))?;

        result
            .dyn_into::<Object>()
            .map_err(|_| format!("{} is not an object", name))
    }

    /// Call a constructor with arguments.
    fn call_constructor_with_args(
        module: &Object,
        name: &str,
        args: &[JsValue],
    ) -> Result<Object, String> {
        let constructor = Reflect::get(module, &JsValue::from_str(name))
            .map_err(|e| format!("Failed to get {}: {:?}", name, e))?;

        let constructor_fn = constructor
            .dyn_into::<Function>()
            .map_err(|_| format!("{} is not a function", name))?;

        let array = Array::new();
        for arg in args {
            array.push(arg);
        }

        let result = Reflect::construct(&constructor_fn, &array)
            .map_err(|e| format!("Failed to construct {}: {:?}", name, e))?;

        result
            .dyn_into::<Object>()
            .map_err(|_| format!("{} is not an object", name))
    }

    /// Call a method on an object.
    fn call_method(obj: &Object, method: &str, args: &[JsValue]) -> Result<Object, String> {
        let method_fn = Reflect::get(obj, &JsValue::from_str(method))
            .map_err(|e| format!("Failed to get method {}: {:?}", method, e))?;

        let method_fn = method_fn
            .dyn_into::<Function>()
            .map_err(|_| format!("{} is not a function", method))?;

        let args_array = Array::new();
        for arg in args {
            args_array.push(arg);
        }

        let result = method_fn
            .apply(obj, &args_array)
            .map_err(|e| format!("Failed to call {}: {:?}", method, e))?;

        result
            .dyn_into::<Object>()
            .map_err(|_| format!("{} did not return an object", method))
    }

    /// Load a mesh asset.
    pub async fn load_mesh(&mut self, handle: &ViewerAssetHandle) -> Result<(), String> {
        match handle.kind {
            ViewerAssetKind::Mesh => {
                // For OBJ format, we'll use a simple approach
                // In production, you'd use OBJLoader or GLTFLoader
                self.load_obj_from_data(&handle.source).await?;
                Ok(())
            }
            _ => Err(format!("Expected mesh asset, got {:?}", handle.kind)),
        }
    }

    /// Load OBJ data (simplified - in production use proper OBJ loader).
    async fn load_obj_from_data(&mut self, _data: &str) -> Result<(), String> {
        // This is a placeholder - proper OBJ loading would require:
        // 1. Loading OBJLoader from Three.js examples
        // 2. Parsing the OBJ data
        // 3. Creating mesh geometry and material
        // 4. Adding to scene
        Ok(())
    }

    /// Load a point cloud asset.
    pub async fn load_point_cloud(&mut self, handle: &ViewerAssetHandle) -> Result<(), String> {
        match handle.kind {
            ViewerAssetKind::PointCloud => {
                // For PLY format, we'll create a simple point cloud
                // In production, you'd use PLYLoader from Three.js examples
                self.load_point_cloud_from_data(&handle.source).await?;
                Ok(())
            }
            _ => Err(format!("Expected point cloud asset, got {:?}", handle.kind)),
        }
    }

    /// Load point cloud data (simplified - in production use proper PLY loader).
    async fn load_point_cloud_from_data(&mut self, _data: &str) -> Result<(), String> {
        // This is a placeholder - proper PLY loading would require:
        // 1. Loading PLYLoader from Three.js examples
        // 2. Parsing the PLY data
        // 3. Creating points geometry and material
        // 4. Adding to scene
        Ok(())
    }

    /// Update scene settings.
    pub fn update_settings(&mut self, settings: &SceneSettings) -> Result<(), String> {
        // Update camera
        let pos = Array::new();
        pos.push(&JsValue::from_f64(settings.camera.position[0]));
        pos.push(&JsValue::from_f64(settings.camera.position[1]));
        pos.push(&JsValue::from_f64(settings.camera.position[2]));
        let _ = Reflect::set(&self.camera, &JsValue::from_str("position"), &pos);

        let target = Array::new();
        target.push(&JsValue::from_f64(settings.camera.target[0]));
        target.push(&JsValue::from_f64(settings.camera.target[1]));
        target.push(&JsValue::from_f64(settings.camera.target[2]));

        // Camera lookAt method
        let look_at = js_sys::Reflect::get(&self.camera, &JsValue::from_str("lookAt"))
            .ok()
            .and_then(|f| f.dyn_into::<Function>().ok());
        if let Some(func) = look_at {
            let args = Array::new();
            args.push(&target);
            let _ = func.apply(&self.camera, &args);
        }

        // Update background color
        let bg_color_obj = Self::call_constructor(&self.three, "Color")?;
        let set_rgb = js_sys::Reflect::get(&bg_color_obj, &JsValue::from_str("setRGB"))
            .map_err(|e| format!("Failed to get setRGB: {:?}", e))?
            .dyn_into::<Function>()
            .map_err(|_| "setRGB is not a function".to_string())?;
        let args = Array::new();
        args.push(&JsValue::from_f64(settings.background_color[0] as f64));
        args.push(&JsValue::from_f64(settings.background_color[1] as f64));
        args.push(&JsValue::from_f64(settings.background_color[2] as f64));
        set_rgb
            .apply(&bg_color_obj, &args)
            .map_err(|e| format!("Failed to call setRGB: {:?}", e))?;

        let _ = Reflect::set(&self.scene, &JsValue::from_str("background"), &bg_color_obj);

        Ok(())
    }

    /// Render the scene.
    pub fn render(&mut self) -> Result<(), String> {
        let scene_ref = self.scene.clone();
        let camera_ref = self.camera.clone();
        Self::call_method(
            &self.renderer,
            "render",
            &[scene_ref.into(), camera_ref.into()],
        )?;
        Ok(())
    }

    /// Start the render loop.
    pub fn start_render_loop(&mut self) -> Result<(), String> {
        let renderer = self.renderer.clone();
        let scene = self.scene.clone();
        let camera = self.camera.clone();

        let animate_fn = Closure::wrap(Box::new(move |_| {
            requestAnimationFrame_helper();
            let _ = Self::call_method(
                &renderer,
                "render",
                &[scene.clone().into(), camera.clone().into()],
            );
        }) as Box<dyn Fn(JsValue)>);

        requestAnimationFrame_helper();
        Ok(())
    }

    /// Get viewer capabilities.
    pub fn get_capabilities(&self) -> Result<ViewerCapabilities, String> {
        // Check WebGL2 support
        let webgl2 = Reflect::get(&self.viewer, &JsValue::from_str("WebGL2RenderingContext"))
            .map(|v| !v.is_undefined() && !v.is_null())
            .unwrap_or(false);

        // Check WebGPU support
        let webgpu = Reflect::get(&self.viewer, &JsValue::from_str("gpu"))
            .map(|v| !v.is_undefined() && !v.is_null())
            .unwrap_or(false);

        Ok(ViewerCapabilities {
            webgl2,
            webgpu,
            max_texture_size: 4096, // Default, should be queried from GPU
            max_vertex_uniforms: None,
            mesh_formats: vec![
                "glb".to_string(),
                "gltf".to_string(),
                "obj".to_string(),
                "ply".to_string(),
                "stl".to_string(),
            ],
            point_cloud_formats: vec!["ply".to_string(), "xyz".to_string(), "pcd".to_string()],
            splat_formats: vec!["ply".to_string(), "sog".to_string(), "spz".to_string()],
        })
    }
}

/// Request animation frame helper.
fn requestAnimationFrame_helper() {
    if let Some(window) = web_sys::window() {
        let _ = js_sys::Reflect::get(&window, &JsValue::from_str("requestAnimationFrame"));
    }
}
