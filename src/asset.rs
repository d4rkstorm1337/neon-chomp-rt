//! Chargement des modèles Blender (GLB) et génération du décor statique.
//! Toutes les géométries sont converties en « triangle soup » (positions
//! uniquement) : le shader de ray tracing calcule les normales à partir des
//! positions des triangles (VK_KHR_ray_tracing_position_fetch).

use crate::maze;
use glam::{Mat4, Vec3};

// Géométries 0..15 : dessus de murs, l'index encode le masque des voisins murs
// (bit 0 = haut, 1 = droite, 2 = bas, 3 = gauche). Cela permet au shader de
// tracer le liseré néon uniquement sur le contour exposé des masses de murs.
pub const STATIC_WALL_MASK_COUNT: usize = 16;
pub const STATIC_WALL_SIDE: usize = 16;
pub const STATIC_TOWER_CYAN: usize = 17;
pub const STATIC_TOWER_MAGENTA: usize = 18;
pub const STATIC_TORUS: usize = 19;
pub const STATIC_GEOM_COUNT: usize = 20;

#[derive(Clone, Debug, Default)]
pub struct GeometryData {
    /// Positions en triangle soup : 3 sommets par triangle.
    pub tris: Vec<[f32; 3]>,
}

impl GeometryData {
    pub fn triangle_count(&self) -> u32 {
        (self.tris.len() / 3) as u32
    }
}

#[derive(Clone, Debug, Default)]
pub struct AssetMesh {
    pub name: &'static str,
    /// Index de géométrie == slot matériau du shader.
    pub geoms: Vec<GeometryData>,
}

pub struct Assets {
    pub pacman: Vec<AssetMesh>,
    pub ghost: AssetMesh,
    pub fruits: Vec<AssetMesh>,
    pub static_mesh: AssetMesh,
}

const PAC_GLBS: [&[u8]; 6] = [
    include_bytes!("../assets/models/pacman_0.glb"),
    include_bytes!("../assets/models/pacman_1.glb"),
    include_bytes!("../assets/models/pacman_2.glb"),
    include_bytes!("../assets/models/pacman_3.glb"),
    include_bytes!("../assets/models/pacman_4.glb"),
    include_bytes!("../assets/models/pacman_5.glb"),
];
const GHOST_GLB: &[u8] = include_bytes!("../assets/models/ghost.glb");
const FRUIT_GLBS: [&[u8]; 4] = [
    include_bytes!("../assets/models/fruit_cherry.glb"),
    include_bytes!("../assets/models/fruit_strawberry.glb"),
    include_bytes!("../assets/models/fruit_orange.glb"),
    include_bytes!("../assets/models/fruit_grapes.glb"),
];

fn clean_mat_name(n: &str) -> &str {
    n.strip_prefix("M_").unwrap_or(n)
}

fn load_glb(name: &'static str, bytes: &[u8], slot_count: usize, map: &[(&str, usize)]) -> AssetMesh {
    let (doc, buffers, _images) = gltf::import_slice(bytes)
        .unwrap_or_else(|e| panic!("GLB {name} illisible : {e}"));
    let mut slots: Vec<Vec<[f32; 3]>> = vec![Vec::new(); slot_count];
    for node in doc.nodes() {
        let Some(mesh) = node.mesh() else { continue };
        let m = Mat4::from_cols_array_2d(&node.transform().matrix());
        for prim in mesh.primitives() {
            let mat_name = prim
                .material()
                .name()
                .map(clean_mat_name)
                .unwrap_or("default")
                .to_string();
            let slot = map
                .iter()
                .find(|(n, _)| *n == mat_name)
                .unwrap_or_else(|| panic!("{name}: matériau inconnu « {mat_name} »"))
                .1;
            let reader = prim.reader(|b| buffers.get(b.index()).map(|d| d.0.as_slice()));
            let positions: Vec<[f32; 3]> = reader
                .read_positions()
                .unwrap_or_else(|| panic!("{name}: primitive sans positions"))
                .map(|p| {
                    let v = m.transform_point3(Vec3::from_array(p));
                    [v.x, v.y, v.z]
                })
                .collect();
            let indices: Vec<u32> = match reader.read_indices() {
                Some(idx) => idx.into_u32().collect(),
                None => (0..positions.len() as u32).collect(),
            };
            if indices.len() % 3 != 0 {
                panic!("{name}: nombre d'indices non multiple de 3");
            }
            let dst = &mut slots[slot];
            for tri in indices.chunks_exact(3) {
                for &i in tri {
                    dst.push(positions[i as usize]);
                }
            }
        }
    }
    // On retire uniquement les slots vides de fin pour préserver les index.
    while slots.last().map(|v| v.is_empty()).unwrap_or(false) {
        slots.pop();
    }
    for (i, s) in slots.iter().enumerate() {
        assert!(!s.is_empty(), "{name}: slot de géométrie {i} vide");
    }
    AssetMesh {
        name,
        geoms: slots.into_iter().map(|tris| GeometryData { tris }).collect(),
    }
}

