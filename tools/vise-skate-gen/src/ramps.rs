//! `ramp-models`: placeable ramp / ledge / rail props with their exact collision (generated/data/ramp_models.bin +
//! ramp_models.json), a port of tools/gen/gen_skate_ramp_models.py that writes the same bytes (the json's `generated`
//! time aside; the ss_24 park pieces (SS24, 2026-12-14) are Rust only). Method and file layout: the Python docstring. Models read in memory (no extracted/ copies); the
//! reference header generated/include/ramp_models_data.hpp (tests only) is not written: the Python writes it.

use crate::datafile::{write_file, Writer};
use crate::game::Game;
use crate::placement::glob;
use crate::pyjson::{self, fl, opt, s, J};
use crate::pymath::{py_max, py_round_n, NeumaierSum};
use crate::parkrails;
use crate::zbn::{self, add, cross, dot, mulv, sub, u16_at, u8_at, ptr_at, vec3_at, Bad, Mat, Tri, V3, R};
use crate::Progress;
use anyhow::{anyhow, bail, Context, Result};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use vicerpf_core::rpf::Archive;

const SEG: usize = 6;
const CATEGORIES: [(&str, &str); 6] =
    [("ramps", "Ramps"), ("rails", "Rails"), ("ledges", "Ledges & blocks"), ("bowls", "Bowls / pipes"), ("park", "Park pieces"), ("misc", "Misc")];
const WEAPONS_RPF: &str = "data.rpf/models/weapons.rpf";
const MAX_MODELS: usize = 64; // src/skate_data.hpp kMaxModels
const MAX_PER_CATEGORY: usize = 12; // src/skate_data.hpp kMaxPerCategory

// id, menu text, category, model, kind, material (1 concrete, 53 wood, 55 metal), why, z_lift: the Python's CURATED
#[rustfmt::skip]
// 2026-12-14 (owner): the 37 GTA VI props that were here were scrapped ("none of them are good"); none came from Skate 3
// files. World-label picks (read_picks) still apply.
const CURATED: [(&str, &str, &str, &str, &str, u8, &str, f64); 0] = [];
// 2026-12-14 (owner): the palette starts with GTA VI's own skate park pieces (ss_24), the Skate 3 port later. Map
// drawables with no embedded bound: park_row cuts their collision out of the park's ss_24_*.zbn tiles and measures z_lift
// (the 0.0 here is a placeholder). A piece that can't be cut is skipped, never fatal. Spawning them is unverified in
// game (ramps.cpp gates them with IS_MODEL_VALID and greys out a piece that fails).
#[rustfmt::skip]
const SS24: [(&str, &str, &str, &str, &str, u8, &str, f64); 9] = [
    ("ss24_a", "Park piece A", "park", "ss_24_ground_structure_01_a", "ramp", 1, "ss_24 skate park deck piece", 0.0),
    ("ss24_b", "Park piece B", "park", "ss_24_ground_structure_01_b", "ramp", 1, "ss_24 skate park deck piece", 0.0),
    ("ss24_c", "Park piece C", "park", "ss_24_ground_structure_01_c", "ramp", 1, "ss_24 skate park deck piece", 0.0),
    ("ss24_d", "Park piece D", "park", "ss_24_ground_structure_01_d", "ramp", 1, "ss_24 skate park deck piece", 0.0),
    ("ss24_e", "Park piece E", "park", "ss_24_ground_structure_01_e", "ramp", 1, "ss_24 skate park deck piece", 0.0),
    ("ss24_f", "Park piece F", "park", "ss_24_ground_structure_01_f", "ramp", 1, "ss_24 skate park deck piece", 0.0),
    ("ss24_railsa", "Park rail set A", "rails", "ss_24_ground_structure_01_railsa", "rail", 55, "ss_24 skate park rail set", 0.0),
    ("ss24_railsb", "Park rail set B", "rails", "ss_24_ground_structure_01_railsb", "rail", 55, "ss_24 skate park rail set", 0.0),
    ("ss24_pipe", "Park pipe rail", "rails", "ss_24_pipe_01", "rail", 55, "ss_24 skate park pipe rail", 0.0),
];
// 2026-12-14 donor archetypes (code/brain/world/skate/notes/2026-12-14-map-piece-probe-result.md route C): the ss_24
// archetypes exist only while the park's map typ is loaded, so each piece's drawable is served by vise-vfs in place of
// a prop no map section, interior or script places (vicerpf refs = its own props typ only), txd 0, never a des_*
// destruction prop (a scripted sequence could load it; 2026-12-14 safety review). Order = SS24. Picked to cover each
// piece's bounding sphere best; the shortfalls are in the 2026-12-14 ss24-palette note (a donor sphere smaller than
// the piece can cull it early at the screen edges; D and F fall short by 14.4 / 10.6 m).
const SS24_DONOR: [&str; 9] = [
    "prefab_am_cargo_ship_m_stern_02",
    "prefab_am_lifeboatcranes_03",
    "prefab_am_subs_voltbreaker_01b",
    "mint_prefab_cabin_03a",
    "mint_nm33_aph1b_floor_05a",
    "tl_disrepboat_base_02",
    "prefab_am_cargo_ship_cabling_01",
    "prefab_am_billboard_roof_l_01a",
    "prefab_am_disrepboat_tarp_long",
];
/// Where the donor overrides go (generated/, installed to <VISE folder>\mods\stream\vise_skate\ss24 by install.ps1).
pub const DONOR_DIR: &str = "mods/stream/vise_skate/ss24";
#[rustfmt::skip]
const REJECTED: [(&str, &str); 22] = [
    ("prop_am_racing_ramp_3x5_10deg_01a", "collision bbox z -1.49..2.35 with a ridge across: not a flat ramp as modelled"),
    ("prop_am_racing_ramp_3x5_20deg_01a", "same ramp as papa_3x5_20deg (0..1.71 m): duplicate"),
    ("prop_am_ramp_boat_01a", "boat trailer ramp, bound z -3.21..3.12: tilted, not a ground ramp"),
    ("prop_am_ramp_boat_02a", "boat launch ramp 11.5 x 6.7 m, 1.2 m of it below z 0 (meant to enter water)"),
    ("prefab_am_scaffold_ramp_set_01", "scaffold stair ramps, 9324 triangles, 7 m high scaffolding"),
    ("prop_am_cement_blocks_04b", "1.62 m high"),
    ("prop_am_bleachers_01a", "two-tier seats 0.45 / 0.86 m: the bench is simpler"),
    ("prop_am_steps_airport_01a", "0.76 m long step set, 1290 triangles"),
    ("prop_am_bikerack_02a", "only 0.4 m long"),
    ("prop_am_bikerack_04a", "wave rack, 7704 triangles"),
    ("prop_am_plywood_01a", "a flat sheet on the ground (1 cm)"),
    ("prop_am_fencetech_rail_02_3m", "fence 2.2 m high"),
    ("*funbox* / *halfpipe* / *quarter* (props)", "no such props in the archives (vicerpf find)"),
    ("ss_24_ground_structure_01 / ss_24_pipe_02", "the whole park slab (68 x 108 m, 50k collision triangles, its bowl 2.9 m below the origin: hidden under flat ground) / a second pipe the same size as pipe_01. The other ss_24 pieces are in SS24"),
    ("prop_am_bike_ramp_01a", "only 0.15 m high, bound z from -0.09"),
    ("prop_am_con_railings_01h / 01j / 03* / 04a", "stair / post pieces: 1.5 .. 3.7 m tall, not a flat top rail"),
    ("prop_am_fence_rail_01a .. 10a", "fences 1.5 .. 3.5 m high (09b kept as the park piece)"),
    ("prop_am_bench_01a / 02a / 05a / 15a / wood_01a", "backrests to 1.0 .. 1.4 m: no flat top ledge"),
    ("prop_am_trailer_stairs_01a / 01b / 01c", "4300 .. 5700 triangles, 4.3 .. 5.9 m: 02a kept"),
    ("prop_am_pallet_stack_01a", "8568 triangles"),
    ("prop_am_wall_concrete_backdrop_01a", "a single 2-triangle plane (one-sided wall)"),
    ("prop_am_groundpipe_01a / 02a", "0.36 .. 0.9 m long"),
];

