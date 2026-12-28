//! Viewer contract types for 3D representation rendering.
//!
//! This module defines the typed boundary between the Rust core and the browser
//! 3D viewer adapter. It provides asset handles, scene settings, events and
//! capability discovery for mesh, point cloud and Gaussian splat rendering.

use serde::{Deserialize, Serialize};

/// Viewer asset types. Each representation has a distinct render path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViewerAssetKind {
    /// Triangle mesh (GLB/glTF, OBJ, PLY, STL).
    Mesh,
    /// Point cloud (PLY, XYZ, PCD, LAS/LAZ).
    PointCloud,
    /// Gaussian splat scene (Gaussian PLY, SOG, SPZ, SPLAT).
    GaussianSplat,
}

/// Viewer asset handle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViewerAssetHandle {
    /// Unique asset identifier.
    pub asset_id: String,
    /// Asset kind (mesh, point cloud, splat).
    pub kind: ViewerAssetKind,
    /// Asset URL or data handle.
    pub source: String,
    /// Optional display name.
    pub display_name: Option<String>,
}

/// Scene camera settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CameraSettings {
    /// Camera position [x, y, z].
    pub position: [f64; 3],
    /// Camera target [x, y, z].
    pub target: [f64; 3],
    /// Field of view in degrees.
    pub fov_degrees: f64,
    /// Near clipping plane.
    pub near: f64,
    /// Far clipping plane.
    pub far: f64,
}

impl Default for CameraSettings {
    fn default() -> Self {
        Self {
            position: [5.0, 5.0, 5.0],
            target: [0.0, 0.0, 0.0],
            fov_degrees: 50.0,
            near: 0.1,
            far: 1000.0,
        }
    }
}

/// Scene lighting settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LightingSettings {
    /// Ambient light intensity (0.0 to 1.0).
    pub ambient_intensity: f32,
    /// Directional light intensity (0.0 to 1.0).
    pub directional_intensity: f32,
    /// Directional light direction [x, y, z].
    pub directional_direction: [f32; 3],
}

impl Default for LightingSettings {
    fn default() -> Self {
        Self {
            ambient_intensity: 0.3,
            directional_intensity: 0.7,
            directional_direction: [1.0, -1.0, -1.0],
        }
    }
}

/// Mesh rendering settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MeshRenderSettings {
    /// Render mode: "solid", "wireframe", "points".
    pub render_mode: String,
    /// Show edges.
    pub show_edges: bool,
    /// Backface culling.
    pub backface_culling: bool,
}

impl Default for MeshRenderSettings {
    fn default() -> Self {
        Self {
            render_mode: "solid".to_string(),
            show_edges: false,
            backface_culling: true,
        }
    }
}

/// Point cloud rendering settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PointCloudRenderSettings {
    /// Point size in pixels.
    pub point_size: f32,
    /// Color mode: "rgb", "height", "intensity", "custom".
    pub color_mode: String,
    /// Custom color [r, g, b] if color_mode is "custom".
    pub custom_color: Option<[f32; 3]>,
}

impl Default for PointCloudRenderSettings {
    fn default() -> Self {
        Self {
            point_size: 2.0,
            color_mode: "rgb".to_string(),
            custom_color: None,
        }
    }
}

/// Gaussian splat rendering settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GaussianSplatRenderSettings {
    /// Maximum number of splats to render (for LOD).
    pub max_splats: Option<u32>,
    /// Depth ordering mode: "gpu", "cpu", "none".
    pub depth_ordering: String,
    /// Spherical harmonics degree (0-3).
    pub sh_degree: u8,
}

impl Default for GaussianSplatRenderSettings {
    fn default() -> Self {
        Self {
            max_splats: None,
            depth_ordering: "gpu".to_string(),
            sh_degree: 0,
        }
    }
}

