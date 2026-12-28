mod gltf_parser;

use std::collections::HashMap;
use std::io::{self, Write};
use std::time::{Duration, Instant};

use gltf_parser::parse_gltf;

use crossterm::ExecutableCommand;
use crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEventKind, MouseButton,
    MouseEvent, MouseEventKind,
};
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode, window_size,
};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use ratatui::widgets::Block;

use ratatui_3d::math::{Quat, Vec3};
use ratatui_3d::{
    Light, Material, RenderMode, Rgb, Scene, SceneObject, Transform, Viewport3D, Viewport3DState,
    primitives,
};
use serde::Serialize;

const KITTY_CMD_PREFIX: &str = "\x1bP@kitty-cmd";
const KITTY_CMD_SUFFIX: &str = "\x1b\\";
const KITTY_PROTOCOL_VERSION: [u32; 3] = [0, 37, 0];
const MODEL_CONFIGS: &str = include_str!("../assets/model_specs.json");

#[derive(Serialize)]
struct KittyRcEnvelope<T: Serialize> {
    cmd: &'static str,
    version: [u32; 3],
    no_response: bool,
    payload: T,
}

#[derive(serde::Serialize)]
struct ResizeOsWindowPayload {
    action: &'static str,
    incremental: bool,
    os_panel: Vec<String>,
}

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct ModelSpec {
    scale: f32,
    ambient_light_intensity: f32,
    directional_light_intensity: f32,
}

impl Default for ModelSpec {
    fn default() -> Self {
        Self {
            scale: 10.0,
            ambient_light_intensity: 2.0,
            directional_light_intensity: 4.0,
        }
    }
}

fn main() -> io::Result<()> {
    eprintln!("model configs: {:?}", MODEL_CONFIGS);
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
    eprintln!("parsed the following spec for the model: {:?}", model_spec);

    // Build the scene
    let mut scene = Scene::new();

    // The model is very small (~0.31 units tall), scale it up
    let model_scale = model_spec.scale;

    // Track how many objects belong to the T-Rex so we can rotate them all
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

    // Viewport state — camera positioned to frame the scaled model
    let mut state = Viewport3DState::default();
    state.render_mode = RenderMode::Braille;
    state.camera.position = Vec3::new(5.0, 4.0, 8.0);
    state.camera.target = Vec3::new(0.0, 1.0, 0.0);

    let start = Instant::now();
    let model_name = file_name.split('.').next().unwrap_or("");

    loop {
        let elapsed = start.elapsed().as_secs_f32();

        // Rotate all T-Rex meshes together (preserve scale)
        // Base rotation: -90° on X to stand the model upright (it's modeled along Z)
        let base = Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
        let spin = Quat::from_rotation_y(elapsed * 0.6);
        for obj in &mut scene.objects[model_start..model_end] {
            obj.transform.rotation = spin * base;
            obj.transform.scale = Vec3::splat(model_scale);
        }

        // Draw
        terminal.draw(|f| {
            let block = Block::bordered().title(model_name);
            f.render_stateful_widget(Viewport3D::new(&scene).block(block), f.area(), &mut state);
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
                   let _result = flush_position(terminal.backend_mut(), 200, 200); //column, row);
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

    eprintln!("all configs: {:?}", all_configs);

    all_configs.get(model_name).copied().unwrap_or_default()
}

// TODO asdfasdf this doesn't work, it just makes the model shrink
pub fn flush_position(writer: &mut impl Write, pos_x: u16, pos_y: u16) -> io::Result<()> {
    let envelope = KittyRcEnvelope {
        cmd: "resize-os-window",
        version: KITTY_PROTOCOL_VERSION,
        no_response: true,
        payload: ResizeOsWindowPayload {
            action: "os-panel",
            incremental: true,
            os_panel: vec![
                format!("margin-left={}", pos_x),
                format!("margin-top={}", pos_y),
            ],
        },
    };

    write!(writer, "{KITTY_CMD_PREFIX}")?;
    serde_json::to_writer(&mut *writer, &envelope).map_err(io::Error::other)?;
    write!(writer, "{KITTY_CMD_SUFFIX}")?;
    writer.flush()
}
