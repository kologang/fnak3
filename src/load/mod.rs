//! Builds the game's data from the models in `assets/models` when it starts. This
//! is what the PS1 project's converters (`tools/*.py` there) did ahead of time,
//! so the results are still in the PS1 game's units: 229 to a metre, y down.

mod car;
mod characters;
mod enemy;
mod gun;
mod map;
mod monster;
mod pc;
mod rpg;
mod shirts;
mod virus;

pub use characters::Wardrobe;

use std::path::{Path, PathBuf};

use bevy::math::{DMat4, DVec2, DVec3};
use image::{imageops::FilterType, RgbaImage};

use crate::data::{GameData, Map, Texture, V3};

/// The assets folder: where cargo says the project is, next to the program or in a
/// folder that is in (as `target/release` is in the project), or where it was started
pub fn asset_dir() -> PathBuf {
    let told = ["BEVY_ASSET_ROOT", "CARGO_MANIFEST_DIR"].into_iter().find_map(std::env::var_os);
    if let Some(told) = told {
        return PathBuf::from(told).join("assets");
    }
    let program = std::env::current_exe().unwrap_or_default();
    // (a link to the program may be somewhere else. On Windows that would give the
    // path its long form, which not everything can read)
    let program = if cfg!(windows) { program } else { program.canonicalize().unwrap_or(program) };
    find_assets(&program).or_else(|| find_assets(&std::env::current_dir().ok()?.join("here"))).unwrap_or_else(
        || {
            eprintln!("KOLO GANG needs its \"assets\" folder next to it, in {}", program.display());
            std::process::exit(1)
        },
    )
}

/// The nearest folder of the game's assets, from a file's own folder up
fn find_assets(file: &Path) -> Option<PathBuf> {
    let all = file.ancestors().skip(1).map(|folder| folder.join("assets"));
    all.into_iter().find(|assets| assets.join("models/deathmatch.glb").is_file())
}

/// One of the maps, by its number in `maps::MAPS`
pub fn load_map(which: usize) -> Result<Map, String> {
    let site = &map::SITES[which];
    let file = asset_dir().join("models").join(site.file);
    if !file.is_file() {
        return Err(format!("There is no file {}", file.display()));
    }
    Ok(map::load(&Glb::open(&file), site))
}

pub fn game_data() -> GameData {
    let models = &asset_dir().join("models");
    let open = |name: &str| Glb::open(&models.join(format!("{name}.glb")));
    // All at once, on as many cores as there are
    std::thread::scope(|scope| {
        let map = scope.spawn(|| load_map(0).unwrap_or_else(|e| panic!("{e}")));
        let pack = scope.spawn(|| open("psx_characters_pack"));
        let enemy = scope.spawn(|| enemy::load(&open("enemy")));
        let monster = scope.spawn(|| monster::load(&open("monster")));
        let pc = scope.spawn(|| pc::load(&open("pc")));
        let gun = scope.spawn(|| gun::load(&open("usp")));
        let rpg = scope.spawn(|| rpg::load(&open("rpg")));
        let virus = scope.spawn(|| virus::load(&open("skibidi-virus")));
        let cars = crate::car::CAR_NAMES.map(|n| scope.spawn(move || car::load(&open(n), n)));
        let shirts = shirts::load(&open("drip"));
        let wardrobe = Wardrobe::load(&loaded(pack), shirts);
        GameData {
            models: wardrobe.plain(),
            wardrobe,
            map: loaded(map).into(),
            enemy: loaded(enemy),
            monster: loaded(monster),
            rooms: Default::default(),
            pc: loaded(pc),
            gun: loaded(gun),
            rpg: loaded(rpg),
            virus: loaded(virus),
            cars: cars.map(loaded).into(),
        }
    })
}

/// What a thread has loaded, or its panic
fn loaded<T>(thread: std::thread::ScopedJoinHandle<T>) -> T {
    thread.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assets_are_found_from_the_program() {
        let project = Path::new(env!("CARGO_MANIFEST_DIR"));
        let assets = Some(project.join("assets"));
        for program in
            ["kologang", "kologang.exe", "target/release/kologang", "target/x/release/kologang.exe"]
        {
            assert_eq!(find_assets(&project.join(program)), assets, "{program}");
        }
        assert_eq!(find_assets(Path::new("/kologang")), None);
    }
}

struct Glb {
    doc: gltf::Document,
    blob: Vec<u8>,
}

/// One primitive of a mesh, where its node puts it
struct Prim {
    node: String,
    /// what the node hangs from
    parent: String,
    material: usize,
    pos: Vec<DVec3>,
    uv: Vec<DVec2>,
    tris: Vec<[usize; 3]>,
}