/// Scene settings combining camera, lighting and per-representation settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SceneSettings {
    /// Camera settings.
    pub camera: CameraSettings,
    /// Lighting settings.
    pub lighting: LightingSettings,
    /// Mesh rendering settings.
    pub mesh: MeshRenderSettings,
    /// Point cloud rendering settings.
    pub point_cloud: PointCloudRenderSettings,
    /// Gaussian splat rendering settings.
    pub gaussian_splat: GaussianSplatRenderSettings,
    /// Background color [r, g, b] (0.0 to 1.0).
    pub background_color: [f32; 3],
    /// Show grid.
    pub show_grid: bool,
    /// Show axes.
    pub show_axes: bool,
}

impl Default for SceneSettings {
    fn default() -> Self {
        Self {
            camera: CameraSettings::default(),
            lighting: LightingSettings::default(),
            mesh: MeshRenderSettings::default(),
            point_cloud: PointCloudRenderSettings::default(),
            gaussian_splat: GaussianSplatRenderSettings::default(),
            background_color: [0.1, 0.1, 0.1],
            show_grid: true,
            show_axes: true,
        }
    }
}

/// Viewer capability discovery result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ViewerCapabilities {
    /// WebGL2 support.
    pub webgl2: bool,
    /// WebGPU support.
    pub webgpu: bool,
    /// Maximum texture size.
    pub max_texture_size: u32,
    /// Maximum vertex uniforms.
    pub max_vertex_uniforms: Option<u32>,
    /// Supported mesh formats.
    pub mesh_formats: Vec<String>,
    /// Supported point cloud formats.
    pub point_cloud_formats: Vec<String>,
    /// Supported splat formats.
    pub splat_formats: Vec<String>,
}

/// Viewer event types.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ViewerEvent {
    /// Asset load started.
    AssetLoadStarted { asset_id: String },
    /// Asset load progress (0.0 to 1.0).
    AssetLoadProgress { asset_id: String, progress: f32 },
    /// Asset load completed.
    AssetLoadCompleted { asset_id: String },
    /// Asset load failed.
    AssetLoadFailed { asset_id: String, error: String },
    /// Asset unloaded.
    AssetUnloaded { asset_id: String },
    /// Context lost.
    ContextLost,
    /// Context restored.
    ContextRestored,
    /// Frame rendered.
    FrameRendered { frame_time_ms: f64 },
}

/// Viewer command types.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ViewerCommand {
    /// Initialize viewer.
    Initialize { canvas_id: String },
    /// Destroy viewer.
    Destroy,
    /// Load asset.
    LoadAsset { handle: ViewerAssetHandle },
    /// Unload asset.
    UnloadAsset { asset_id: String },
    /// Update scene settings.
    UpdateSettings { settings: SceneSettings },
    /// Frame asset (fit camera to asset bounds).
    FrameAsset { asset_id: String },
    /// Reset camera to default.
    ResetCamera,
    /// Set camera position.
    SetCamera {
        position: [f64; 3],
        target: [f64; 3],
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_viewer_asset_handle_serialization() {
        let handle = ViewerAssetHandle {
            asset_id: "test-1".to_string(),
            kind: ViewerAssetKind::Mesh,
            source: "data:model/gltf-binary;base64,AAA".to_string(),
            display_name: Some("Test Mesh".to_string()),
        };
        let json = serde_json::to_string(&handle).unwrap();
        let deserialized: ViewerAssetHandle = serde_json::from_str(&json).unwrap();
        assert_eq!(handle, deserialized);
    }

    #[test]
    fn test_scene_settings_default() {
        let settings = SceneSettings::default();
        assert_eq!(settings.camera.fov_degrees, 50.0);
        assert_eq!(settings.lighting.ambient_intensity, 0.3);
        assert_eq!(settings.mesh.render_mode, "solid");
        assert_eq!(settings.point_cloud.point_size, 2.0);
    }

    #[test]
    fn test_viewer_event_serialization() {
        let event = ViewerEvent::AssetLoadStarted {
            asset_id: "test-1".to_string(),
        };
        let json = serde_json::to_string(&event).unwrap();
        assert!(json.contains("asset_load_started"));
    }

    #[test]
    fn test_viewer_command_serialization() {
        let command = ViewerCommand::Initialize {
            canvas_id: "viewer-canvas".to_string(),
        };
        let json = serde_json::to_string(&command).unwrap();
        assert!(json.contains("initialize"));
    }
}
