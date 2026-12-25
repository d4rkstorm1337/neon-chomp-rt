"""NEON CHOMP RT - generation procédurale des modèles 3D avec Blender.

Exécution :
    blender -b --python assets/blender/generate_models.py

Tous les maillages sont construits en coordonnées « jeu » (X = avant, Y = haut,
Z = latéral), puis convertis dans l'espace Blender (Z haut). L'export glTF
(Y haut) restitue donc exactement les coordonnées jeu. Les sommets ne portent
que des positions : le shader de ray tracing calcule les normales de manière
analytique (sphères, dôme de fantôme) ou géométrique (triangles).
"""
import bpy
import math
import os
import struct
import json

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
OUT = os.path.join(ROOT, "assets", "models")
os.makedirs(OUT, exist_ok=True)


# ----------------------------------------------------------------------------
# Utilitaires géométrie
# ----------------------------------------------------------------------------
def to_blender(p):
    x, y, z = p
    return (x, -z, y)


class MeshBuilder:
    def __init__(self):
        self.verts = []
        self.faces = []
        self.mats = []
        self.mat_names = []

    def mat(self, name):
        if name not in self.mat_names:
            self.mat_names.append(name)
        return self.mat_names.index(name)

    def add(self, verts, faces, mat):
        base = len(self.verts)
        self.verts.extend(verts)
        mi = self.mat(mat)
        for f in faces:
            self.faces.append(tuple(base + i for i in f))
            self.mats.append(mi)

    def sphere(self, center, radii, mat, rings=10, segs=18, rot_y=0.0, rot_z=0.0):
        """Sphère / ellipsoïde paramétrique (pôle -> pôle)."""
        cx, cy, cz = center
        if isinstance(radii, (int, float)):
            radii = (radii, radii, radii)
        rx, ry, rz = radii
        verts = []
        ca, sa = math.cos(rot_y), math.sin(rot_y)
        cb, sb = math.cos(rot_z), math.sin(rot_z)

        def place(x, y, z):
            # rotation autour de Y puis Z (dans le plan horizontal pour les ellipses)
            x1 = x * ca + z * sa
            z1 = -x * sa + z * ca
            x2 = x1 * cb - y * sb
            y2 = x1 * sb + y * cb
            return (cx + x2, cy + y2, cz + z1)

        # pôle nord
        verts.append(place(0.0, ry, 0.0))
        for i in range(1, rings):
            theta = math.pi * i / rings
            st, ct = math.sin(theta), math.cos(theta)
            for j in range(segs):
                phi = 2.0 * math.pi * j / segs
                verts.append(place(rx * st * math.cos(phi), ry * ct, rz * st * math.sin(phi)))
        # pôle sud
        verts.append(place(0.0, -ry, 0.0))
        south = len(verts) - 1
        faces = []
        for j in range(segs):
            j2 = (j + 1) % segs
            faces.append((0, 1 + j, 1 + j2))
        for i in range(rings - 2):
            a = 1 + i * segs
            b = a + segs
            for j in range(segs):
                j2 = (j + 1) % segs
                faces.append((a + j, b + j, b + j2, a + j2))
        a = 1 + (rings - 2) * segs
        for j in range(segs):
            j2 = (j + 1) % segs
            faces.append((a + j, south, a + j2))
        self.add(verts, faces, mat)

    def tube(self, points, radii, mat, segs=10):
        """Tube le long d'une polyligne (rayon constant ou variable)."""
        pts = [tuple(p) for p in points]
        if isinstance(radii, (int, float)):
            radii = [radii] * len(pts)
        rings = []
        prev_n = None
        for k, p in enumerate(pts):
            if k == 0:
                t = tuple(pts[1][i] - pts[0][i] for i in range(3))
            elif k == len(pts) - 1:
                t = tuple(pts[-1][i] - pts[-2][i] for i in range(3))
            else:
                t = tuple(pts[k + 1][i] - pts[k - 1][i] for i in range(3))
            tl = math.sqrt(sum(v * v for v in t)) or 1.0
            t = tuple(v / tl for v in t)
            if prev_n is None:
                ref = (1.0, 0.0, 0.0) if abs(t[0]) < 0.8 else (0.0, 0.0, 1.0)
                n = (t[1] * ref[2] - t[2] * ref[1], t[2] * ref[0] - t[0] * ref[2], t[0] * ref[1] - t[1] * ref[0])
            else:
                # transport parallèle simple
                d = sum(prev_n[i] * t[i] for i in range(3))
                n = tuple(prev_n[i] - d * t[i] for i in range(3))
            nl = math.sqrt(sum(v * v for v in n)) or 1.0
            n = tuple(v / nl for v in n)
            b = (t[1] * n[2] - t[2] * n[1], t[2] * n[0] - t[0] * n[2], t[0] * n[1] - t[1] * n[0])
            prev_n = n
            r = radii[k]
            ring = []
            for j in range(segs):
                a = 2.0 * math.pi * j / segs
                ca, sa = math.cos(a), math.sin(a)
                ring.append((p[0] + r * (ca * n[0] + sa * b[0]),
                             p[1] + r * (ca * n[1] + sa * b[1]),
                             p[2] + r * (ca * n[2] + sa * b[2])))
            rings.append(ring)
        verts = [v for ring in rings for v in ring]
        faces = []
        for k in range(len(rings) - 1):
            for j in range(segs):
                j2 = (j + 1) % segs
                faces.append((k * segs + j, k * segs + j2, (k + 1) * segs + j2, (k + 1) * segs + j))
        # bouchons
        c0 = len(verts)
        verts.append(pts[0])
        c1 = len(verts)
        verts.append(pts[-1])
        for j in range(segs):
            j2 = (j + 1) % segs
            faces.append((c0, j2, j))
            base = (len(rings) - 1) * segs
            faces.append((c1, base + j, base + j2))
        self.add(verts, faces, mat)

    def lathe(self, profile, mat, segs=36):
        """Surface de révolution autour de l'axe Y. profile = [(rayon, y), ...]"""
        verts = []
        rings = []
        for (r, y) in profile:
            if r <= 1e-6:
                rings.append((len(verts), 1))
                verts.append((0.0, y, 0.0))
            else:
                start = len(verts)
                for j in range(segs):
                    a = 2.0 * math.pi * j / segs
                    verts.append((r * math.cos(a), y, r * math.sin(a)))
                rings.append((start, segs))
        faces = []
        for k in range(len(rings) - 1):
            a, na = rings[k]
            b, nb = rings[k + 1]
            if na == 1 and nb > 1:
                for j in range(nb):
                    faces.append((a, b + (j + 1) % nb, b + j))
            elif na > 1 and nb == 1:
                for j in range(na):
                    faces.append((a + j, a + (j + 1) % na, b))
            elif na > 1 and nb > 1:
                for j in range(na):
                    j2 = (j + 1) % na
                    faces.append((a + j, a + j2, b + j2, b + j))
        self.add(verts, faces, mat)

    def export(self, name, normalize=False):
        # matériaux Blender (la couleur est indicative ; le shader utilise le nom)
        bm = bpy.data.meshes.new(name)
        src_verts = self.verts
        if normalize:
            xs = [v[0] for v in src_verts]; ys = [v[1] for v in src_verts]; zs = [v[2] for v in src_verts]
            cx = (min(xs) + max(xs)) * 0.5; cy = (min(ys) + max(ys)) * 0.5; cz = (min(zs) + max(zs)) * 0.5
            ext = max(max(xs) - min(xs), max(ys) - min(ys), max(zs) - min(zs)) * 0.5
            sc = 0.5 / ext
            src_verts = [((v[0] - cx) * sc, (v[1] - cy) * sc, (v[2] - cz) * sc) for v in src_verts]
        bverts = [to_blender(v) for v in src_verts]
        bm.from_pydata(bverts, [], self.faces)
        bm.update()
        for mn in self.mat_names:
            mat = bpy.data.materials.get(mn) or bpy.data.materials.new(mn)
            bm.materials.append(mat)
        for poly, mi in zip(bm.polygons, self.mats):
            poly.material_index = mi
            poly.use_smooth = True
        obj = bpy.data.objects.new(name, bm)
        bpy.context.collection.objects.link(obj)
        bpy.ops.object.select_all(action='DESELECT')
        obj.select_set(True)
        bpy.context.view_layer.objects.active = obj
        path = os.path.join(OUT, name + ".glb")
        bpy.ops.export_scene.gltf(
            filepath=path,
            export_format='GLB',
            use_selection=True,
            export_yup=True,
            export_apply=True,
            export_normals=True,
            export_materials='EXPORT',
            export_animations=False,
            export_cameras=False,
            export_lights=False,
        )
        bpy.data.objects.remove(obj, do_unlink=True)
        bpy.data.meshes.remove(bm)
        print(f"[asset] {name}.glb : {len(self.verts)} sommets, {len(self.faces)} faces, matériaux={self.mat_names}")


