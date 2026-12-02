//! The application: window, scene, assets and the frame loop.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use thermik_assets::Assets;
use thermik_auto::{QualityController, TuningSettings, DEFAULT_TARGET_FPS};
use thermik_core::{
    Aabb, AutoLod, DirectionalLight, DrawLayer, GlobalTransform, MeshId, MeshInstance, ModelName,
    PointLight, Scene, Time,
};
use thermik_diag::{Decision, FrameStage, FrameStats};
use thermik_platform::{Control, Event, KeyCode, MouseButton, RunError, Window, WindowOptions};
use thermik_render::{
    DirectionalLightItem, DrawBatch, DrawItem, FrameData, FrameOutcome, Lights, PointLightItem,
    Renderer, MAX_POINT_LIGHTS,
};

use crate::automation::{build_frame_plan, AutomationSummary};
use crate::bench::FrameTimer;
use crate::error::Error;
use crate::scene::{attach_model, SceneBuilder};
use crate::Result;

/// Radians of camera turn per pixel of mouse movement.
const ORBIT_PER_PIXEL: f32 = 0.01;

/// Radians per second the camera turns while an arrow key is held.
const TURN_SPEED: f32 = 1.8;

/// Meshes below this triangle count have nothing worth simplifying.
const LOD_MIN_TRIANGLES: usize = 24;

/// Generated LOD meshes get ids above every asset mesh loaded today.
const LOD_MESH_ID_OFFSET: u32 = 1_000_000;

/// Builds and runs an application.
///
/// Every setting is a chained call; [`App::run`] takes the whole thing and returns a
/// [`Result`] instead of panicking.
pub struct App {
    options: WindowOptions,
    builder: SceneBuilder,
    frame_limit: Option<u64>,
    benchmark: bool,
    /// Whether F3 starts with the panel open; the environment variable is for A/B runs.
    overlay: bool,
    /// Whether culling, LOD, instancing and adaptive quality are allowed.
    automation_enabled: bool,
    /// Target frame rate in frames per second.
    target_fps: f32,
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}

impl App {
    /// An application with a 1280 by 720 window and an empty scene.
    pub fn new() -> Self {
        let frame_limit = std::env::var("THERMIK_FRAMES")
            .ok()
            .and_then(|value| value.parse().ok());
        // Frame-time numbers are only published from a release build, but the switch is read
        // here so that every example can be measured without a second entry point.
        let benchmark = std::env::var_os("THERMIK_BENCH").is_some();
        let overlay = std::env::var_os("THERMIK_OVERLAY").is_some();
        Self {
            options: WindowOptions::default(),
            builder: SceneBuilder::new(),
            frame_limit,
            benchmark,
            overlay,
            automation_enabled: true,
            target_fps: DEFAULT_TARGET_FPS,
        }
    }

    /// Sets the window title and its size in logical pixels.
    pub fn window(mut self, title: &str, width: u32, height: u32) -> Self {
        self.options = WindowOptions {
            title: title.to_string(),
            width,
            height,
            always_on_top: false,
        };
        self
    }

    /// Describes the scene: models, a camera and what they do.
    pub fn scene(mut self, setup: impl FnOnce(&mut SceneBuilder)) -> Self {
        setup(&mut self.builder);
        self
    }

    /// Turns off every automatic decision: instancing, culling, LOD and adaptive quality.
    ///
    /// The shadow budget returns to 2048 and the render scale stays at `THERMIK_SCALE`, or at
    /// 1.0 when that variable is unset. The decision log stays empty.
    pub fn manual(mut self) -> Self {
        self.automation_enabled = false;
        self
    }

    /// Sets the frame rate the automatic quality controller works toward, in frames per second.
    pub fn target_fps(mut self, target_fps: f32) -> Self {
        self.target_fps = if target_fps.is_finite() && target_fps > 0.0 {
            target_fps.clamp(1.0, 1000.0)
        } else {
            DEFAULT_TARGET_FPS
        };
        self
    }

