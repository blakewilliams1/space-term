mod gltf_parser;

use std::collections::HashMap;
use std::io::{self};
use std::time::{Duration, Instant};

use gltf_parser::parse_gltf;

use crossterm::ExecutableCommand;
use crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEventKind, MouseButton,
    MouseEvent, MouseEventKind,
};
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use ratatui::layout::Margin;
use ratatui::style::Style;

use ratatui_3d::math::{Quat, Vec3};
use ratatui_3d::{
    Light, Material, Mesh, RenderMode, Rgb, Scene, SceneObject, Transform, Viewport3D,
    Viewport3DState, primitives,
};

const MODEL_CONFIGS: &str = include_str!("../assets/model_specs.json");
const ISS_UNSCALED_MAX_EXTENT: f32 = 25.61424;
const ISS_CALIBRATED_SCALE: f32 = 0.4;
const TARGET_MODEL_MAX_EXTENT: f32 = ISS_UNSCALED_MAX_EXTENT * ISS_CALIBRATED_SCALE;

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct ModelSpec {
    ambient_light_intensity: f32,
    directional_light_intensity: f32,
}

impl Default for ModelSpec {
    fn default() -> Self {
        Self {
            ambient_light_intensity: 2.0,
            directional_light_intensity: 4.0,
        }
    }
}

fn main() -> io::Result<()> {
    // Terminal setup
    enable_raw_mode()?;
    io::stdout().execute(EnterAlternateScreen)?;
    io::stdout().execute(EnableMouseCapture)?;
    let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;

    //let model_name = "trex.glb";
    let model_name = "international_space_station.glb";
    let result = run(&mut terminal, model_name);

    // Cleanup
    disable_raw_mode()?;
    io::stdout().execute(LeaveAlternateScreen)?;
    io::stdout().execute(DisableMouseCapture)?;

    result
}