type Model<'a> = (&'a str, &'a str, &'a str, &'a str, &'a str, u8, &'a str, f64);

/// A world-label park pick (2026-12-11): an object the user marked "Park editor: <category>" in the world-label
/// editor (tools/luau/world_labels.luau). id = the model name, so ramps.json ids never change.
#[derive(Debug, PartialEq)]
pub struct Pick {
    pub name: String,
    pub display: String,
    pub group: String,
    pub kind: &'static str,
    pub mat: u8,
    pub why: String,
}

/// The picks in world_labels.json (<VISE folder>\scripts\.data) whose model key names.tsv (<VISE folder>\plugins\skate\cache\bounds:
/// key64<TAB>name) resolves, minus names in `taken`; and a line per skipped pick. Same rule as
/// gen_skate_ramp_models.read_picks. shortcut: names.tsv only (no archive-wide key search), extend if picks go unnamed.
pub fn read_picks(labels: &str, names_tsv: &str, taken: &[&str]) -> (Vec<Pick>, Vec<String>) {
    let names: HashMap<u64, &str> = names_tsv
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| {
            let mut f = l.split('\t');
            Some((u64::from_str_radix(f.next()?.trim(), 16).ok()?, f.next()?.trim()))
        })
        .collect();
    let (mut picks, mut skipped): (Vec<Pick>, Vec<String>) = (Vec::new(), Vec::new());
    let js: serde_json::Value = match serde_json::from_str(labels) {
        Ok(v) => v,
        Err(e) => return (picks, vec![format!("world_labels.json unreadable: {e}")]),
    };
    for l in js["labels"].as_array().into_iter().flatten() {
        let Some(group) = l["park"].as_str().filter(|p| !p.is_empty() && *p != "no") else { continue };
        let (id, desc) = (l["id"].as_i64().unwrap_or(0), l["desc"].as_str().unwrap_or(""));
        let what = format!("label #{id} ({desc})");
        let key = l["model"].as_str().and_then(|m| u64::from_str_radix(m.trim_start_matches("0x"), 16).ok());
        let Some(key) = key.filter(|_| l["etype"].as_i64() == Some(3)) else {
            skipped.push(format!("{what}: not an object with a model key"));
            continue;
        };
        if !CATEGORIES.iter().any(|c| c.0 == group) {
            skipped.push(format!("{what}: unknown park category {group}"));
            continue;
        }
        let Some(&name) = names.get(&key) else {
            skipped.push(format!("{what}: no name for 0x{key:016X} in the bounds cache names.tsv"));
            continue;
        };
        if taken.contains(&name) || picks.iter().any(|p| p.name == name) {
            skipped.push(format!("{what}: {name} is already in the palette"));
            continue;
        }
        let (kind, mat) = match group {
            "rails" => ("rail", 55),
            "ledges" => ("ledge", 1),
            _ => ("ramp", 1),
        };
        let display = if desc.is_empty() { name.to_string() } else { desc.to_string() };
        picks.push(Pick { name: name.into(), display, group: group.into(), kind, mat, why: format!("world {what} pick") });
    }
    (picks, skipped)
}

// ---- maths (the generator's own norm: zero vector below 1e-12) ----
fn length(a: V3) -> f64 {
    dot(a, a).sqrt()
}
fn norm(a: V3) -> V3 {
    let n = length(a);
    if n > 1e-12 {
        [a[0] / n, a[1] / n, a[2] / n]
    } else {
        [0.0; 3]
    }
}
fn tri_n(t: &Tri) -> V3 {
    cross(sub(t[1], t[0]), sub(t[2], t[0]))
}
fn flip(t: Tri) -> Tri {
    [t[0], t[2], t[1]]
}
/// Python min(...) / max(...) of a sequence: the first of equal values wins.
fn py_min_of(it: impl Iterator<Item = f64>) -> f64 {
    it.reduce(|a, b| if b < a { b } else { a }).unwrap()
}
fn py_max_of(it: impl Iterator<Item = f64>) -> f64 {
    it.reduce(py_max).unwrap()
}

// ---- archive access (vicerpf find / extract / cat in memory) ----
/// Every .zft / .zdr entry path by lowercase file name, in `vicerpf find` order: `vicerpf find <game> <file>` for a
/// plain file name (no wildcards) is this list.
pub type Drawables = HashMap<String, Vec<String>>;
pub fn drawables(game: &Game, archives: &[Archive]) -> Drawables {
    let mut idx = Drawables::new();
    for a in archives {
        for e in &a.entries {
            let n = game.name(e);
            let f = n.to_ascii_lowercase();
            if f.ends_with(".zft") || f.ends_with(".zdr") {
                idx.entry(f).or_default().push(format!("{}/{n}", a.label));
            }
        }
    }
    idx
}

/// gen_skate_board_models.find_entry: the first `vicerpf find` hit of name.zft, else name.zdr, under levels/ or weapons.
pub fn find_entry(idx: &Drawables, name: &str) -> Option<String> {
    for ext in [".zft", ".zdr"] {
        let file = format!("{name}{ext}");
        let tail = format!("/{file}");
        let hits = idx.get(&file.to_ascii_lowercase()).map_or(&[][..], |v| &v[..]);
        if let Some(h) = hits.iter().find(|h| (h.starts_with("levels") || h.starts_with(&format!("{WEAPONS_RPF}/"))) && h.ends_with(&tail)) {
            return Some(h.clone());
        }
    }
    None
}