    /// Loads the scene and runs until the window closes.
    ///
    /// The first frame waits for the assets to load; a missing file is reported here, naming the
    /// path that was searched, rather than as a black window.
    pub fn run(self) -> Result<()> {
        let Self {
            mut options,
            builder,
            frame_limit,
            benchmark,
            overlay,
            automation_enabled,
            target_fps,
        } = self;
        // An occluded window is not presented at the display rate, so a benchmark would time a
        // loop that never waits for vertical sync. Keeping it on top is only for measurement.
        options.always_on_top = benchmark;
        let settings = RunSettings {
            frame_limit,
            benchmark,
            overlay,
            automation_enabled,
            target_fps,
        };
        let (scene, assets) = prepare(builder)?;

        let create = move |window: Arc<Window>| {
            let (width, height) = window.size();
            let renderer = pollster::block_on(Renderer::new(window, width, height))?;
            Running::new(renderer, scene, &assets, settings)
        };

        match thermik_platform::run(options, create, handle) {
            Ok(()) => Ok(()),
            Err(RunError::App(error)) => Err(error),
            Err(error) => Err(Error::Platform(error.to_string())),
        }
    }
}

/// Loads every model and checks that the scene can be shown, before a window exists.
fn prepare(mut builder: SceneBuilder) -> Result<(Scene, Assets)> {
    let mut assets = Assets::new(asset_root());
    for (root, spec) in std::mem::take(&mut builder.models) {
        let model = assets.load_model(&spec.path)?;
        attach_model(
            &mut builder.scene,
            root,
            &model,
            spec.layer,
            &spec.path,
            spec.auto_lod,
        );
    }
    // A scene that declares no light would draw every surface black, which reads as a broken
    // engine rather than a choice. One default sun is the same good default as the camera.
    let has_light = builder
        .scene
        .entities()
        .any(|entity| builder.scene.get::<DirectionalLight>(entity).is_some());
    if !has_light {
        let entity = builder.scene.spawn();
        builder.scene.insert(entity, DirectionalLight::default());
    }

    builder.scene.camera()?;
    Ok((builder.scene, assets))
}

/// Where relative model paths are resolved from.
///
/// The engine's own examples live next to this crate, so anchoring the path to its manifest
/// directory lets `cargo run --example load_model` work from any working directory.
fn asset_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("examples")
        .join("assets")
}

/// Configuration carried from [`App`] into the running application.
struct RunSettings {
    frame_limit: Option<u64>,
    benchmark: bool,
    overlay: bool,
    automation_enabled: bool,
    target_fps: f32,
}

/// Everything that lives for as long as the window does.
struct Running {
    renderer: Renderer,
    scene: Scene,
    time: Time,
    cursor: Option<(f64, f64)>,
    dragging: bool,
    keys: Keys,
    /// When the last frame began; drives the simulation step, so it advances on every attempt.
    last_frame: Instant,
    /// When the last frame reached the display; drives the measurements, so it does not.
    last_presented: Option<Instant>,
    frames: u64,
    frame_limit: Option<u64>,
    /// Objects as extracted from the scene, before automation.
    extracted: Vec<DrawItem>,
    /// Objects after culling, LOD and regrouping, handed to the renderer.
    items: Vec<DrawItem>,
    batches: Vec<DrawBatch>,
    /// Which extracted objects allow automatic LOD.
    auto_lod: HashMap<u64, bool>,
    /// Object-space bounds of every uploaded mesh.
    mesh_bounds: HashMap<MeshId, Aabb>,
    /// Full mesh to generated simplified mesh.
    lod_meshes: HashMap<MeshId, MeshId>,
    /// Last chosen level per entity, for LOD hysteresis.
    lod_levels: HashMap<u64, thermik_auto::LodLevel>,
    sun: Option<DirectionalLightItem>,
    points: Vec<PointLightItem>,
    started: Instant,
    timer: FrameTimer,
    stats: FrameStats,
    overlay_enabled: bool,
    automation_enabled: bool,
    target_fps: f32,
    scale_locked: bool,
    controller: QualityController,
}