# ----------------------------------------------------------------------------
# Pac-Man : sphère tronquée par un coin horizontal + deux joues planes
# ----------------------------------------------------------------------------
def build_pacman(idx, half_angle_deg):
    b = MeshBuilder()
    theta = math.radians(half_angle_deg)
    n_beta = 72
    n_lat = 20
    # beta parcourt [theta, 2pi - theta] (l'ouverture est centrée sur +X)
    # latitudes : pôles gérés par des sommets uniques
    lat_count = n_lat - 1
    ring_start = []
    verts = []
    # pôle nord
    north = len(verts)
    verts.append((0.0, 1.0, 0.0))
    for i in range(1, lat_count + 1):
        lam = -math.pi / 2 + math.pi * i / n_lat
        cl, sl = math.cos(lam), math.sin(lam)
        ring_start.append(len(verts))
        for j in range(n_beta):
            beta = theta + (2 * math.pi - 2 * theta) * j / (n_beta - 1)
            verts.append((cl * math.cos(beta), sl, cl * math.sin(beta)))
    south = len(verts)
    verts.append((0.0, -1.0, 0.0))
    faces = []
    # fan nord (premier anneau = i=1, proche du pôle nord)
    a = ring_start[0]
    for j in range(n_beta - 1):
        faces.append((north, a + j + 1, a + j))
    # quads entre anneaux
    for i in range(len(ring_start) - 1):
        a = ring_start[i]
        c = ring_start[i + 1]
        for j in range(n_beta - 1):
            faces.append((a + j, a + j + 1, c + j + 1, c + j))
    # fan sud
    a = ring_start[-1]
    for j in range(n_beta - 1):
        faces.append((a + j, a + j + 1, south))
    b.add(verts, faces, "pac_body")

    # Joues : demi-disques verticaux dans les plans beta = theta et beta = -theta
    nr, nt = 12, 24
    for side in (+1, -1):
        beta = theta if side > 0 else (2 * math.pi - theta)
        er = (math.cos(beta), 0.0, math.sin(beta))
        jv = []
        for ir in range(nr):
            r = ir / nr
            h = math.sqrt(max(0.0, 1.0 - r * r))
            for it in range(nt + 1):
                t = -1.0 + 2.0 * it / nt
                y = t * h
                jv.append((r * er[0], y, r * er[2]))
        jf = []
        for ir in range(nr - 1):
            for it in range(nt):
                a0 = ir * (nt + 1) + it
                a1 = a0 + 1
                b0 = a0 + (nt + 1)
                b1 = b0 + 1
                if side > 0:
                    jf.append((a0, a1, b1, b0))
                else:
                    jf.append((a0, b0, b1, a1))
        # les deux joues se rejoignent sur l'axe vertical ; on duplique les
        # sommets (matériau identique), aucun problème pour le BLAS.
        b.add(jv, jf, "pac_mouth")
    b.export(f"pacman_{idx}")