/// The bytes `vicerpf extract <archive> -p <name>` writes for an entry path `archive/name` (the last match wins).
pub fn read_entry(game: &Game, archives: &[Archive], entry: &str) -> Option<Vec<u8>> {
    let (arch, name) = entry.rsplit_once('/')?;
    let a = archives.iter().find(|a| a.label == arch)?;
    let e = a.entries.iter().filter(|e| glob(name, &game.name(e))).last()?;
    a.read(&game.exe, e).ok()
}

/// gen_skate_board_models.archetype for a props archive: (metadata path, bbMin, bbMax) of the archetype record.
fn archetype(game: &Game, archives: &[Archive], entry: &str, name: &str) -> (String, Option<V3>, Option<V3>) {
    let arch_rpf = entry.rsplit_once('/').unwrap().0;
    let file = arch_rpf.rsplit('/').next().unwrap();
    let base = &file[..file.len() - 4];
    let meta_rpf = format!("{}_metadata.rpf", &arch_rpf[..arch_rpf.len() - 4]);
    let meta = format!("{meta_rpf}/{base}");
    // vicerpf cat: the first entry whose name hash is the base name's
    let key64 = vicerpf_core::hash::name64(base);
    let data = archives
        .iter()
        .find(|a| a.label == meta_rpf)
        .and_then(|a| a.entries.iter().find(|e| e.name == key64).and_then(|e| a.read(&game.exe, e).ok()))
        .unwrap_or_default();
    match arch_box(&data, name) {
        Some((lo, hi)) => (meta, Some(lo), Some(hi)),
        None => (meta, None, None),
    }
}

/// The archetype record's (bbMin, bbMax) for `name` in a _metadata archetype file.
fn arch_box(data: &[u8], name: &str) -> Option<(V3, V3)> {
    let key = vicerpf_core::hash::name64(name).to_le_bytes();
    let f = |o: usize| -> Option<f64> { Some(f32::from_le_bytes(data.get(o..o + 4)?.try_into().unwrap()) as f64) };
    let mut i = 0;
    while let Some(p) = data.get(i..).and_then(|d| d.windows(8).position(|w| w == key)) {
        let i0 = i + p;
        for again in [0x20, 0x18] {
            if data.get(i0 + again..i0 + again + 8) != Some(&key[..]) {
                continue;
            }
            let v: Option<Vec<f64>> = (0..10).map(|k| f(i0 + 0x38 + 4 * k)).collect();
            let Some(v) = v else { continue }; // shortcut: the Python's struct.error here would crash; never seen
            let ok = (0..3).all(|k| {
                let e = v[k + 3] - v[k];
                0.0 <= e && e < 100.0
            }) && 0.0 < v[9]
                && v[9] < 100.0;
            if ok {
                return Some(([v[0], v[1], v[2]], [v[3], v[4], v[5]]));
            }
        }
        i = i0 + 1;
    }
    None
}

// ---- bound walk ----
#[derive(PartialEq, Clone, Copy)]
enum Kind {
    Convex,
    Bvh,
    Box,
    Tube,
}
struct Child {
    kind: Kind,
    tris: Vec<Tri>,
    prims: Option<(V3, V3, f64, bool)>,
}

fn tube(mut p0: V3, mut p1: V3, r: f64, capsule: bool) -> Vec<Tri> {
    if capsule {
        // flat caps pushed out by r instead of sphere fans
        let w = norm(sub(p1, p0));
        if length(w) > 0.0 {
            (p0, p1) = (sub(p0, mulv(w, r)), add(p1, mulv(w, r)));
        }
    }
    let mut t = Vec::new();
    zbn::tube_tris(p0, p1, r, false, SEG, &mut t);
    t
}

fn walk(b: &[u8], o: usize, mat: &Mat, out: &mut Vec<Child>, counts: &mut BTreeMap<u8, usize>) -> R<()> {
    let t = u8_at(b, o + 0x10)?;
    *counts.entry(t).or_default() += 1;
    if t == zbn::T_COMPOSITE {
        let (arr, mats) = (ptr_at(b, o + 0x70)?, ptr_at(b, o + 0x78)?);
        for i in 0..u16_at(b, o + 0x9A)? as usize {
            let Some(c) = ptr_at(b, arr.ok_or(Bad)? + 8 * i)? else { continue };
            let m: Mat = match mats {
                None => None,
                Some(mp) => {
                    let q = mp + 0x40 * i;
                    b.get(q..q + 0x40).ok_or(Bad)?;
                    Some([vec3_at(b, q)?, vec3_at(b, q + 16)?, vec3_at(b, q + 32)?, vec3_at(b, q + 48)?])
                }
            };
            walk(b, c, &zbn::mul(mat, &m), out, counts)?;
        }
        return Ok(());
    }
    if t == zbn::T_GEOM || t == zbn::T_BVH {
        let p = zbn::geometry(b, o, mat)?;
        let v = &p.verts;
        let (mut tris, mut tubes) = (Vec::new(), Vec::new());
        for &(pt, ix, r) in &p.polys {
            match pt {
                zbn::P_TRI => tris.push([v[ix[0]], v[ix[1]], v[ix[2]]]),
                zbn::P_BOX => {
                    let mut bt = Vec::new();
                    zbn::box_tris(ix.map(|i| v[i]), &mut bt);
                    out.push(Child { kind: Kind::Box, tris: bt, prims: None });
                }
                zbn::P_CAPSULE | zbn::P_CYLINDER => tubes.push((v[ix[0]], v[ix[1]], r, pt == zbn::P_CAPSULE)),
                _ => {
                    let c = v[ix[0]];
                    out.push(Child { kind: Kind::Tube, tris: tube(sub(c, [0.0, 0.0, r]), add(c, [0.0, 0.0, r]), r, false), prims: Some((c, c, r, true)) });
                }
            }
        }
        if !tris.is_empty() {
            out.push(Child { kind: if t == zbn::T_GEOM { Kind::Convex } else { Kind::Bvh }, tris, prims: None });
        }
        for tb in tubes {
            out.push(Child { kind: Kind::Tube, tris: tube(tb.0, tb.1, tb.2, tb.3), prims: Some(tb) });
        }
        return Ok(());
    }
    let (mn, mx) = (vec3_at(b, o + 0x30)?, vec3_at(b, o + 0x20)?);
    if t == zbn::T_BOX {
        let loc = [[mn[0], mn[1], mn[2]], [mx[0], mx[1], mn[2]], [mx[0], mn[1], mx[2]], [mn[0], mx[1], mx[2]]];
        let mut bt = Vec::new();
        zbn::box_tris(loc.map(|q| zbn::xf(mat, q)), &mut bt);
        out.push(Child { kind: Kind::Box, tris: bt, prims: None });
    } else if zbn::ROUND.contains(&t) {
        let (cx, cy, cz) = ((mn[0] + mx[0]) * 0.5, (mn[1] + mx[1]) * 0.5, (mn[2] + mx[2]) * 0.5);
        let (r, hy) = ((mx[0] - mn[0]) * 0.5, (mx[1] - mn[1]) * 0.5);
        if t == 0 {
            let c = zbn::xf(mat, [cx, cy, cz]);
            out.push(Child { kind: Kind::Tube, tris: tube(sub(c, [0.0, 0.0, r]), add(c, [0.0, 0.0, r]), r, false), prims: Some((c, c, r, true)) });
        } else {
            let h = if t == 1 { py_max(0.0, hy - r) } else { hy };
            let (a, c) = (zbn::xf(mat, [cx, cy - h, cz]), zbn::xf(mat, [cx, cy + h, cz]));
            out.push(Child { kind: Kind::Tube, tris: tube(a, c, r, t == 1), prims: Some((a, c, r, t == 1)) });
        }
    } else {
        return Err(Bad);
    }
    Ok(())
}