impl Running {
    fn new(
        mut renderer: Renderer,
        scene: Scene,
        assets: &Assets,
        settings: RunSettings,
    ) -> Result<Self> {
        let RunSettings {
            frame_limit,
            benchmark,
            overlay,
            automation_enabled,
            target_fps,
        } = settings;
        let mut mesh_bounds = HashMap::new();
        let mut lod_meshes = HashMap::new();
        for (id, mesh) in assets.meshes() {
            renderer.upload_mesh(id, mesh);
            mesh_bounds.insert(id, mesh.bounds);
            if mesh.triangle_count() > LOD_MIN_TRIANGLES {
                let simplified_id = MeshId(id.0 + LOD_MESH_ID_OFFSET);
                renderer.upload_mesh(simplified_id, &mesh.simplified());
                lod_meshes.insert(id, simplified_id);
            }
        }
        for (id, material) in assets.materials() {
            let base_color = material.texture.and_then(|id| assets.texture(id));
            let metallic_roughness = material
                .metallic_roughness_texture
                .and_then(|id| assets.texture(id));
            renderer.upload_material(id, material, base_color, metallic_roughness)?;
        }

        let scale_locked = std::env::var_os("THERMIK_SCALE").is_some();
        let mut stats = FrameStats::new();
        if automation_enabled {
            stats.clear_decisions();
        } else {
            if !scale_locked {
                renderer.set_scale(1.0);
            }
            renderer.set_shadow_size(2048);
            stats.clear_decisions();
        }

        Ok(Self {
            renderer,
            scene,
            time: Time::default(),
            cursor: None,
            dragging: false,
            keys: Keys::default(),
            last_frame: Instant::now(),
            last_presented: None,
            frames: 0,
            frame_limit,
            extracted: Vec::new(),
            items: Vec::new(),
            batches: Vec::new(),
            auto_lod: HashMap::new(),
            mesh_bounds,
            lod_meshes,
            lod_levels: HashMap::new(),
            sun: None,
            points: Vec::new(),
            started: Instant::now(),
            timer: FrameTimer::new(benchmark),
            stats,
            overlay_enabled: overlay,
            automation_enabled,
            target_fps,
            scale_locked,
            controller: QualityController::new(TuningSettings {
                enabled: automation_enabled,
                target_fps,
            }),
        })
    }

    /// Publishes this frame's counters and human-readable decisions.
    fn record_plan(&mut self, summary: AutomationSummary) {
        let counts = self.stats.counts_mut();
        counts.automation_enabled = self.automation_enabled;
        counts.target_fps = self.target_fps;
        counts.shadow_size = self.renderer.shadow_size();
        counts.culled_object_count = summary.culled_object_count;
        counts.instanced_object_count = summary.instanced_object_count;
        counts.batch_count = summary.batch_count;
        counts.simplified_object_count = summary.simplified_object_count;

        if !self.automation_enabled {
            return;
        }
        let frame = self.frames;
        if summary.culled_object_count > 0 {
            self.stats.record_decision(Decision {
                frame,
                feature: "culling".to_string(),
                reason: format!(
                    "{} of {} objects are outside the camera frustum",
                    summary.culled_object_count,
                    self.extracted.len()
                ),
                before: format!("{} objects", self.extracted.len()),
                after: format!("{} objects", self.items.len()),
            });
        }
        if summary.batch_count > 0 && summary.instanced_object_count > 0 {
            self.stats.record_decision(Decision {
                frame,
                feature: "instancing".to_string(),
                reason: format!(
                    "{} identical objects share {} instance draws",
                    summary.instanced_object_count, summary.batch_count
                ),
                before: format!("{} draw calls", self.items.len()),
                after: format!("{} draw calls", summary.batch_count),
            });
        }
        if summary.simplified_object_count > 0 {
            self.stats.record_decision(Decision {
                frame,
                feature: "lod".to_string(),
                reason: format!(
                    "{} distant objects cover too little of the screen for full geometry",
                    summary.simplified_object_count
                ),
                before: format!("{} full meshes", self.items.len()),
                after: format!("{} simplified meshes", summary.simplified_object_count),
            });
        }
    }

