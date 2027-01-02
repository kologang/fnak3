//! The game's data, as `load` builds it from the models. All positions are in PS1
//! units (229 per metre, y pointing down) and angles are 4096 to a turn.

pub const UNITS: f32 = 229.0;
pub const NUM_FRAMES: i32 = 17; // standing + 16 of walking
pub const NUM_RUN_FRAMES: i32 = 8;
/// Of each jump: 8 steps of taking off, 8 in the air and 8 of landing
pub const NUM_JUMP_FRAMES: i32 = 25;
/// From standing to sitting in a car
pub const NUM_SIT_FRAMES: i32 = 9;
/// Getting up, from straight to standing, by way of a crouch
pub const NUM_RISE_FRAMES: i32 = 25;

use bevy::math::{Vec2, Vec3};

use crate::load::Wardrobe;

pub type V3 = [i32; 3];

pub struct MapTri {
    pub pos: [V3; 3],
    /// in whole textures
    pub uv: [[f32; 2]; 3],
    pub tex: usize,
    /// 1 = two-sided, 2 = floor or ceiling, 4 = terrain
    pub flags: i32,
}

/// A piece of the wire mesh fence, in metres with y up and z forwards
pub struct FencePanel {
    /// the middle of its lower edge
    pub base: Vec3,
    /// the way it runs
    pub along: Vec3,
    /// half of its length
    pub half: f32,
    pub height: f32,
    /// (these are where everything else of the map is)
    pub tris: Vec<MapTri>,
}

impl FencePanel {
    /// Away from it
    pub fn out(&self) -> Vec3 {
        Vec3::new(self.along.z, 0.0, -self.along.x)
    }
}

#[derive(Default)]
pub struct Texture {
    pub size: u32,
    pub rgba: Vec<u8>,
}

pub struct Model {
    /// the character's own come first, and then the shirt's
    pub num_verts: usize,
    pub body_verts: usize,
    pub shirt_uvs: Vec<Vec2>,
    pub shirt_tris: Vec<[usize; 3]>,
    /// NUM_FRAMES of standing and walking, then NUM_RUN_FRAMES of running,
    /// then NUM_JUMP_FRAMES of jumping on the spot and as many of leaping forwards,
    /// then NUM_SIT_FRAMES and NUM_RISE_FRAMES
    pub verts: Vec<V3>,
    pub uvs: Vec<[i32; 2]>,
    pub tris: Vec<[usize; 3]>,
    pub tex: Texture,
    // the arm poses for holding the pistol; the right arm's vertices come first
    pub arm_verts: Vec<usize>,
    pub arm_weights: Vec<i32>,
    pub arm_right: usize,
    pub arm_poses: Vec<V3>,
    pub palm: Vec<usize>,
    pub chest: usize,
    pub grip: V3,
}

impl Model {
    pub fn frame(&self, frame: usize) -> &[V3] {
        &self.verts[frame * self.num_verts..(frame + 1) * self.num_verts]
    }
}

pub struct Gun {
    pub verts: Vec<V3>,
    pub slide: Vec<bool>,
    pub tris: Vec<[usize; 3]>,
    pub uvs: Vec<[i32; 2]>,
    pub tex: Texture,
    pub muzzle_y: i32,
    pub muzzle_z: i32,
    /// the triangles from here on are the rocket in it
    pub rocket_from: usize,
}

/// A piece of a car, in metres
#[derive(Default)]
pub struct CarPart {
    pub pos: Vec<Vec3>,
    pub uv: Vec<Vec2>,
    pub tris: Vec<[usize; 3]>,
    pub tex: usize,
}

/// A motorbike's fork and handlebars, among the flaps
pub const FORK: usize = 4;

/// A door or lid
pub struct Flap {
    /// 0 = left door, 1 = right door, 2 = boot, 3 = bonnet, or FORK
    pub which: usize,
    /// what it turns about, which the part's vertices are around
    pub hinge: Vec3,
    /// the axis, as long as how far it opens
    pub turn: Vec3,
    pub part: CarPart,
}

pub struct CarModel {
    pub body: Vec<CarPart>,
    pub flaps: Vec<Flap>,
    /// front left, front right, rear left and rear right, each around its middle
    pub wheels: Vec<CarPart>,
    /// where those middles are
    pub hubs: [Vec3; 4],
    pub textures: Vec<Texture>,
    /// for each of them, which texels are paint, and how light: see paint.rs
    pub shades: Vec<Vec<f32>>,
}

/// The PC on the table, where it stands in the world
pub struct Pc {
    pub parts: Vec<CarPart>,
    pub textures: Vec<Texture>,
    /// the corners of the screen: upper left, upper right, lower right, lower left
    pub screen: [Vec3; 4],
    /// the middle of the top of the table it stands on, and which way it faces from
    /// there: 0 is along z
    pub table: Vec3,
    pub turn: f32,
}