fn run(terminal: &mut Terminal<CrosstermBackend<io::Stdout>>, file_name: &str) -> io::Result<()> {
    // Load meshes and materials for the model
    let (meshes, materials) = parse_gltf(file_name)?;

    if meshes.len() != materials.len() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "GLTF mesh and material counts do not match",
        ));
    }

    // TODO: Load image textures for the model if applicable.

    // Load custom properties for the model
    let model_spec: ModelSpec = get_model_spec(file_name);

    // Build the scene
    let mut scene = Scene::new();

    // The loader applies glTF node transforms and centers the model at the origin.
    let model_scale = calculate_viewable_scale(&meshes)?;
    eprintln!("calculated scale: {:?}", model_scale);

    // Track the loaded model meshes so they can be rotated together.
    let model_start = scene.objects.len();
    for (mesh, material) in meshes.into_iter().zip(materials) {
        scene.add_object(
            SceneObject::new(mesh)
                .with_material(material)
                .with_transform({
                    let mut t = Transform::default();
                    t.scale = Vec3::splat(model_scale);
                    t
                }),
        );
    }
    let model_end = scene.objects.len();

    // Add a ground plane
    scene.add_object(
        SceneObject::new(primitives::plane())
            .with_material(
                Material::default()
                    .with_color(Rgb(60, 120, 60))
                    .with_specular(0.1),
            )
            .with_transform({
                let mut t = Transform::from_position(Vec3::new(0.0, -3.0, 0.0));
                t.scale = Vec3::splat(20.0);
                t
            }),
    );

    // Lights
    scene.add_light(Light::ambient(
        Rgb(255, 255, 255),
        model_spec.ambient_light_intensity,
    ));
    scene.add_light(Light::Directional {
        direction: Vec3::new(-1.0, -1.0, -1.0), //.normalize(),
        color: Rgb(255, 255, 255),
        intensity: model_spec.directional_light_intensity,
    });
    scene.add_light(Light::Point {
        position: Vec3::new(5.0, 8.0, 5.0),
        color: Rgb(255, 220, 180),
        intensity: 4.0,
    });

    // Viewport state — the centered model's pivot is the origin.
    let mut state = Viewport3DState::default();
    state.render_mode = RenderMode::Braille;
    state.camera.position = Vec3::new(5.0, 4.0, 8.0);
    state.camera.target = Vec3::ZERO;

    let start = Instant::now();
    let model_name = file_name.split('.').next().unwrap_or("");

    loop {
        let elapsed = start.elapsed().as_secs_f32();

        // Spin the centered model without the previous hard-coded 90° X rotation.
        // let base = Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
        let spin = Quat::from_rotation_y(elapsed * 0.15);
        for obj in &mut scene.objects[model_start..model_end] {
            // obj.transform.rotation = spin * base;
            obj.transform.rotation = spin;
            obj.transform.scale = Vec3::splat(model_scale);
        }

        // Draw
        terminal.draw(|f| {
            let area = f.area();
            let viewport_area = area.inner(Margin::new(2, 1));
            f.render_stateful_widget(Viewport3D::new(&scene), viewport_area, &mut state);

            if area.width > 0 && area.height > 0 {
                let buf = f.buffer_mut();
                let right = area.right() - 1;
                let bottom = area.bottom() - 1;
                buf[(area.x, area.y)].set_symbol("┼");
                buf[(right, area.y)].set_symbol("┼");
                buf[(area.x, bottom)].set_symbol("┼");
                buf[(right, bottom)].set_symbol("┼");

                if area.width >= 6 {
                    buf[(area.x + 1, area.y)].set_symbol("─");
                    buf[(area.x + 2, area.y)].set_symbol("─");
                    buf[(right - 1, area.y)].set_symbol("─");
                    buf[(right - 2, area.y)].set_symbol("─");
                    buf[(area.x + 1, bottom)].set_symbol("─");
                    buf[(area.x + 2, bottom)].set_symbol("─");
                    buf[(right - 1, bottom)].set_symbol("─");
                    buf[(right - 2, bottom)].set_symbol("─");
                }
                if area.height >= 3 {
                    buf[(area.x, area.y + 1)].set_symbol("│");
                    buf[(right, area.y + 1)].set_symbol("│");
                    buf[(area.x, bottom - 1)].set_symbol("│");
                    buf[(right, bottom - 1)].set_symbol("│");
                }

                let title_width = model_name.chars().count().min(u16::MAX as usize) as u16;
                if area.width >= title_width.saturating_add(8) {
                    buf.set_string(4, area.y, model_name, Style::default());
                }
            }
        })?;

        // Handle input
        if event::poll(Duration::from_millis(16))? {
            match event::read()? {
                Event::Key(key) => {
                    if key.kind != KeyEventKind::Press {
                        continue;
                    }
                    match key.code {
                        KeyCode::Char('q') | KeyCode::Esc => break,
                        KeyCode::Char('1') => state.render_mode = RenderMode::HalfBlock,
                        KeyCode::Char('2') => state.render_mode = RenderMode::Braille,
                        KeyCode::Char('3') => state.render_mode = RenderMode::Ascii,
                        KeyCode::Left => state.camera.orbit(-0.1, 0.0),
                        KeyCode::Right => state.camera.orbit(0.1, 0.0),
                        KeyCode::Up => state.camera.orbit(0.0, -0.1),
                        KeyCode::Down => state.camera.orbit(0.0, 0.1),
                        KeyCode::Char('+') | KeyCode::Char('=') => state.camera.zoom(-0.5),
                        KeyCode::Char('-') => state.camera.zoom(0.5),
                        _ => {}
                    }
                }
                Event::Mouse(MouseEvent {
                    kind: MouseEventKind::Down(MouseButton::Left),
                    column,
                    row,
                    ..
                }) => {
                    // Button presses. check if clicking a button and act accordingly
                    eprintln!("heard the mouse event at ({column}, {row})");
                }
                Event::Mouse(MouseEvent {
                    kind: MouseEventKind::Drag(MouseButton::Left | MouseButton::Right),
                    column,
                    row,
                    ..
                }) => {
                    // Mouse is dragging, so rotate the 3d model in the desired way.
                    eprintln!("heard drag event at ({column}, {row})");
                }
                _ => { /* unused input event */ }
            }
        }
    }

    Ok(())
}

// TODO: asdfasdf try to call this once in main then pass the config into the
// run method or something similar as the project scales.
fn get_model_spec(model_name: &str) -> ModelSpec {
    let all_configs = serde_json::from_str::<HashMap<String, ModelSpec>>(&MODEL_CONFIGS)
        .unwrap_or_else(|error| {
            eprintln!("Model config error: {error}");
            HashMap::new()
        });

    all_configs.get(model_name).copied().unwrap_or_default()
}

fn calculate_viewable_scale(meshes: &[Mesh]) -> io::Result<f32> {
    let mut bounds: Option<(Vec3, Vec3)> = None;
    for vertex in meshes.iter().flat_map(|mesh| &mesh.vertices) {
        bounds = Some(match bounds {
            Some((min, max)) => (min.min(vertex.position), max.max(vertex.position)),
            None => (vertex.position, vertex.position),
        });
    }

    let Some((min, max)) = bounds else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Cannot calculate scale for a model with no vertices",
        ));
    };

    let max_extent = (max - min).max_element();
    if !max_extent.is_finite() || max_extent <= 0.0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Cannot calculate scale for a model with invalid or zero-size bounds",
        ));
    }

    Ok(TARGET_MODEL_MAX_EXTENT / max_extent)
}