    /// Applies a quality step after a measured frame, if the controller asks for one.
    fn tune_quality(&mut self) {
        if !self.automation_enabled || self.stats.frame_time().is_empty() {
            return;
        }
        let Some(decision) = self.controller.decide(self.stats.frame_time().median_ms()) else {
            return;
        };
        if !self.scale_locked {
            self.renderer.set_scale(decision.level.frame_scale);
        }
        self.renderer.set_shadow_size(decision.level.shadow_size);
        let after = if self.scale_locked {
            format!(
                "scale {:.2} fixed by THERMIK_SCALE, shadow {}",
                self.renderer.scale(),
                decision.level.shadow_size
            )
        } else {
            decision.action.after
        };
        self.stats.record_decision(Decision {
            frame: self.frames,
            feature: decision.action.feature,
            reason: decision.action.reason,
            before: decision.action.before,
            after,
        });
    }

    fn redraw(&mut self) -> Control {
        let now = Instant::now();
        let interval = now.duration_since(self.last_frame);
        let elapsed = now.duration_since(self.started);
        // The simulation step uses the unclamped interval: a stall is exactly what the share of
        // slow frames exists to show, and clamping it to the simulation step would hide it.
        let step = interval.as_secs_f32().min(Time::MAX_STEP);
        self.last_frame = now;
        self.time.tick(step);

        let mut mark = Instant::now();
        let (yaw, pitch) = self.keys.turn();
        if yaw != 0.0 || pitch != 0.0 {
            if let Some(camera) = self.scene.camera_mut() {
                camera.orbit(yaw * TURN_SPEED * step, pitch * TURN_SPEED * step);
            }
        }
        self.stats
            .record_stage(elapsed, FrameStage::Input, mark.elapsed());

        mark = Instant::now();
        self.scene.update(&self.time);

        let aspect = self.renderer.aspect();
        let (view_projection, camera_position, near, far) = match self.scene.camera() {
            Ok(camera) => (
                camera.view_projection(aspect),
                camera.eye(),
                camera.near(),
                camera.far(),
            ),
            Err(error) => {
                eprintln!("{error}");
                return Control::Exit;
            }
        };
        self.stats
            .record_stage(elapsed, FrameStage::Update, mark.elapsed());

        mark = Instant::now();
        extract_into(&self.scene, &mut self.extracted, &mut self.auto_lod);
        extract_lights(&self.scene, &mut self.sun, &mut self.points);
        let plan = build_frame_plan(
            &self.extracted,
            &self.mesh_bounds,
            &self.lod_meshes,
            &mut self.lod_levels,
            &self.auto_lod,
            view_projection,
            self.automation_enabled,
        );
        self.items = plan.items;
        self.batches = plan.batches;
        self.record_plan(plan.summary);
        let mut frame = FrameData::new(
            view_projection,
            camera_position,
            near,
            far,
            &self.items,
            Lights {
                sun: self.sun,
                points: &self.points,
            },
        );
        frame.batches = std::mem::take(&mut self.batches);
        self.stats
            .record_stage(elapsed, FrameStage::Extract, mark.elapsed());

        mark = Instant::now();
        let panel = if self.overlay_enabled {
            // Counting names costs nothing worth paying when nobody is looking at the panel.
            extract_model_counts(&self.scene, self.stats.model_counts_mut());
            Some(thermik_diag::lines(&self.stats))
        } else {
            None
        };
        let rendered = self
            .renderer
            .render(&frame, &mut self.stats, panel.as_deref());
        self.stats
            .record_stage(elapsed, FrameStage::Render, mark.elapsed());
        let presented = match rendered {
            Ok(outcome) => outcome == FrameOutcome::Presented,
            Err(error) => {
                eprintln!("{error}");
                return Control::Exit;
            }
        };

        self.frames += 1;
        // The benchmark times the gap between two frames that reached the display: a frame the
        // surface refused never became one, and its interval would measure the wait instead.
        let presented_at = Instant::now();
        let since_previous = self
            .last_presented
            .map(|previous| presented_at.duration_since(previous));
        if presented {
            self.last_presented = Some(presented_at);
            if let Some(interval) = since_previous {
                self.stats.record_frame(elapsed, interval);
            }
        }
        self.timer.record(elapsed, presented, since_previous);
        if presented {
            self.tune_quality();
        }

        if self.frame_limit.is_some_and(|limit| self.frames >= limit) {
            return Control::Exit;
        }
        Control::Continue
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.timer.report();
    }
}