# ----------------------------------------------------------------------------
# Fantôme : dôme + jupe ondulée + yeux + pupilles
# ----------------------------------------------------------------------------
def build_ghost():
    b = MeshBuilder()
    M = 72          # segments autour de l'axe Y
    DOME_RINGS = 14
    SKIRT_RINGS = 10
    verts = []
    # dôme : du pôle nord (y=1) à l'équateur (y=0)
    # pôle nord
    north = 0
    verts.append((0.0, 1.0, 0.0))
    ring_start = []
    for i in range(1, DOME_RINGS + 1):
        alpha = (math.pi / 2) * i / DOME_RINGS
        sa, ca = math.sin(alpha), math.cos(alpha)
        ring_start.append(len(verts))
        for j in range(M):
            t = 2.0 * math.pi * j / M
            verts.append((sa * math.cos(t), ca, sa * math.sin(t)))
    # jupe : de l'équateur jusqu'au bord ondulé (4 pieds)
    dome_eq = ring_start[-1]
    for k in range(1, SKIRT_RINGS + 1):
        s = k / SKIRT_RINGS
        start = len(verts)
        for j in range(M):
            t = 2.0 * math.pi * j / M
            yb = -0.72 - 0.24 * math.cos(4.0 * t)
            verts.append((math.cos(t), s * yb, math.sin(t)))
        ring_start.append(start)
    faces = []
    # fan du pôle
    a = ring_start[0]
    # ordre pour normale sortante : pôle, j+1, j (vu de l'extérieur)
    for j in range(M):
        j2 = (j + 1) % M
        faces.append((north, a + j2, a + j))
    for i in range(len(ring_start) - 1):
        a = ring_start[i]
        c = ring_start[i + 1]
        for j in range(M):
            j2 = (j + 1) % M
            faces.append((a + j, a + j2, c + j2, c + j))
    b.add(verts, faces, "ghost_body")

    # Yeux blancs : ellipsoïdes situés sur la face avant (+X)
    for sz in (-1.0, 1.0):
        b.sphere((0.77, 0.23, 0.34 * sz), (0.20, 0.35, 0.235), "eye_white", rings=12, segs=20)
        b.sphere((0.935, 0.21, 0.335 * sz), 0.125, "pupil", rings=10, segs=16)
    b.export("ghost")