/// Möller-Trumbore: any triangle (other than `skip`) hit by o + s d, s > 1e-4.
fn ray_hits(tris: &[Tri], o: V3, d: V3, skip: usize) -> bool {
    for (i, t) in tris.iter().enumerate() {
        if i == skip {
            continue;
        }
        let (e1, e2) = (sub(t[1], t[0]), sub(t[2], t[0]));
        let p = cross(d, e2);
        let det = dot(e1, p);
        if det.abs() < 1e-12 {
            continue;
        }
        let inv = 1.0 / det;
        let s = sub(o, t[0]);
        let u = dot(s, p) * inv;
        if u < 0.0 || u > 1.0 {
            continue;
        }
        let q = cross(s, e1);
        let v = dot(d, q) * inv;
        if v < 0.0 || u + v > 1.0 {
            continue;
        }
        if dot(e2, q) * inv > 1e-4 {
            return true;
        }
    }
    false
}

#[derive(Default)]
struct Stats {
    convex_flipped: i128,
    bvh_up: i128,
    bvh_down: i128,
    bvh_kept: i128,
    bars_boxed: i128,
}

/// A convex solid's triangles wound outward from its centroid.
fn outward(ts: Vec<Tri>, st: &mut Stats) -> Vec<Tri> {
    if ts.is_empty() {
        return ts;
    }
    let mut cen = [0.0; 3];
    for (k, c) in cen.iter_mut().enumerate() {
        let mut s = NeumaierSum::new();
        ts.iter().for_each(|t| t.iter().for_each(|v| s.add(v[k])));
        *c = s.value();
    }
    let cen = mulv(cen, 1.0 / (3 * ts.len()) as f64);
    ts.into_iter()
        .map(|t| {
            let m = mulv(add(add(t[0], t[1]), t[2]), 1.0 / 3.0);
            let n = tri_n(&t);
            let mut d = dot(norm(n), sub(m, cen));
            if d.abs() < 1e-3 {
                d = n[2]; // a flat part: face up
            }
            if d < 0.0 {
                st.convex_flipped += 1;
                flip(t)
            } else {
                t
            }
        })
        .collect()
}

fn build(children: Vec<Child>) -> Result<(Vec<Tri>, Stats)> {
    let zmax = py_max_of(children.iter().flat_map(|c| c.tris.iter().flat_map(|t| t.iter().map(|v| v[2]))));
    let mut st = Stats::default();
    let bar = |c: &Child| -> bool {
        let Some((p0, p1, r, _)) = c.prims else { return false };
        let d = sub(p1, p0);
        let l = length(d);
        c.kind == Kind::Tube && l > 0.3 && r <= 0.1 && d[2].abs() / l < 0.17 && py_max(p0[2], p1[2]) + r >= zmax - 0.05
    };
    let (mut tris, mut bvh_idx): (Vec<Tri>, Vec<usize>) = (Vec::new(), Vec::new());
    for c in children {
        if bar(&c) {
            let (mut p0, mut p1, r, cap) = c.prims.unwrap();
            let w = norm(sub(p1, p0));
            if cap {
                (p0, p1) = (sub(p0, mulv(w, r)), add(p1, mulv(w, r)));
            }
            let side = norm(cross(w, [0.0, 0.0, 1.0]));
            let mut up = cross(side, w);
            if up[2] < 0.0 {
                up = mulv(up, -1.0);
            }
            let m = mulv(add(p0, p1), 0.5);
            let hl = length(sub(p1, p0)) * 0.5;
            let mut corners = Vec::with_capacity(8);
            for sx in [-1.0, 1.0] {
                for sy in [-1.0, 1.0] {
                    for sz in [-1.0, 1.0] {
                        corners.push(add(add(add(m, mulv(w, sx * hl)), mulv(side, sy * r)), mulv(up, sz * r)));
                    }
                }
            }
            let mut bt = Vec::new();
            zbn::box_tris([corners[0], corners[6], corners[5], corners[3]], &mut bt);
            tris.extend(outward(bt, &mut st));
            st.bars_boxed += 1;
            println!("    top bar {:.2} m long, r {:.3} at z {:.3} -> box bar (flat top, vertical sides)", 2.0 * hl, r, m[2] + r);
            continue;
        }
        if c.kind == Kind::Bvh {
            bvh_idx.extend(tris.len()..tris.len() + c.tris.len());
            tris.extend(c.tris);
        } else {
            tris.extend(outward(c.tris, &mut st));
        }
    }
    // BVH meshes: up / down by what lies above / below the triangle (rays against the whole model)
    for i in bvh_idx {
        let t = tris[i];
        let n = norm(tri_n(&t));
        if n[2].abs() <= 0.2 {
            st.bvh_kept += 1;
            continue;
        }
        let m = mulv(add(add(t[0], t[1]), t[2]), 1.0 / 3.0);
        let up_clear = !ray_hits(&tris, add(m, [0.0, 0.0, 1e-3]), [0.0, 0.0, 1.0], i);
        let dn_clear = !ray_hits(&tris, sub(m, [0.0, 0.0, 1e-3]), [0.0, 0.0, -1.0], i);
        if up_clear && !dn_clear && n[2] < 0.0 {
            tris[i] = flip(t);
            st.bvh_up += 1;
        } else if dn_clear && !up_clear && n[2] > 0.0 {
            tris[i] = flip(t);
            st.bvh_down += 1;
        } else {
            st.bvh_kept += 1;
        }
    }
    tris.retain(|t| length(tri_n(t)) > 1e-8);
    Ok((tris, st))
}