/// Reads the drawable parts of the scene into renderer data.
///
/// This is the extract step of the frame: the renderer never sees the scene or the ECS.
fn extract_into(scene: &Scene, items: &mut Vec<DrawItem>, auto_lod: &mut HashMap<u64, bool>) {
    items.clear();
    auto_lod.clear();
    for entity in scene.entities() {
        let Some(instance) = scene.get::<MeshInstance>(entity) else {
            continue;
        };
        let Some(global) = scene.get::<GlobalTransform>(entity) else {
            continue;
        };
        let layer = scene
            .get::<DrawLayer>(entity)
            .copied()
            .unwrap_or(DrawLayer::DEFAULT)
            .0;
        auto_lod.insert(
            entity.id(),
            scene.get::<AutoLod>(entity).copied().unwrap_or_default().0,
        );
        items.push(DrawItem {
            id: entity.id(),
            mesh: instance.mesh,
            material: instance.material,
            transform: global.0,
            layer,
        });
    }
}

/// Reads the lights of the scene into renderer data.
///
/// Only the first directional light is used and at most [`MAX_POINT_LIGHTS`] point lights are
/// passed on; the shader's uniform array has a fixed size, so the rest are ignored rather than
/// silently shifting the data.
fn extract_lights(
    scene: &Scene,
    sun: &mut Option<DirectionalLightItem>,
    points: &mut Vec<PointLightItem>,
) {
    *sun = None;
    points.clear();
    for entity in scene.entities() {
        if let Some(light) = scene.get::<DirectionalLight>(entity) {
            if sun.is_none() {
                *sun = Some(DirectionalLightItem {
                    direction: light.direction,
                    color: light.color,
                    intensity: light.intensity,
                });
            }
        } else if let Some(light) = scene.get::<PointLight>(entity) {
            if points.len() < MAX_POINT_LIGHTS {
                points.push(PointLightItem {
                    position: light.position,
                    color: light.color,
                    intensity: light.intensity,
                    radius: light.radius,
                });
            }
        }
    }
}

/// Counts drawables per model name, so advice can name the model it is talking about.
fn extract_model_counts(scene: &Scene, counts: &mut HashMap<String, usize>) {
    counts.clear();
    for entity in scene.entities() {
        if scene.get::<MeshInstance>(entity).is_none() {
            continue;
        }
        if let Some(name) = scene.get::<ModelName>(entity) {
            *counts.entry(name.0.clone()).or_insert(0) += 1;
        }
    }
}