# ----------------------------------------------------------------------------
# Fruits bonus
# ----------------------------------------------------------------------------
def add_leaf(b, base, direction, length=0.42, width=0.22, mat="fruit_leaf", up=(0.0, 1.0, 0.0)):
    """Feuille : ellipsoïde aplati et incliné."""
    bx, by, bz = base
    dx, dy, dz = direction
    dl = math.sqrt(dx * dx + dy * dy + dz * dz) or 1.0
    yaw = math.atan2(dz, dx)
    pitch = -math.asin(max(-1.0, min(1.0, dy / dl)))
    # centre de la feuille
    cx = bx + dx * 0.5
    cy = by + dy * 0.5
    cz = bz + dz * 0.5
    b.sphere((cx, cy, cz), (length * 0.5, 0.055, width * 0.5), mat, rings=8, segs=14, rot_y=-pitch, rot_z=-yaw)


def build_cherry():
    b = MeshBuilder()
    b.sphere((-0.19, 0.22, 0.06), (0.255, 0.25, 0.25), "fruit_red", rings=14, segs=24)
    b.sphere((0.19, 0.13, -0.10), (0.245, 0.24, 0.24), "fruit_red", rings=14, segs=24)
    # tiges courbes
    b.tube([(-0.17, 0.42, 0.04), (-0.10, 0.62, 0.02), (0.02, 0.82, 0.0), (0.10, 0.92, 0.0)],
           [0.032, 0.028, 0.025, 0.022], "fruit_stem", segs=8)
    b.tube([(0.17, 0.33, -0.10), (0.15, 0.55, -0.06), (0.10, 0.78, -0.02), (0.10, 0.92, 0.0)],
           [0.03, 0.027, 0.024, 0.022], "fruit_stem", segs=8)
    add_leaf(b, (0.10, 0.92, 0.0), (0.38, 0.10, 0.10), 0.44, 0.24)
    b.export("fruit_cherry", normalize=True)