/// (axis 0 / 1, sign, evidence) the plugin aligns with the player's forward.
fn forward_axis(tris: &[Tri], kind: &str, lo: V3, hi: V3) -> (usize, i32, [f64; 2]) {
    if kind == "ramp" {
        let mut acc = [0.0f64; 2];
        for t in tris {
            let n = tri_n(t);
            let a = length(n) * 0.5;
            let n = norm(n);
            if 0.5 < n[2] && n[2] < 0.995 {
                acc[0] -= n[0] * a; // a slope rising toward +x has a normal leaning to -x
                acc[1] -= n[1] * a;
            }
        }
        let ax = if acc[0].abs() > acc[1].abs() { 0 } else { 1 };
        return (ax, if acc[ax] > 0.0 { 1 } else { -1 }, acc);
    }
    let ext = [hi[0] - lo[0], hi[1] - lo[1]];
    (if ext[0] >= ext[1] { 0 } else { 1 }, 1, ext)
}

/// Top height along the forward axis (centre line), for the json.
fn top_profile(tris: &[Tri], lo: V3, hi: V3, ax: usize, sgn: i32) -> Vec<Option<f64>> {
    let n = 10;
    let oth = 1 - ax;
    let c = (lo[oth] + hi[oth]) * 0.5;
    (0..=n)
        .map(|i| {
            let f = i as f64 / n as f64;
            let s = lo[ax] + (hi[ax] - lo[ax]) * if sgn > 0 { f } else { 1.0 - f };
            let (x, y) = if ax == 0 { (s, c) } else { (c, s) };
            let mut best: Option<f64> = None;
            for t in tris {
                let (a, b, cc) = (t[0], t[1], t[2]);
                let d = (b[1] - cc[1]) * (a[0] - cc[0]) + (cc[0] - b[0]) * (a[1] - cc[1]);
                if d.abs() < 1e-12 {
                    continue;
                }
                let l1 = ((b[1] - cc[1]) * (x - cc[0]) + (cc[0] - b[0]) * (y - cc[1])) / d;
                let l2 = ((cc[1] - a[1]) * (x - cc[0]) + (a[0] - cc[0]) * (y - cc[1])) / d;
                let l3 = 1.0 - l1 - l2;
                if py_min_of([l1, l2, l3].into_iter()) < -1e-6 {
                    continue;
                }
                let z = l1 * a[2] + l2 * b[2] + l3 * cc[2];
                if best.is_none_or(|b| z > b) {
                    best = Some(z);
                }
            }
            best.map(|z| py_round_n(z, 3))
        })
        .collect()
}

/// f4 of the header ('%.4f', "-0.0000" -> "0.0000") as the binary32 the .bin carries.
fn f4(w: &mut Writer, x: f64) {
    let t = format!("{x:.4}");
    w.f32t(if t == "-0.0000" { "0.0" } else { &t });
}

struct Row {
    i: usize,
    key: u64,
    entry: String,
    meta: String,
    alo: Option<V3>,
    ahi: Option<V3>,
    lo: V3,
    hi: V3,
    ax: usize,
    sgn: i32,
    prof: Vec<Option<f64>>,
    counts: BTreeMap<u8, usize>,
    st: Stats,
    up: usize,
    down: usize,
    tris: Vec<Tri>, // rounded to 4 decimals (the Python's row 'tris')
    z: f64,         // z_lift (the model's, or measured for an ss_24 piece)
    donor: Option<&'static str>, // 2026-12-14: the prop whose drawable vise-vfs replaces with this one (ss_24)
}

/// One model's row: its drawable found, the bound decoded and measured.
fn model_row(game: &Game, archives: &[Archive], idx: &Drawables, i: usize, m: &Model) -> Result<Row> {
    let &(mid, _disp, _group, name, _kind, _mat, _why, z) = m;
    let entry = find_entry(idx, name).ok_or_else(|| anyhow!("{mid}: {name} NOT FOUND in the game archives (names list: VICERPF_NAMES or %LOCALAPPDATA%\\vicerpf\\names.txt)"))?;
    let b = read_entry(game, archives, &entry).ok_or_else(|| anyhow!("{mid}: cannot read {entry}"))?;
    let roots = zbn::find_embedded(&b, b.len()).map_err(|_| anyhow!("{mid}: {entry}: bound search failed"))?;
    let Some(&root) = roots.first() else { bail!("{mid}: {name} has no embedded bound: rejected (drawable only)") };
    let (mut children, mut counts) = (Vec::new(), BTreeMap::new());
    walk(&b, root, &None, &mut children, &mut counts).map_err(|_| anyhow!("{mid}: {entry}: bound not decoded"))?;
    let (meta, alo, ahi) = archetype(game, archives, &entry, name);
    measure(i, m, entry, meta, alo.zip(ahi), children, counts, &format!("root {root:#x}"), z)
}

/// A row from model-space collision children: built, measured, logged.
#[allow(clippy::too_many_arguments)]
fn measure(i: usize, m: &Model, entry: String, meta: String, arch: Option<(V3, V3)>, children: Vec<Child>, counts: BTreeMap<u8, usize>, src: &str, z: f64) -> Result<Row> {
    let &(mid, _disp, _group, name, kind, _mat, _why, _) = m;
    let nchildren = children.len();
    if children.iter().all(|c| c.tris.is_empty()) {
        bail!("{mid}: {entry}: bound has no triangles (unsupported bound)");
    }
    let (tris, st) = build(children)?;
    if tris.is_empty() {
        bail!("{mid}: {entry}: bound has no triangles (unsupported bound)");
    }
    let all = || tris.iter().flat_map(|t| t.iter());
    let lo = [0, 1, 2].map(|k| py_min_of(all().map(|v| v[k])));
    let hi = [0, 1, 2].map(|k| py_max_of(all().map(|v| v[k])));
    let (alo, ahi) = (arch.map(|a| a.0), arch.map(|a| a.1));
    let (ax, sgn, acc) = forward_axis(&tris, kind, lo, hi);
    let prof = top_profile(&tris, lo, hi, ax, sgn);
    let key = vicerpf_core::hash::name64(name);
    let up = tris.iter().filter(|t| norm(tri_n(t))[2] > 0.65).count();
    let down = tris.iter().filter(|t| norm(tri_n(t))[2] < -0.65).count();
    println!("{mid:<10} {name:<42} 0x{key:016X} {entry:<60}");
    println!("    bound: {src}, child types {counts:?} -> {nchildren} children, {} triangles ({up} up-facing, {down} down-facing)", tris.len());
    println!("    bbox {lo:.3?}..{hi:.3?}; archetype {alo:.3?}..{ahi:.3?} ({meta})");
    println!("    forward {}{} ({:.2}, {:.2}); top along forward: {prof:?}", if sgn > 0 { '+' } else { '-' }, ['x', 'y'][ax], acc[0], acc[1]);
    let tris = tris.iter().map(|t| t.map(|v| v.map(|c| py_round_n(c, 4)))).collect();
    Ok(Row { i, key, entry, meta, alo, ahi, lo, hi, ax, sgn, prof, counts, st, up, down, tris, z, donor: None })
}

