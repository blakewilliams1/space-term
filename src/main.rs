use std::io;
use std::time::{Duration, Instant};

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
use ratatui::widgets::Block;

use ratatui_3d::math::{Quat, Vec3};
use ratatui_3d::{
    Light, Material, RenderMode, Rgb, Scene, SceneObject, Transform, Viewport3D, Viewport3DState,
    primitives,
};

fn main() -> io::Result<()> {
    // Terminal setup
    enable_raw_mode()?;
    io::stdout().execute(EnterAlternateScreen)?;
    io::stdout().execute(EnableMouseCapture)?;
    let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;

    let model_name = "trex.glb";
    let result = run(&mut terminal, model_name);

    // Cleanup
    disable_raw_mode()?;
    io::stdout().execute(LeaveAlternateScreen)?;
    io::stdout().execute(DisableMouseCapture)?;

    result
}

fn run(terminal: &mut Terminal<CrosstermBackend<io::Stdout>>, file_name: &str) -> io::Result<()> {
    // TODO: ADSFASDF does not properly load draco compressed files.
    eprintln!("assets/{}", file_name);
    let meshes = ratatui_3d::loader::gltf::load_gltf(format!("assets/{}", file_name))
        .expect("Failed to load model file");

    // Build the scene
    let mut scene = Scene::new();

    // The model is very small (~0.31 units tall), scale it up
    let model_scale = 20.0;

    // Track how many objects belong to the T-Rex so we can rotate them all
    let model_start = scene.objects.len();
    for mesh in meshes {
        scene.add_object(
            SceneObject::new(mesh)
                .with_material(Material::default().with_color(Rgb(100, 160, 80)))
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
    scene.add_light(Light::ambient(Rgb(255, 255, 255), 0.2));
    scene.add_light(Light::directional(
        Vec3::new(-1.0, -1.0, -1.0),
        Rgb(255, 255, 255),
    ));
    scene.add_light(Light::point(Vec3::new(5.0, 8.0, 5.0), Rgb(255, 220, 180)));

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
                }
                _ => { /* unused input event */ }
            }
        }
    }

    Ok(())
}