pub fn load_assets() -> Assets {
    let pac_map: &[(&str, usize)] = &[("pac_body", 0), ("pac_mouth", 1)];
    let pacman: Vec<AssetMesh> = PAC_GLBS
        .iter()
        .enumerate()
        .map(|(i, b)| {
            let name: &'static str = Box::leak(format!("pacman_{i}").into_boxed_str());
            load_glb(name, b, 2, pac_map)
        })
        .collect();

    let ghost = load_glb(
        "ghost",
        GHOST_GLB,
        3,
        &[("ghost_body", 0), ("eye_white", 1), ("pupil", 2)],
    );

    let fruit_map: &[(&str, usize)] = &[
        ("fruit_red", 0),
        ("fruit_orange", 0),
        ("fruit_purple", 0),
        ("fruit_stem", 1),
        ("fruit_leaf", 2),
        ("fruit_seed", 3),
    ];
    let fruit_names = ["fruit_cherry", "fruit_strawberry", "fruit_orange", "fruit_grapes"];
    let fruits: Vec<AssetMesh> = FRUIT_GLBS
        .iter()
        .enumerate()
        .map(|(i, b)| load_glb(fruit_names[i], b, 4, fruit_map))
        .collect();

    let static_mesh = build_static_mesh();
    Assets {
        pacman,
        ghost,
        fruits,
        static_mesh,
    }
}

// ----------------------------------------------------------------------------
// Décor statique : murs du labyrinthe, tours de la skyline, anneau néon.
// ----------------------------------------------------------------------------
fn push_quad(dst: &mut Vec<[f32; 3]>, a: [f32; 3], b: [f32; 3], c: [f32; 3], d: [f32; 3]) {
    dst.push(a);
    dst.push(b);
    dst.push(c);
    dst.push(a);
    dst.push(c);
    dst.push(d);
}

fn add_box(dst: &mut Vec<[f32; 3]>, cx: f32, cz: f32, hx: f32, hz: f32, y0: f32, y1: f32) {
    let x0 = cx - hx;
    let x1 = cx + hx;
    let z0 = cz - hz;
    let z1 = cz + hz;
    let p = |x: f32, y: f32, z: f32| [x, y, z];
    // dessus
    push_quad(dst, p(x0, y1, z0), p(x1, y1, z0), p(x1, y1, z1), p(x0, y1, z1));
    // côtés
    push_quad(dst, p(x0, y0, z0), p(x1, y0, z0), p(x1, y1, z0), p(x0, y1, z0)); // -Z
    push_quad(dst, p(x1, y0, z1), p(x0, y0, z1), p(x0, y1, z1), p(x1, y1, z1)); // +Z
    push_quad(dst, p(x0, y0, z1), p(x0, y0, z0), p(x0, y1, z0), p(x0, y1, z1)); // -X
    push_quad(dst, p(x1, y0, z0), p(x1, y0, z1), p(x1, y1, z1), p(x1, y1, z0)); // +X
}

