use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use ratatui_3d::math::{Mat4, Vec3};
use ratatui_3d::mesh::compute_normals;
use ratatui_3d::{Material, Mesh, Rgb, Vertex};

struct TempGlbFile(PathBuf);

impl TempGlbFile {
    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempGlbFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

pub fn parse_gltf(file_name: &str) -> io::Result<(Vec<Mesh>, Vec<Material>)> {
    eprintln!("assets/{}", file_name);
    let model_path = PathBuf::from(format!("assets/{}", file_name));
    let decompressed_glb = decompress_draco_if_needed(&model_path)?;
    let load_path = decompressed_glb
        .as_ref()
        .map_or(model_path.as_path(), TempGlbFile::path);

    let (meshes, materials) = load_gltf_scene(load_path)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    drop(decompressed_glb);

    Ok((meshes, materials))
}

fn load_gltf_scene(path: impl AsRef<Path>) -> Result<(Vec<Mesh>, Vec<Material>), String> {
    let (document, buffers, _) = gltf::import(path).map_err(|error| error.to_string())?;
    let scene = document
        .default_scene()
        .or_else(|| document.scenes().next())
        .ok_or_else(|| "GLTF document contains no scene".to_string())?;

    let mut meshes = Vec::new();
    let mut materials = Vec::new();
    let mut bounds = None;

    for node in scene.nodes() {
        load_scene_node(
            node,
            Mat4::IDENTITY,
            &buffers,
            &mut meshes,
            &mut materials,
            &mut bounds,
        )?;
    }

    let (min, max) = bounds.ok_or_else(|| "GLTF scene contains no mesh vertices".to_string())?;
    let center = (min + max) * 0.5;
    for mesh in &mut meshes {
        for vertex in &mut mesh.vertices {
            vertex.position -= center;
        }
    }

    Ok((meshes, materials))
}

fn load_scene_node(
    node: gltf::Node<'_>,
    parent_transform: Mat4,
    buffers: &[gltf::buffer::Data],
    meshes: &mut Vec<Mesh>,
    materials: &mut Vec<Material>,
    bounds: &mut Option<(Vec3, Vec3)>,
) -> Result<(), String> {
    let node_transform = Mat4::from_cols_array_2d(&node.transform().matrix());
    let world_transform = parent_transform * node_transform;
    let normal_transform = world_transform.inverse().transpose();

    if let Some(gltf_mesh) = node.mesh() {
        for primitive in gltf_mesh.primitives() {
            let reader = primitive.reader(|buffer| Some(&buffers[buffer.index()]));
            let positions = reader
                .read_positions()
                .ok_or_else(|| "Primitive missing positions".to_string())?;
            let normals = reader.read_normals().map(|iter| iter.collect::<Vec<_>>());
            let tex_coords = reader
                .read_tex_coords(0)
                .map(|iter| iter.into_f32().collect::<Vec<_>>());
            let indices: Vec<u32> = reader
                .read_indices()
                .map(|iter| iter.into_u32().collect())
                .unwrap_or_else(|| (0..positions.len() as u32).collect());

            let mut vertices = Vec::with_capacity(positions.len());
            for (index, position) in positions.enumerate() {
                let position = world_transform.transform_point3(Vec3::from_array(position));
                let normal = normals
                    .as_ref()
                    .and_then(|normals| normals.get(index))
                    .map(|normal| {
                        normal_transform
                            .transform_vector3(Vec3::from_array(*normal))
                            .normalize_or_zero()
                    })
                    .unwrap_or(Vec3::ZERO);
                let mut vertex = Vertex::new(position, normal);
                if let Some(uv) = tex_coords.as_ref().and_then(|coords| coords.get(index)) {
                    vertex = vertex.with_uv(uv[0], uv[1]);
                }

                *bounds = Some(match *bounds {
                    Some((min, max)) => (min.min(position), max.max(position)),
                    None => (position, position),
                });
                vertices.push(vertex);
            }

            if normals.is_none() {
                compute_normals(&mut vertices, &indices);
            }

            meshes.push(Mesh::new(vertices, indices));
            materials.push(material_for_primitive(&primitive));
        }
    }

    for child in node.children() {
        load_scene_node(child, world_transform, buffers, meshes, materials, bounds)?;
    }

    Ok(())
}

fn material_for_primitive(primitive: &gltf::Primitive<'_>) -> Material {
    let [red, green, blue, _] = primitive
        .material()
        .pbr_metallic_roughness()
        .base_color_factor();

    Material::default()
        .with_color(Rgb(
            (red * 255.0).round() as u8,
            (green * 255.0).round() as u8,
            (blue * 255.0).round() as u8,
        ))
        .with_specular(1.0)
}

fn decompress_draco_if_needed(path: &Path) -> io::Result<Option<TempGlbFile>> {
    let mut import = draco_gltf::open(path, draco_gltf::ValidationProfile::Gltf20)
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err.to_string()))?;

    if import.draco_primitives().next().is_none() {
        return Ok(None);
    }

    import
        .decompress_in_place()
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err.to_string()))?;

    // `decompress_in_place` appends raw accessors and leaves old Draco stub accessors
    // without a `bufferView`, which `gltf` 1.4's strict validator rejects unless patched.
    let root = import.document_mut().as_value_mut();
    let has_buffer_views = root
        .get("bufferViews")
        .and_then(draco_gltf::JsonValue::as_array)
        .is_some_and(|views| !views.is_empty());
    if has_buffer_views
        && let Some(accessors) = root
            .get_mut("accessors")
            .and_then(draco_gltf::JsonValue::as_array_mut)
    {
        for accessor in accessors {
            if accessor.get("bufferView").is_none() && accessor.get("sparse").is_none() {
                accessor["bufferView"] = draco_gltf::JsonValue::from(0usize);
                accessor["count"] = draco_gltf::JsonValue::from(0usize);
            }
        }
    }

    let glb_bytes = import
        .to_bytes(draco_gltf::OutputFormat::GlbV2)
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err.to_string()))?;

    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("model");
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let temp_path = std::env::temp_dir().join(format!(
        "space-term-{stem}-{}-{nanos}.glb",
        std::process::id()
    ));

    std::fs::write(&temp_path, glb_bytes)?;
    Ok(Some(TempGlbFile(temp_path)))
}