// ---- 2026-12-14: the ss_24 skate park's own pieces (code/brain/world/skate/notes/2026-12-14-map-piece-copy.md) ----
/// The park's collision (ss_24_*.zbn, world space; the hi@ tiles hold only part of each piece), its piece placements (ss_24_hd* ymaps) and archetype records
/// (ss_metadata.rpf ss_24_strm*), read once.
struct Park {
    children: Vec<Child>,
    counts: BTreeMap<u8, usize>,
    files: Vec<String>,
    ents: HashMap<&'static str, Vec<(V3, [f64; 4], String)>>,
    strm: Vec<(String, Vec<u8>)>,
}

fn park_load(game: &Game, archives: &[Archive]) -> Result<Park> {
    let meta_rpf = format!("{}/ss_metadata.rpf", parkrails::SUBURBS);
    let ma = archives.iter().find(|a| a.label == meta_rpf).ok_or_else(|| anyhow!("{meta_rpf} not in the game dump"))?;
    let mut meta = BTreeMap::new();
    for e in &ma.entries {
        let n = game.name(e);
        if glob("ss_24_*", &n) {
            meta.insert(n, ma.read(&game.exe, e)?);
        }
    }
    let names: Vec<&'static str> = SS24.iter().map(|m| m.3).collect();
    let ents = parkrails::find_entities(&meta, &names);
    let strm = meta.iter().filter(|(n, _)| n.starts_with("ss_24_strm")).map(|(n, d)| (format!("{meta_rpf}/{n}"), d.clone())).collect();
    let (mut children, mut counts, mut files) = (Vec::new(), BTreeMap::new(), Vec::new());
    for a in archives {
        for e in &a.entries {
            let n = game.name(e);
            if !glob("ss_24_*.zbn", &n) {
                continue;
            }
            let Ok(b) = a.read(&game.exe, e) else {
                println!("  ss_24: cannot read {}/{n}", a.label);
                continue;
            };
            let (mut c, mut k) = (Vec::new(), BTreeMap::new());
            if walk(&b, 0, &None, &mut c, &mut k).is_err() {
                println!("  ss_24: {}/{n}: bound not decoded (left out)", a.label);
                continue;
            }
            k.into_iter().for_each(|(t, v)| *counts.entry(t).or_default() += v);
            children.extend(c);
            files.push(n);
        }
    }
    if children.is_empty() {
        bail!("no ss_24_*.zbn collision decoded");
    }
    println!("ss_24 park: {} collision children from {} ss_24 .zbn ({files:?}); placements found for {} of {} pieces", children.len(), files.len(), ents.len(), SS24.len());
    Ok(Park { children, counts, files, ents, strm })
}

/// The park collision inside a piece's archetype box (+ `CUT_PAD`), in its local frame. Mesh (BVH) triangles are cut
/// one by one; a convex hull, box or tube is kept whole or left out (a part of one would lose its shape).
const CUT_PAD: f64 = 0.10;
fn cut(children: &[Child], pos: V3, q: [f64; 4], lo: V3, hi: V3) -> Vec<Child> {
    // the ymap quaternion turns world into local (parkrails places local -> world with its conjugate)
    let loc = |v: V3| parkrails::qrot(q, sub(v, pos));
    let inside = |t: &Tri| t.iter().all(|v| (0..3).all(|k| lo[k] - CUT_PAD <= v[k] && v[k] <= hi[k] + CUT_PAD));
    let mut out = Vec::new();
    for c in children {
        let tris: Vec<Tri> = c.tris.iter().map(|t| t.map(loc)).collect();
        let tris: Vec<Tri> = if c.kind == Kind::Bvh {
            tris.into_iter().filter(inside).collect()
        } else if tris.iter().all(inside) {
            tris
        } else {
            continue;
        };
        if !tris.is_empty() {
            out.push(Child { kind: c.kind, tris, prims: c.prims.map(|(a, b, r, cap)| (loc(a), loc(b), r, cap)) });
        }
    }
    out
}

/// One ss_24 piece's row: placement, archetype box, the cut collision; z_lift = how far its collision reaches below
/// the origin (the piece sits on the probed ground).
#[allow(clippy::too_many_arguments)]
fn park_row(park: &Park, game: &Game, archives: &[Archive], idx: &Drawables, gen: &Path, i: usize, m: &Model, donor: &'static str) -> Result<Row> {
    let &(mid, _, _, name, ..) = m;
    let entry = find_entry(idx, name).ok_or_else(|| anyhow!("{mid}: {name}: no drawable in the game archives"))?;
    let (virt, size) = archives
        .iter()
        .find(|a| entry.rsplit_once('/').is_some_and(|(arch, _)| a.label == arch))
        .and_then(|a| a.entries.iter().find(|e| e.name == vicerpf_core::hash::name64(name)))
        .map(|e| (e.virt as usize, e.size as usize))
        .ok_or_else(|| anyhow!("{mid}: {entry}: no archive entry"))?;
    let body = read_entry(game, archives, &entry).ok_or_else(|| anyhow!("{mid}: cannot read {entry}"))?;
    let file = rsc8(body, virt, size).with_context(|| format!("{mid}: {entry}"))?;
    let place = park.ents.get(name).and_then(|l| l.first()).ok_or_else(|| anyhow!("{mid}: {name}: no placement in the ss_24_hd ymaps"))?;
    let (meta, (lo, hi)) = park.strm.iter().find_map(|(p, d)| arch_box(d, name).map(|b| (p.clone(), b))).ok_or_else(|| anyhow!("{mid}: {name}: no archetype record in ss_24_strm"))?;
    let children = cut(&park.children, place.0, place.1, lo, hi);
    let src = format!("cut from {} ss_24 .zbn at the placement ({:.3?}, quat {:.4?}, {}; {} placement(s))", park.files.len(), place.0, place.1, place.2, park.ents[name].len());
    let mut r = measure(i, m, entry, meta, Some((lo, hi)), children, park.counts.clone(), &src, 0.0)?;
    r.z = py_round_n(-r.lo[2], 3);
    r.key = vicerpf_core::hash::name64(donor);
    r.donor = Some(donor);
    let out = gen.join(DONOR_DIR).join(format!("{donor}.zdr"));
    std::fs::create_dir_all(out.parent().unwrap())?;
    std::fs::write(&out, &file).with_context(|| format!("writing {}", out.display()))?;
    println!("    z_lift {:.3}; donor {donor} (0x{:016X}): {} ({} bytes)", r.z, r.key, out.display(), file.len());
    Ok(r)
}

