//! Labyrinthe classique 28 × 31 de NEON CHOMP RT et helpers de coordonnées.
//!
//! Convention : la grille est en « unités tuile ». Chaque cellule (col, row)
//! est centrée sur (col + 0.5, row + 0.5). Le monde 3D est centré :
//!   x_monde = gx - 14.0   (bord gauche de la colonne 0 à x = -14)
//!   z_monde = gz - 15.5   (bord haut de la ligne 0 à z = -15.5)
//! L'axe Y est vertical, la caméra du diorama regarde vers -Z.

pub const COLS: i32 = 28;
pub const ROWS: i32 = 31;

pub const MAZE: [&str; ROWS as usize] = [
    "############################",
    "#............##............#",
    "#.####.#####.##.#####.####.#",
    "#o####.#####.##.#####.####o#",
    "#.####.#####.##.#####.####.#",
    "#..........................#",
    "#.####.##.########.##.####.#",
    "#.####.##.########.##.####.#",
    "#......##....##....##......#",
    "######.##### ## #####.######",
    "######.##### ## #####.######",
    "######.##          ##.######",
    "######.## ###==### ##.######",
    "######.## #      # ##.######",
    "      .   #      #   .      ",
    "######.## #      # ##.######",
    "######.## ######## ##.######",
    "######.##          ##.######",
    "######.## ######## ##.######",
    "######.## ######## ##.######",
    "#............##............#",
    "#.####.#####.##.#####.####.#",
    "#.####.#####.##.#####.####.#",
    "#o..##................##..o#",
    "###.##.##.########.##.##.###",
    "###.##.##.########.##.##.###",
    "#......##....##....##......#",
    "#.##########.##.##########.#",
    "#.##########.##.##########.#",
    "#..........................#",
    "############################",
];

pub const TUNNEL_ROW: i32 = 14;
pub const START_GX: f32 = 14.0;
pub const START_GZ: f32 = 23.5;

/// Maison des fantômes : porte (ligne 12, colonnes 13-14), intérieur lignes 13-15.
pub const DOOR_X: f32 = 14.0;
pub const DOOR_GZ: f32 = 12.5;
pub const EXIT_GX: f32 = 14.0;
pub const EXIT_GZ: f32 = 11.5;
pub const HOUSE_GZ: f32 = 14.5;
pub const FRUIT_GX: f32 = 14.0;
pub const FRUIT_GZ: f32 = 17.5;

#[inline]
pub fn to_world(gx: f32, gz: f32) -> (f32, f32) {
    (gx - 14.0, gz - 15.5)
}

#[inline]
pub fn to_grid(wx: f32, wz: f32) -> (f32, f32) {
    (wx + 14.0, wz + 15.5)
}

#[inline]
pub fn cell_char(col: i32, row: i32) -> u8 {
    if col < 0 || col >= COLS || row < 0 || row >= ROWS {
        return b'#';
    }
    MAZE[row as usize].as_bytes()[col as usize]
}

#[inline]
pub fn is_wall(col: i32, row: i32) -> bool {
    cell_char(col, row) == b'#'
}

#[inline]
pub fn is_door(col: i32, row: i32) -> bool {
    cell_char(col, row) == b'='
}

/// Franchissable par Pac-Man (tout sauf murs et porte de la maison).
pub fn walkable_for_pac(col: i32, row: i32) -> bool {
    if row == TUNNEL_ROW && (col < 0 || col >= COLS) {
        return true; // tunnel d'enroulement
    }
    if col < 0 || col >= COLS || row < 0 || row >= ROWS {
        return false;
    }
    let c = cell_char(col, row);
    c != b'#' && c != b'='
}

/// Franchissable par les fantômes (la porte est autorisée).
pub fn walkable_for_ghost(col: i32, row: i32) -> bool {
    if row == TUNNEL_ROW && (col < 0 || col >= COLS) {
        return true;
    }
    if col < 0 || col >= COLS || row < 0 || row >= ROWS {
        return false;
    }
    cell_char(col, row) != b'#'
}

pub fn count_pellets() -> usize {
    MAZE
        .iter()
        .flat_map(|r| r.bytes())
        .filter(|c| *c == b'.' || *c == b'o')
        .count()
}