impl Pc {
    /// Which way the screen faces
    pub fn faces(&self) -> Vec3 {
        let [a, b, _, d] = self.screen;
        (d - a).cross(b - a).normalize()
    }
}

/// The size of the squares that floors are sorted into
pub const GROUND_CELL: i32 = 400;

pub struct Map {
    pub tris: Vec<MapTri>,
    pub gate: Vec<MapTri>,
    pub fences: Vec<FencePanel>,
    pub textures: Vec<Texture>,
    // collision: a grid of floor heights
    pub span_rows: Vec<i32>,
    pub span_runs: Vec<[i32; 2]>,
    pub span_start: Vec<i32>,
    pub spans: Vec<i32>,
    /// which of the floors one only gets onto by jumping
    pub ledges: Vec<bool>,
    /// every floor one can stand on, as it is drawn (with y up), and which of them
    /// are over each square of GROUND_CELL units
    pub ground: Vec<[Vec3; 3]>,
    pub ground_cells: std::collections::HashMap<(i32, i32), Vec<u32>>,
    pub grid_w: i32,
    pub grid_h: i32,
    pub grid_x0: i32,
    pub grid_z0: i32,
    pub grid_cell_mm: i32,
    pub spawn_x: i32,
    pub spawn_z: i32,
    pub height_unit: i32,
    pub gate_x0: i32,
    pub gate_x1: i32,
    pub gate_z0: i32,
    pub gate_z1: i32,
    pub gate_slide: i32,
    /// how high up one can fly
    pub sky: i32,
    /// where the fog starts and ends, in units, with one view and with two
    pub fog: [(f32, f32); 2],
    /// how large the parts are that it is drawn in, in metres
    pub chunk: f32,
    /// as the radar shows it
    pub overview: crate::radar::Overview,
    /// and how one gets from one place to another
    pub nav: crate::nav::Nav,
}

/// The enemies' frames: a round of walking, the same with the gun up, standing with
/// it lowered and up, and then ever deeper crouches
pub const ENEMY_STEPS: usize = 20;
pub const ENEMY_AIM_WALK: usize = ENEMY_STEPS;
pub const ENEMY_LOW: usize = 2 * ENEMY_STEPS;
pub const ENEMY_AIM: usize = ENEMY_LOW + 1;
pub const ENEMY_CROUCH: usize = ENEMY_LOW + 2;
pub const ENEMY_CROUCHES: usize = 5;

pub struct EnemyModel {
    pub frames: Vec<Vec<V3>>,
    pub parts: [EnemyPart; 2],
    /// the end of the gun when it is up
    pub muzzle: V3,
}

/// What has the same texture: every three vertices are a triangle
#[derive(Default)]
pub struct EnemyPart {
    pub verts: Vec<usize>,
    pub uvs: Vec<[f32; 2]>,
    pub tex: Texture,
}

/// In metres, with its feet in the middle, looking along z
pub struct MonsterModel {
    pub part: CarPart,
    pub texture: Texture,
}

pub struct GameData {
    /// the one it starts with
    pub map: std::sync::Arc<Map>,
    /// the characters in their own clothes
    pub models: Vec<Model>,
    pub wardrobe: Wardrobe,
    pub gun: Gun,
    pub rpg: Gun,
    pub enemy: EnemyModel,
    pub monster: MonsterModel,
    /// the places on the first map for notes, once somebody has asked for them
    pub rooms: std::sync::OnceLock<Vec<Vec<usize>>>,
    pub pc: Pc,
    /// the skibidi virus's triangles, a metre from its middle to its tips
    pub virus: Vec<[Vec3; 3]>,
    /// in the order of `car::CAR_NAMES`
    pub cars: Vec<CarModel>,
}

impl GameData {
    pub fn load() -> Self {
        crate::load::game_data()
    }

    /// What somebody has in their hands
    pub fn weapon(&self, weapon: usize) -> &Gun {
        if weapon == crate::game::RPG {
            &self.rpg
        } else {
            &self.gun
        }
    }

    /// A character wearing a shirt: 0 is none
    pub fn look(&self, model: usize, shirt: usize) -> &Model {
        if shirt == 0 {
            &self.models[model]
        } else {
            self.wardrobe.dressed(model, shirt - 1)
        }
    }

    /// The same for every test, as loading takes a while
    #[cfg(test)]
    pub fn shared() -> std::sync::Arc<GameData> {
        static DATA: std::sync::OnceLock<std::sync::Arc<GameData>> = std::sync::OnceLock::new();
        DATA.get_or_init(|| std::sync::Arc::new(GameData::load())).clone()
    }
}