/// A drawable entry as a vise-vfs loose stream file: the 16-byte RSC8 header the archive would synthesise
/// (gen_skateboard_zdr.py rsc8) + the decoded virtual and physical blocks. The TOC words are the block sizes with
/// version nibbles 0xB / 0x1: every ss_24 .zdr row and the board's carry those [static: ss_merged.rpf toc,
/// 2026-12-14-ss24-palette/ss24_rsc_flags.txt].
fn rsc8(mut body: Vec<u8>, virt: usize, size: usize) -> Result<Vec<u8>> {
    if body.len() == size + 16 && body[..16].iter().all(|&x| x == 0) {
        body.drain(..16); // archive form: 16 zero lead bytes (zdr.rs)
    }
    let phys = body.len().checked_sub(virt).context("entry shorter than its virtual block")?;
    if virt % 16 != 0 || phys % 16 != 0 || virt == 0 {
        bail!("block sizes {virt} / {phys} are not 16-byte multiples: not a stored drawable resource");
    }
    let (vf, pf) = (virt as u32 | 0xB, phys as u32 | 0x1);
    let mut f = Vec::with_capacity(16 + body.len());
    f.extend_from_slice(b"RSC8");
    f.extend_from_slice(&(0x1F00 | (vf & 0xF) << 4 | (pf & 0xF)).to_le_bytes());
    f.extend_from_slice(&vf.to_le_bytes());
    f.extend_from_slice(&pf.to_le_bytes());
    f.extend_from_slice(&body);
    Ok(f)
}