impl Glb {
    fn open(path: &Path) -> Glb {
        let fail = |e: &dyn std::fmt::Display| -> ! { panic!("cannot load {}: {e}", path.display()) };
        let bytes = std::fs::read(path).unwrap_or_else(|e| fail(&e));
        let glb = gltf::Gltf::from_slice(&bytes).unwrap_or_else(|e| fail(&e));
        let blob = glb.blob.unwrap_or_else(|| fail(&"it has no binary data"));
        Glb { doc: glb.document, blob }
    }

    /// Every mesh in the scene, moved into place
    fn prims(&self) -> Vec<Prim> {
        let mut out = Vec::new();
        let scene = self.doc.scenes().next().expect("a scene");
        for node in scene.nodes() {
            self.walk(node, DMat4::IDENTITY, &mut out);
        }
        out
    }

    fn walk(&self, node: gltf::Node, parent: DMat4, out: &mut Vec<Prim>) {
        self.walk_in(node, parent, "", out);
    }

    fn walk_in(&self, node: gltf::Node, parent: DMat4, within: &str, out: &mut Vec<Prim>) {
        let local = node.transform().matrix().map(|column| column.map(f64::from));
        let matrix = parent * DMat4::from_cols_array_2d(&local);
        if let Some(mesh) = node.mesh() {
            for primitive in mesh.primitives() {
                let reader = primitive.reader(|_| Some(&self.blob));
                let pos: Vec<DVec3> = reader
                    .read_positions()
                    .expect("positions")
                    .map(|p| matrix.transform_point3(DVec3::from_array(p.map(f64::from))))
                    .collect();
                let uv = reader
                    .read_tex_coords(0)
                    .expect("texture coordinates")
                    .into_f32()
                    .map(|p| DVec2::new(p[0] as f64, p[1] as f64))
                    .collect();
                let indices: Vec<usize> = match reader.read_indices() {
                    Some(i) => i.into_u32().map(|i| i as usize).collect(),
                    None => (0..pos.len()).collect(),
                };
                out.push(Prim {
                    node: node.name().unwrap_or("").to_string(),
                    parent: within.to_string(),
                    material: primitive.material().index().expect("a material"),
                    pos,
                    uv,
                    tris: indices.chunks_exact(3).map(|t| [t[0], t[1], t[2]]).collect(),
                });
            }
        }
        for child in node.children() {
            self.walk_in(child, matrix, node.name().unwrap_or(""), out);
        }
    }

    fn material(&self, index: usize) -> gltf::Material<'_> {
        self.doc.materials().nth(index).expect("a material")
    }

    /// A material's picture
    fn image(&self, material: usize) -> RgbaImage {
        let material = self.material(material);
        let info = material
            .pbr_metallic_roughness()
            .base_color_texture()
            .or_else(|| material.pbr_specular_glossiness()?.diffuse_texture())
            .expect("a textured material");
        self.picture(&info.texture())
    }

    fn picture(&self, texture: &gltf::Texture) -> RgbaImage {
        match texture.source().source() {
            gltf::image::Source::View { view, .. } => {
                let bytes = &self.blob[view.offset()..view.offset() + view.length()];
                image::load_from_memory(bytes).expect("a readable picture").to_rgba8()
            }
            gltf::image::Source::Uri { uri, .. } => panic!("picture {uri} is not inside the .glb"),
        }
    }
}

/// Smaller, without see-through pixels bleeding their colour into solid ones
fn resize(image: &RgbaImage, size: u32) -> RgbaImage {
    let mut premultiplied = image.clone();
    for p in premultiplied.pixels_mut() {
        for k in 0..3 {
            p[k] = (p[k] as u32 * p[3] as u32 / 255) as u8;
        }
    }
    let mut out = image::imageops::resize(&premultiplied, size, size, FilterType::Lanczos3);
    for p in out.pixels_mut() {
        for k in 0..3 {
            p[k] = (p[k] as u32 * 255 / (p[3] as u32).max(1)).min(255) as u8;
        }
    }
    out
}

/// The PS1's colours: 5 bits each
fn fifteen_bit(c: u8) -> u8 {
    ((c >> 3) as u32 * 255 / 31) as u8
}

/// A solid texture in the PS1's colours
fn solid_texture(image: &RgbaImage, lift: impl Fn(u8) -> u8) -> Texture {
    let rgba = image
        .pixels()
        .flat_map(|p| {
            let c = [0, 1, 2].map(|k| fifteen_bit(lift(p[k])));
            // (pure black meant see-through there)
            let c = if c == [0; 3] { [8; 3] } else { c };
            [c[0], c[1], c[2], 255]
        })
        .collect();
    Texture { size: image.width(), rgba }
}

/// The nearest whole PS1 position
fn units(v: DVec3) -> V3 {
    [v.x, v.y, v.z].map(|c| c.round_ties_even() as i32)
}
