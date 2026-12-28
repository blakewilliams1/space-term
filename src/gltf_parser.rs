use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use ratatui_3d::{Material, Mesh, Rgb};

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

    let meshes = ratatui_3d::loader::gltf::load_gltf(load_path).expect("Failed to load model file");
    let materials = load_gltf_materials(load_path).expect("Failed to load model materials");
    drop(decompressed_glb);

    Ok((meshes, materials))
}

fn load_gltf_materials(path: impl AsRef<std::path::Path>) -> Result<Vec<Material>, String> {
    let gltf = gltf::Gltf::open(path).map_err(|error| error.to_string())?;

    Ok(gltf
        .document
        .meshes()
        .flat_map(|mesh| mesh.primitives())
        .map(|primitive| {
            let [red, green, blue, _] = primitive
                .material()
                .pbr_metallic_roughness()
                .base_color_factor();
            //eprintln!("red: {:?}, green: {:?}, blue {:?}", red * 255.0, green * 255.0, blue * 255.0);
            Material::default()
                .with_color(Rgb(
                    (red * 255.0).round() as u8,
                    (green * 255.0).round() as u8,
                    (blue * 255.0).round() as u8,
                ))
                .with_specular(1.0)
        })
        .collect())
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