fn handle(app: &mut Running, event: Event) -> Control {
    match event {
        Event::Resized { width, height } => app.renderer.resize(width, height),
        Event::Redraw => return app.redraw(),
        Event::MouseButton {
            button: MouseButton::Left,
            pressed,
        } => app.dragging = pressed,
        Event::CursorMoved { x, y } => {
            // The delta is measured from the previous position, so the camera does not jump when
            // the drag starts: the position is recorded whether the button is down or not.
            if app.dragging {
                if let Some((previous_x, previous_y)) = app.cursor {
                    let delta_x = (x - previous_x) as f32 * ORBIT_PER_PIXEL;
                    let delta_y = (y - previous_y) as f32 * ORBIT_PER_PIXEL;
                    if let Some(camera) = app.scene.camera_mut() {
                        camera.orbit(-delta_x, delta_y);
                    }
                }
            }
            app.cursor = Some((x, y));
        }
        Event::MouseWheel { delta } => {
            if let Some(camera) = app.scene.camera_mut() {
                camera.zoom((-delta * 0.1).exp());
            }
        }
        // Only the press toggles: an autorepeat would flip the panel back and forth.
        Event::Key {
            code: KeyCode::F3,
            pressed: true,
        } => app.overlay_enabled = !app.overlay_enabled,
        Event::Key {
            code: KeyCode::F3,
            pressed: false,
        } => {}
        Event::Key { code, pressed } => app.keys.set(code, pressed),
        // A key released while another window has the focus never arrives, so the camera would
        // keep turning until the key is pressed again.
        Event::Focused { focused: false } => app.keys.clear(),
        _ => {}
    }
    Control::Continue
}

/// Which arrow keys are down.
///
/// The camera turns from the state of these rather than from key events: the system repeats a
/// held key at its own rate after a delay, which reads as a stutter, while a per-frame step of
/// `speed * delta` is as smooth as the frame rate.
#[derive(Default)]
struct Keys {
    left: bool,
    right: bool,
    up: bool,
    down: bool,
}

impl Keys {
    fn set(&mut self, code: KeyCode, pressed: bool) {
        let slot = match code {
            KeyCode::ArrowLeft => &mut self.left,
            KeyCode::ArrowRight => &mut self.right,
            KeyCode::ArrowUp => &mut self.up,
            KeyCode::ArrowDown => &mut self.down,
            _ => return,
        };
        *slot = pressed;
    }

    fn clear(&mut self) {
        *self = Self::default();
    }