fn build_static_mesh() -> AssetMesh {
    let mut slots: [Vec<[f32; 3]>; STATIC_GEOM_COUNT] = std::array::from_fn(|_| Vec::new());
    let wall_h = 1.0f32;

    for row in 0..maze::ROWS {
        for col in 0..maze::COLS {
            if !maze::is_wall(col, row) {
                continue;
            }
            let x0 = col as f32 - 14.0;
            let x1 = x0 + 1.0;
            let z0 = row as f32 - 15.5;
            let z1 = z0 + 1.0;
            // Dessus : regroupé par masque de voisins murs (contour néon continu).
            let is_wall_in = |c: i32, r: i32| c >= 0 && c < maze::COLS && r >= 0 && r < maze::ROWS && maze::is_wall(c, r);
            let mask = (if is_wall_in(col, row - 1) { 1 } else { 0 })
                | (if is_wall_in(col + 1, row) { 2 } else { 0 })
                | (if is_wall_in(col, row + 1) { 4 } else { 0 })
                | (if is_wall_in(col - 1, row) { 8 } else { 0 });
            push_quad(
                &mut slots[mask],
                [x0, wall_h, z0],
                [x1, wall_h, z0],
                [x1, wall_h, z1],
                [x0, wall_h, z1],
            );
            // côtés exposés uniquement vers une cellule non-mur (ou hors grille)
            // -X
            if !is_wall_in(col - 1, row) {
                push_quad(
                    &mut slots[STATIC_WALL_SIDE],
                    [x0, 0.0, z1], [x0, 0.0, z0], [x0, wall_h, z0], [x0, wall_h, z1],
                );
            }
            // +X
            if !is_wall_in(col + 1, row) {
                push_quad(
                    &mut slots[STATIC_WALL_SIDE],
                    [x1, 0.0, z0], [x1, 0.0, z1], [x1, wall_h, z1], [x1, wall_h, z0],
                );
            }
            // -Z
            if !is_wall_in(col, row - 1) {
                push_quad(
                    &mut slots[STATIC_WALL_SIDE],
                    [x0, 0.0, z0], [x1, 0.0, z0], [x1, wall_h, z0], [x0, wall_h, z0],
                );
            }
            // +Z
            if !is_wall_in(col, row + 1) {
                push_quad(
                    &mut slots[STATIC_WALL_SIDE],
                    [x1, 0.0, z1], [x0, 0.0, z1], [x0, wall_h, z1], [x1, wall_h, z1],
                );
            }
        }
    }

    // Certains masques de voisinage n'apparaissent pas dans ce labyrinthe :
    // on place un triangle minuscule hors champ pour conserver l'index de géométrie.
    for (mask, slot) in slots.iter_mut().enumerate().take(STATIC_WALL_MASK_COUNT) {
        if slot.is_empty() {
            let _ = mask;
            slot.extend_from_slice(&[[0.0, -60.0, -60.0], [0.01, -60.0, -60.0], [0.0, -60.0, -59.99]]);
        }
    }

    // Skyline : tours de verre et de néon autour de l'arène.
    // (cx, cz, demi-largeur x, demi-profondeur z, hauteur, accent)
    let towers: [(f32, f32, f32, f32, f32, usize); 13] = [
        (-20.2, -10.8, 1.15, 1.15, 5.2, STATIC_TOWER_CYAN),
        (-21.2, 3.8, 1.25, 1.45, 7.8, STATIC_TOWER_MAGENTA),
        (-18.9, 12.9, 1.10, 1.10, 4.6, STATIC_TOWER_CYAN),
        (20.3, -11.2, 1.20, 1.20, 6.8, STATIC_TOWER_MAGENTA),
        (21.2, 2.4, 1.10, 1.30, 9.2, STATIC_TOWER_CYAN),
        (19.4, 12.4, 1.20, 1.20, 5.8, STATIC_TOWER_MAGENTA),
        (-10.6, -21.0, 1.45, 1.10, 6.0, STATIC_TOWER_MAGENTA),
        (-0.4, -22.0, 1.10, 1.10, 8.4, STATIC_TOWER_CYAN),
        (10.2, -20.8, 1.35, 1.10, 5.4, STATIC_TOWER_MAGENTA),
        (-26.0, -4.6, 1.20, 1.20, 10.4, STATIC_TOWER_CYAN),
        (26.2, -3.6, 1.20, 1.20, 9.6, STATIC_TOWER_MAGENTA),
        (-19.8, 22.6, 1.20, 1.20, 8.8, STATIC_TOWER_CYAN),
        (20.6, 21.8, 1.20, 1.20, 7.2, STATIC_TOWER_MAGENTA),
    ];
    for (cx, cz, hx, hz, h, accent) in towers {
        add_box(&mut slots[accent], cx, cz, hx, hz, 0.0, h);
    }

    // Anneau néon posé sur le sol de l'arène (tore fin).
    {
        let major_r = 22.6f32;
        let minor_r = 0.042f32;
        let y0 = 0.066f32;
        let seg_u = 144;
        let seg_v = 6;
        let dst = &mut slots[STATIC_TORUS];
        let point = |i: usize, j: usize| -> [f32; 3] {
            let u = i as f32 / seg_u as f32 * std::f32::consts::TAU;
            let v = j as f32 / seg_v as f32 * std::f32::consts::TAU;
            let rr = major_r + minor_r * v.cos();
            [rr * u.cos(), y0 + minor_r * v.sin(), rr * u.sin()]
        };
        for i in 0..seg_u {
            for j in 0..seg_v {
                let a = point(i, j);
                let b = point(i + 1, j);
                let c = point(i + 1, j + 1);
                let d = point(i, j + 1);
                dst.push(a);
                dst.push(b);
                dst.push(c);
                dst.push(a);
                dst.push(c);
                dst.push(d);
            }
        }
    }

    AssetMesh {
        name: "static_world",
        geoms: slots.into_iter().map(|tris| GeometryData { tris }).collect(),
    }
}

/// Sphère unité (UV) en triangle soup — utilisée pour les gommes.
pub fn unit_sphere_geometry(rings: usize, segs: usize) -> GeometryData {
    let mut tris = Vec::new();
    let point = |i: usize, j: usize| -> [f32; 3] {
        let theta = std::f32::consts::PI * (i as f32) / (rings as f32);
        let phi = std::f32::consts::TAU * (j as f32) / (segs as f32);
        [theta.sin() * phi.cos(), theta.cos(), theta.sin() * phi.sin()]
    };
    for i in 0..rings {
        for j in 0..segs {
            let a = point(i, j);
            let b = point(i + 1, j);
            let c = point(i + 1, j + 1);
            let d = point(i, j + 1);
            if i > 0 {
                tris.push(a);
                tris.push(b);
                tris.push(c);
            }
            if i + 1 < rings {
                tris.push(a);
                tris.push(c);
                tris.push(d);
            }
        }
    }
    GeometryData { tris }
}