pub fn run(game: &Game, gen: &Path, bin: &Path, prog: &Progress) -> Result<()> {
    let t0 = std::time::Instant::now();
    println!("vise-skate-gen ramp-models {}", pyjson::now());
    // world-label park picks (2026-12-11): appended after CURATED; a pick that fails is skipped, never fatal
    let labels = bin.join("scripts").join(".data").join("world_labels.json");
    let taken: Vec<&str> = CURATED.iter().chain(SS24.iter()).map(|c| c.3).collect();
    let (picks, skipped) = match std::fs::read_to_string(&labels) {
        Ok(l) => read_picks(&l, &std::fs::read_to_string(bin.join("plugins/skate/cache/bounds/names.tsv")).unwrap_or_default(), &taken),
        Err(_) => (Vec::new(), Vec::new()),
    };
    println!("park picks: {} from {} ({} skipped)", picks.len(), labels.display(), skipped.len());
    skipped.iter().for_each(|s| println!("  pick skipped: {s}"));
    let mut models: Vec<Model> = CURATED.to_vec();
    models.extend(SS24);
    models.extend(picks.iter().map(|p| (p.name.as_str(), p.display.as_str(), p.group.as_str(), p.name.as_str(), p.kind, p.mat, p.why.as_str(), 0.0)));
    prog.report(0.0, "opening the archives");
    let archives = game.archives(&[])?;
    let idx = drawables(game, &archives);
    let mut rows = Vec::new();
    // a donor reassigned since the last run must not leave its old override behind (install.ps1 copies the folder)
    let _ = std::fs::remove_dir_all(gen.join(DONOR_DIR));
    let park = park_load(game, &archives).map_err(|e| println!("  ss_24 pieces skipped: {e}")).ok();
    let is_park = |i: usize| (CURATED.len()..CURATED.len() + SS24.len()).contains(&i);
    for (i, m) in models.iter().enumerate() {
        prog.report_n(i, models.len(), 5.0, 95.0, &format!("{} ({} / {})", m.0, i + 1, models.len()));
        // the plugin rejects the whole file past these (src/skate_data.hpp kMaxModels / kMaxPerCategory)
        if i >= CURATED.len() && (rows.len() >= MAX_MODELS || rows.iter().filter(|r: &&Row| models[r.i].2 == m.2).count() >= MAX_PER_CATEGORY) {
            println!("  pick skipped: {}: the {} section is full ({MAX_PER_CATEGORY} per section, {MAX_MODELS} in all)", m.0, m.2);
            continue;
        }
        let row = match (&park, is_park(i)) {
            (Some(p), true) => park_row(p, game, &archives, &idx, gen, i, m, SS24_DONOR[i - CURATED.len()]),
            (None, true) => continue,
            _ => model_row(game, &archives, &idx, i, m),
        };
        match row {
            Ok(r) => {
                if i >= CURATED.len() {
                    println!("  pick added: {} -> {}", m.3, m.2);
                }
                rows.push(r)
            }
            Err(e) if i >= CURATED.len() => println!("  pick skipped: {e}"),
            Err(e) => return Err(e),
        }
    }

    // ramp_models.bin (layout: the Python docstring)
    let mut w = Writer::default();
    w.u32(CATEGORIES.len() as u32);
    for (cid, cd) in CATEGORIES {
        w.str(cid);
        w.str(cd);
    }
    w.u32(rows.iter().map(|r| r.tris.len()).sum::<usize>() as u32);
    for r in &rows {
        r.tris.iter().flatten().flatten().for_each(|&c| f4(&mut w, c));
    }
    let mut first = 0u32;
    for r in &rows {
        let (mid, disp, group, name, kind, mat, _, _) = models[r.i];
        for x in [mid, disp, group, r.donor.unwrap_or(name)] {
            w.str(x);
        }
        w.u64(r.key);
        w.u8(match kind {
            "ramp" => 0,
            "ledge" => 1,
            _ => 2,
        });
        w.u8(mat);
        w.u8(r.ax as u8);
        w.i8(r.sgn as i8);
        for v in [r.lo, r.hi, r.alo.unwrap_or(r.lo), r.ahi.unwrap_or(r.hi)] {
            v.iter().for_each(|&x| f4(&mut w, x));
        }
        w.u32(first);
        w.u32(r.tris.len() as u32);
        w.u8(CATEGORIES.iter().position(|c| c.0 == group).context("category")? as u8);
        f4(&mut w, r.z);
        first += r.tris.len() as u32;
    }
    let data = gen.join("data");
    let bin = data.join("ramp_models.bin");
    println!("bin: {} ({} bytes)", bin.display(), write_file(&bin, b"SKRM", rows.len() as u32, &w.b)?);

    // ramp_models.json
    let int = |x: usize| J::Int(x as i128);
    let accepted = rows
        .iter()
        .map(|r| {
            let (mid, disp, group, name, kind, mat, why, _) = models[r.i];
            let st = &r.st;
            J::O(vec![
                ("id".into(), s(mid)),
                ("display".into(), s(disp)),
                ("group".into(), s(group)),
                ("name".into(), s(r.donor.unwrap_or(name))),
                ("drawable".into(), s(name)),
                ("kind".into(), s(kind)),
                ("material".into(), J::Int(mat as i128)),
                ("why".into(), s(why)),
                ("z_lift".into(), J::F(r.z)),
                ("key".into(), J::Int(r.key as i128)),
                ("key_hex".into(), J::S(format!("0x{:016X}", r.key))),
                ("entry".into(), s(&r.entry)),
                ("metadata".into(), s(&r.meta)),
                ("arch_lo".into(), opt(r.alo, |v| fl(&v))),
                ("arch_hi".into(), opt(r.ahi, |v| fl(&v))),
                ("lo".into(), fl(&r.lo)),
                ("hi".into(), fl(&r.hi)),
                ("fwd_axis".into(), int(r.ax)),
                ("fwd_sign".into(), J::Int(r.sgn as i128)),
                ("top_profile".into(), J::L(r.prof.iter().map(|p| opt(*p, J::F)).collect())),
                ("child_types".into(), J::O(r.counts.iter().map(|(k, v)| (k.to_string(), int(*v))).collect())),
                (
                    "stats".into(),
                    J::O(vec![
                        ("convex_flipped".into(), J::Int(st.convex_flipped)),
                        ("bvh_up".into(), J::Int(st.bvh_up)),
                        ("bvh_down".into(), J::Int(st.bvh_down)),
                        ("bvh_kept".into(), J::Int(st.bvh_kept)),
                        ("bars_boxed".into(), J::Int(st.bars_boxed)),
                    ]),
                ),
                ("up_facing".into(), int(r.up)),
                ("down_facing".into(), int(r.down)),
                ("triangles".into(), int(r.tris.len())),
            ])
        })
        .collect();
    let js = J::O(vec![
        ("generated".into(), J::S(pyjson::now())),
        ("tool".into(), s("tools/gen/gen_skate_ramp_models.py")),
        ("note".into(), s("game-derived (GTA VI 1.0.2.1): names, keys, boxes, collision triangle counts")),
        ("accepted".into(), J::L(accepted)),
        (
            "categories".into(),
            J::L(CATEGORIES
                .iter()
                .map(|&(c, d)| {
                    let ids = rows.iter().filter(|r| models[r.i].2 == c).map(|r| s(models[r.i].0)).collect();
                    J::O(vec![("id".into(), s(c)), ("display".into(), s(d)), ("models".into(), J::L(ids))])
                })
                .collect()),
        ),
        ("rejected".into(), J::L(REJECTED.iter().map(|&(n, w)| J::O(vec![("name".into(), s(n)), ("why".into(), s(w))])).collect())),
    ]);
    let jpath = data.join("ramp_models.json");
    std::fs::write(&jpath, pyjson::dump(&js, 1))?;
    println!("json: {}", jpath.display());
    println!("done: {} models, {:.1} s", rows.len(), t0.elapsed().as_secs_f64());
    prog.report(100.0, "ramp models done");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_map_key_name_category() {
        let labels = r#"{"labels":[
            {"id":1,"desc":"Drawbridge","etype":3,"kind":"entity","model":"0xA7E81B74961AC92E","park":"rails"},
            {"id":2,"desc":"","etype":3,"model":"0x0000B9523A38520D","park":"ledges"},
            {"id":3,"desc":"no park","etype":3,"model":"0x0000B9523A38520D"},
            {"id":4,"desc":"static","kind":"static","park":"ramps"},
            {"id":5,"desc":"unknown key","etype":3,"model":"0x1","park":"ramps"},
            {"id":6,"desc":"dup","etype":3,"model":"0x0000B9523A38520D","park":"misc"},
            {"id":7,"desc":"curated","etype":3,"model":"0x2","park":"misc"},
            {"id":8,"desc":"bad cat","etype":3,"model":"0x2","park":"nope"}],"next_id":9}"#;
        let names = "# key64\tname\nA7E81B74961AC92E\tbridge_a\n0000B9523A38520D\tprop_am_rub_litter_33a\n0000000000000002\tprop_am_bench_22a\n";
        let (p, skipped) = read_picks(labels, names, &["prop_am_bench_22a"]);
        assert_eq!(p.len(), 2);
        assert_eq!((p[0].name.as_str(), p[0].display.as_str(), p[0].group.as_str(), p[0].kind, p[0].mat), ("bridge_a", "Drawbridge", "rails", "rail", 55));
        assert_eq!((p[1].name.as_str(), p[1].display.as_str(), p[1].kind, p[1].mat), ("prop_am_rub_litter_33a", "prop_am_rub_litter_33a", "ledge", 1));
        assert_eq!(skipped.len(), 5, "{skipped:?}"); // static, unknown key, dup, curated, bad category
    }

    #[test]
    fn rsc8_header_matches_the_board_toc_words() {
        // the board drawable's TOC words are 0x7A5B / 0xD841 for blocks of 0x7A50 / 0xD840 bytes (gen_skateboard_zdr.py)
        let f = rsc8(vec![7u8; 0x7A50 + 0xD840], 0x7A50, 0x7A50 + 0xD840).unwrap();
        let w = |o: usize| u32::from_le_bytes(f[o..o + 4].try_into().unwrap());
        assert_eq!((&f[..4], w(4), w(8), w(12), f.len()), (&b"RSC8"[..], 0x1FB1, 0x7A5B, 0xD841, 16 + 0x7A50 + 0xD840));
        let lead = [vec![0u8; 16], vec![7u8; 0x20]].concat();
        assert_eq!(rsc8(lead, 0x10, 0x20).unwrap().len(), 16 + 0x20, "16 zero lead bytes are dropped");
        assert!(rsc8(vec![7u8; 0x18], 0x10, 0x18).is_err(), "a physical block of 8 bytes is not a resource");
    }

    #[test]
    fn cut_keeps_whole_tris_in_the_local_box() {
        let t = |a: V3| -> Tri { [a, add(a, [0.5, 0.0, 0.0]), add(a, [0.0, 0.5, 0.0])] };
        let pos = [100.0, 200.0, 2.0];
        let bvh = Child { kind: Kind::Bvh, tris: vec![t([100.0, 200.0, 2.0]), t([100.8, 200.0, 2.0]), t([90.0, 200.0, 2.0])], prims: None };
        let straddle = Child { kind: Kind::Box, tris: vec![t([100.0, 200.0, 2.0]), t([101.0, 200.0, 2.0])], prims: None };
        let (lo, hi) = ([-1.0, -1.0, -1.0], [1.0, 1.0, 1.0]);
        let out = cut(&[bvh, straddle], pos, [0.0, 0.0, 0.0, 1.0], lo, hi);
        assert_eq!(out.len(), 1, "the box child crossing the edge is left out whole");
        assert_eq!(out[0].tris.len(), 1, "the BVH triangle reaching x 1.3 and the far one are cut");
        assert_eq!(out[0].tris[0][0], [0.0, 0.0, 0.0]);
        // ymap quaternion of a +90 deg yaw placement (world = qrot(conj q, local)): world +y -> local +x
        let h = std::f64::consts::FRAC_1_SQRT_2;
        let q = [0.0, 0.0, -h, h];
        let one = Child { kind: Kind::Bvh, tris: vec![t([100.0, 200.5, 2.0])], prims: None };
        let back = parkrails::qrot(parkrails::qconj(q), [0.5, 0.0, 0.0]);
        assert!((back[1] - 0.5).abs() < 1e-9 && back[0].abs() < 1e-9);
        let out = cut(&[one], pos, q, lo, hi);
        let v = out[0].tris[0][0];
        assert!((v[0] - 0.5).abs() < 1e-9 && v[1].abs() < 1e-9, "{v:?}");
    }
}
