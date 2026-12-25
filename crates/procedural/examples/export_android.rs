//! Writes what the Android app needs from the desktop sources: the shaders as OpenGL ES 3.0
//! and the names, palettes and limits as JSON. Run it after changing a shader or a palette:
//! `cargo run -p procedural --example export_android -- android/assets`

use anyhow::{anyhow, Context, Result};
use naga::back::glsl;
use naga::valid::{Capabilities, ValidationFlags, Validator};
use naga::ShaderStage;
use serde_json::json;
use shared::{ProcParams, ShaderId};
use std::path::PathBuf;

fn main() -> Result<()> {
    let out: PathBuf = std::env::args().nth(1).context("usage: export_android OUT_DIR")?.into();
    std::fs::create_dir_all(out.join("shaders"))?;
    let mut list = Vec::new();
    for id in ShaderId::ALL {
        let spec = id.spec();
        let module = naga::front::wgsl::parse_str(&procedural::shader_source(id)).map_err(|e| anyhow!("{}: {e}", spec.slug))?;
        let info = Validator::new(ValidationFlags::all(), Capabilities::empty())
            .validate(&module)
            .map_err(|e| anyhow!("{}: {e:?}", spec.slug))?;
        let (vertex, _) = translate(&module, &info, ShaderStage::Vertex, "vs_main")?;
        let (fragment, block) = translate(&module, &info, ShaderStage::Fragment, "fs_main")?;
        let fragment = with_noise_table(&fragment).with_context(|| format!("{}: no noise function", spec.slug))?;
        std::fs::write(out.join(format!("shaders/{}.vert", spec.slug)), vertex)?;
        std::fs::write(out.join(format!("shaders/{}.frag", spec.slug)), fragment)?;
        let defaults = ProcParams::for_shader(id);
        list.push(json!({
            "slug": spec.slug,
            "name": spec.name,
            "description": spec.description,
            "category": spec.category,
            "density_label": spec.density_label,
            "block": block.context("the shader has no uniforms")?,
            "speed": defaults.speed,
            "brightness": defaults.brightness,
            "density": defaults.density,
            "palettes": spec.palettes.iter().map(|(name, colors)| json!({ "name": name, "colors": colors })).collect::<Vec<_>>(),
        }));
    }
    std::fs::write(out.join("wallpapers.json"), serde_json::to_string_pretty(&list)? + "\n")?;
    println!("{} wallpapers written to {}", list.len(), out.display());
    Ok(())
}

/// Phones are too slow to hash four corners for every noise lookup. The app keeps the hashes in
/// a texture, with the four corners of a cell in one texel, so one fetch replaces them all.
fn with_noise_table(source: &str) -> Option<String> {
    let start = source.find("float noise(vec2 ")?;
    let end = start + source[start..].find("\n}\n")? + 3;
    let table = "uniform highp sampler2D noise_table;

float noise(vec2 p) {
    vec2 cell = floor(p);
    vec2 f = p - cell;
    vec2 s = f * f * (3.0 - 2.0 * f);
    vec4 k = texelFetch(noise_table, ivec2(cell) & 255, 0);
    vec2 row = mix(k.xz, k.yw, s.x);
    return mix(row.x, row.y, s.y);
}
";
    Some(format!("{}{table}{}", &source[..start], &source[end..]))
}

/// Returns the source and the name of its uniform block.
fn translate(module: &naga::Module, info: &naga::valid::ModuleInfo, stage: ShaderStage, entry: &str) -> Result<(String, Option<String>)> {
    // No coordinate flags: the app draws straight to the screen, where OpenGL and WGSL agree on up.
    let options = glsl::Options { version: glsl::Version::new_gles(300), writer_flags: glsl::WriterFlags::empty(), ..Default::default() };
    let pipeline = glsl::PipelineOptions { shader_stage: stage, entry_point: entry.into(), multiview: None };
    let mut source = String::new();
    let reflection = glsl::Writer::new(&mut source, module, info, &options, &pipeline, Default::default())?.write()?;
    Ok((source, reflection.uniforms.into_values().next()))
}