    /// Yaw and pitch as -1, 0 or 1, so opposite keys cancel each other.
    fn turn(&self) -> (f32, f32) {
        let yaw = (self.right as i32 - self.left as i32) as f32;
        let pitch = (self.up as i32 - self.down as i32) as f32;
        (yaw, pitch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use thermik_core::{Camera, MaterialId, MeshId, Transform};

    #[test]
    fn extraction_reads_world_transforms_and_layers() {
        let mut scene = Scene::new();
        scene.add_camera(Camera::new());
        let entity = scene.spawn_with_transform(Transform::at(1.0, 2.0, 3.0));
        scene.insert(
            entity,
            MeshInstance {
                mesh: MeshId(2),
                material: MaterialId(3),
            },
        );
        scene.insert(entity, DrawLayer(5));
        scene.update_globals();

        let mut items = Vec::new();
        let mut auto_lod = HashMap::new();
        extract_into(&scene, &mut items, &mut auto_lod);

        assert_eq!(items.len(), 1);
        assert_eq!(auto_lod.get(&entity.id()), Some(&true));
        assert_eq!(items[0].mesh, MeshId(2));
        assert_eq!(items[0].material, MaterialId(3));
        assert_eq!(items[0].layer, 5);
        let translation = items[0].transform.w_axis;
        assert!((translation.x - 1.0).abs() < 1e-5);
        assert!((translation.y - 2.0).abs() < 1e-5);
        assert!((translation.z - 3.0).abs() < 1e-5);
    }

    #[test]
    fn a_model_spec_creates_a_root_that_spins() {
        let app = App::new().scene(|scene| {
            scene.add(crate::model("cube.glb").spin(0.6));
        });

        assert_eq!(app.builder.models.len(), 1);
        let (root, _) = &app.builder.models[0];
        assert!(app.builder.scene.get::<thermik_core::Spin>(*root).is_some());
    }

    #[test]
    fn manual_disables_the_quality_controller() {
        let app = App::new().manual();
        assert!(!app.automation_enabled);
        let mut controller = QualityController::new(TuningSettings {
            enabled: app.automation_enabled,
            target_fps: app.target_fps,
        });
        for _ in 0..1000 {
            assert!(controller.decide(40.0).is_none());
        }
    }

    #[test]
    fn target_fps_is_measured_in_frames_per_second() {
        let app = App::new().target_fps(30.0);
        assert_eq!(app.target_fps, 30.0);
        assert_eq!(App::new().target_fps, DEFAULT_TARGET_FPS);
        assert_eq!(
            App::new().target_fps(f32::NAN).target_fps,
            DEFAULT_TARGET_FPS
        );
    }

    #[test]
    fn a_camera_spec_becomes_the_scene_camera() {
        let app = App::new().scene(|scene| {
            scene.add(crate::camera().at(0.0, 2.0, 5.0));
        });

        assert!(app.builder.scene.camera().is_ok());
    }

    #[test]
    fn the_example_scene_loads_the_model_into_two_drawables() {
        let app = App::new().scene(|scene| {
            scene.add(crate::model("cube.glb"));
            scene.add(crate::camera().at(0.0, 2.0, 5.0));
        });
        let (scene, _assets) = prepare(app.builder).expect("the test model loads");

        let drawables = scene
            .entities()
            .filter(|entity| scene.get::<MeshInstance>(*entity).is_some())
            .count();
        assert_eq!(drawables, 2);
    }

    #[test]
    fn a_scene_without_lights_gets_the_default_sun() {
        let app = App::new().scene(|scene| {
            scene.add(crate::model("cube.glb"));
            scene.add(crate::camera());
        });
        let (scene, _assets) = prepare(app.builder).expect("the test model loads");

        let suns = scene
            .entities()
            .filter(|entity| scene.get::<DirectionalLight>(*entity).is_some())
            .count();
        assert_eq!(suns, 1);
    }

    #[test]
    fn extraction_keeps_one_sun_and_stops_at_the_point_light_limit() {
        let mut scene = Scene::new();
        let sun = scene.spawn();
        scene.insert(sun, DirectionalLight::new());
        for index in 0..MAX_POINT_LIGHTS + 3 {
            let entity = scene.spawn();
            scene.insert(entity, PointLight::new().at(index as f32, 0.0, 0.0));
        }

        let mut extracted_sun = None;
        let mut points = Vec::new();
        extract_lights(&scene, &mut extracted_sun, &mut points);

        assert!(extracted_sun.is_some());
        assert_eq!(points.len(), MAX_POINT_LIGHTS);
        assert_eq!(points[0].position.x, 0.0);
    }

    #[test]
    fn model_counts_name_the_file_each_drawable_came_from() {
        let mut scene = Scene::new();
        for _ in 0..3 {
            let entity = scene.spawn();
            scene.insert(
                entity,
                MeshInstance {
                    mesh: thermik_core::MeshId(1),
                    material: thermik_core::MaterialId(1),
                },
            );
            scene.insert(entity, ModelName("tree.glb".to_string()));
        }
        let mut counts = HashMap::new();
        extract_model_counts(&scene, &mut counts);

        assert_eq!(counts.get("tree.glb"), Some(&3));
    }

    #[test]
    fn a_missing_model_is_reported_before_the_window_opens() {
        let app = App::new().scene(|scene| {
            scene.add(crate::model("absent.glb"));
        });
        let Err(error) = prepare(app.builder) else {
            panic!("the file does not exist, so prepare must fail");
        };
        let message = error.to_string();

        assert!(message.contains("absent.glb"));
        assert!(message.contains("examples/assets/absent.glb"));
        assert!(message.contains("was not found"));
        assert!(message.contains("What to do"));
    }
}