def build_strawberry():
    b = MeshBuilder()
    # profil : haut large, pointe vers le bas
    profile = [
        (0.0, 0.62), (0.20, 0.61), (0.34, 0.56), (0.42, 0.42), (0.455, 0.24),
        (0.43, 0.05), (0.36, -0.12), (0.25, -0.30), (0.12, -0.47), (0.0, -0.60),
    ]
    # léger décalage vertical pour que le fruit soit centré
    profile = [(r, y + 0.02) for r, y in profile]
    b.lathe(profile, "fruit_red", segs=40)
    # akènes (petites graines jaunes) sur la surface
    for iy, (r, y) in enumerate(profile[2:-1]):
        for k in range(8):
            ang = (k + (0.5 if iy % 2 else 0.0)) * (2 * math.pi / 8)
            rr = r + 0.012
            px, pz = rr * math.cos(ang), rr * math.sin(ang)
            b.sphere((px, y + 0.02, pz), (0.034, 0.05, 0.034), "fruit_seed", rings=6, segs=8)
    # calice : 6 feuilles vertes rayonnant autour du sommet
    for k in range(6):
        a = k * math.pi / 3.0
        dx, dz = math.cos(a), math.sin(a)
        add_leaf(b, (0.0, 0.64, 0.0), (dx * 0.36, -0.10, dz * 0.36), 0.40, 0.22)
    b.tube([(0.0, 0.60, 0.0), (0.0, 0.82, 0.0)], [0.055, 0.035], "fruit_stem", segs=10)
    b.export("fruit_strawberry", normalize=True)


def build_orange():
    b = MeshBuilder()
    b.sphere((0.0, 0.10, 0.0), (0.48, 0.445, 0.48), "fruit_orange", rings=16, segs=28)
    b.tube([(0.0, 0.52, 0.0), (0.02, 0.70, 0.0)], [0.05, 0.035], "fruit_stem", segs=10)
    add_leaf(b, (0.02, 0.68, 0.0), (0.40, 0.06, 0.10), 0.48, 0.26)
    add_leaf(b, (0.02, 0.67, 0.0), (-0.26, 0.04, -0.30), 0.38, 0.20)
    b.export("fruit_orange", normalize=True)


def build_grapes():
    b = MeshBuilder()
    rows = [
        (-0.26, 0.52, 2), (-0.26, 0.34, 3), (-0.26, 0.16, 2), (-0.26, -0.02, 1),
    ]
    positions = [
        (-0.25, 0.46, -0.15), (0.25, 0.48, -0.05), (0.0, 0.53, 0.15),
        (-0.30, 0.28, 0.06), (0.0, 0.31, -0.18), (0.29, 0.27, 0.10),
        (-0.13, 0.10, -0.10), (0.16, 0.09, 0.04), (0.0, -0.10, 0.0),
        (0.0, 0.36, 0.22), (-0.02, 0.20, 0.24),
    ]
    for p in positions:
        b.sphere(p, 0.185, "fruit_purple", rings=10, segs=16)
    b.tube([(0.0, 0.60, 0.0), (0.03, 0.78, 0.0), (0.08, 0.92, 0.0)], [0.05, 0.04, 0.03], "fruit_stem", segs=8)
    add_leaf(b, (0.05, 0.82, 0.0), (0.36, 0.12, 0.12), 0.42, 0.24)
    b.export("fruit_grapes", normalize=True)


# ----------------------------------------------------------------------------
def main():
    # nettoyage scène
    bpy.ops.wm.read_factory_settings(use_empty=True)
    angles = [52, 42, 32, 22, 12, 3]
    for i, a in enumerate(angles):
        build_pacman(i, a)
    build_ghost()
    build_cherry()
    build_strawberry()
    build_orange()
    build_grapes()
    print("[asset] terminé ->", OUT)


if __name__ == "__main__":
    main()
