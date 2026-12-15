use super::*;
use crate::math::Basis3;
use crate::physics::drive_frames::RetailAffineTransform;
use query_metadata::{QueryMesh, QueryPool};

fn material() -> RetailContactMaterial {
    RetailContactMaterial {
        static_friction: 0.7,
        dynamic_friction: 0.4,
        restitution: 0.2,
    }
}
fn face(x: f32, tag: u32, fatness: f32) -> WorldTriangle {
    WorldTriangle::from_vertices(
        [
            Vector3::new(x - 2., 0., -2.),
            Vector3::new(x - 2., 0., 2.),
            Vector3::new(x + 2., 0., -2.),
        ],
        material(),
        tag,
        0xe0,
        [1.; 3],
        fatness,
    )
    .unwrap()
}
fn annotated(triangles: Vec<WorldTriangle>) -> BoardWorld {
    let meshes = triangles
        .iter()
        .enumerate()
        .map(|(i, t)| QueryMesh {
            triangle_range: i..i + 1,
            local_to_world: RetailAffineTransform::IDENTITY,
            world_to_local: RetailAffineTransform::IDENTITY,
            local_bounds: Bounds::from_points(t.triangle.vertices).unwrap(),
            matching_group: -1,
            rejection_flags: 0x2000,
            geometry: 5000 + i as u32,
            pool: QueryPool::Ground,
        })
        .collect();
    let packed_surfaces = vec![17; triangles.len()];
    BoardWorld::with_query_metadata(
        triangles,
        QueryMetadata {
            packed_surfaces,
            meshes,
            static_edges: vec![],
            island_flags: 0,
        },
    )
    .unwrap()
}
fn tiled() -> Vec<WorldTriangle> {
    (0..1024)
        .map(|i| face(((i * 37) % 1024) as f32 * 10., i, 0.))
        .collect()
}

#[test]
fn zip_hierarchy_matches_inclusive_linear_mesh_scan_and_source_order() {
    let world = annotated(tiled());
    let meshes = &world.query_metadata().unwrap().meshes;
    let index = query_index::QueryIndex::new(meshes);
    for x in [-100., -2., 0., 2., 8., 10., 155., 10230., 10300.] {
        for radius in [0., 2., 31., 20000.] {
            let bounds = Bounds::from_points([Vector3::new(x, 0., 0.)])
                .unwrap()
                .expanded(radius);
            let expected: Vec<_> = meshes
                .iter()
                .enumerate()
                .filter(|(_, m)| m.local_bounds.overlaps(bounds))
                .map(|(i, _)| i)
                .collect();
            assert_eq!(index.query(bounds, meshes), expected);
        }
    }
}

#[test]
fn line_candidates_prune_distant_clusters_and_keep_canonical_indices() {
    let world = annotated(tiled());
    let start = Vector3::new(-1., 1., -1.);
    let end = Vector3::new(-1., -1., -1.);
    let indices: Vec<_> = world
        .line_candidates(start, end, 0.)
        .map(|(i, _)| i)
        .collect();
    assert_eq!(indices, vec![0]);
    assert_eq!(world.query_metadata().unwrap().meshes[0].geometry, 5000);
    assert_eq!(
        world.query_metadata().unwrap().meshes[0].rejection_flags,
        0x2000
    );
    assert_eq!(world.query_metadata().unwrap().packed_surfaces[0], 17);
    assert_eq!(world.candidate_ranges(None), vec![0..1024]);
    let invalid = Bounds {
        min: Vector3::new(f32::NAN, 0., 0.),
        max: Vector3::ZERO,
    };
    assert_eq!(world.candidate_ranges(Some(invalid)), vec![0..1024]);
    let empty = annotated(vec![]);
    assert_eq!(empty.line_candidates(start, end, 0.).count(), 0);
}

#[test]
fn accelerated_lines_match_full_scan_with_fatness_and_equal_hits() {
    let mut triangles = tiled();
    triangles.insert(0, face(0., 9000, 0.1));
    triangles.insert(0, face(0., 9001, 0.1));
    let linear = BoardWorld::new(triangles.clone());
    let world = annotated(triangles);
    for x in [-100., -2.1, -1., 0., 2., 9., 509., 10229.] {
        for radius in [0., 0.03, 0.5] {
            let start = Vector3::new(x, 2., -1.);
            let end = Vector3::new(x, -2., -1.);
            assert_eq!(
                world.query_swept_line(start, end, radius),
                linear.query_swept_line(start, end, radius)
            );
        }
    }
    assert_eq!(
        world
            .query_thin_line(Vector3::new(-1., 2., -1.), Vector3::new(-1., -2., -1.))
            .unwrap()
            .unwrap()
            .tag,
        9001
    );
}

#[test]
fn thin_endpoint_and_barycentric_tolerances_survive_broadphase() {
    let triangles = vec![face(0., 7, 0.)];
    let linear = BoardWorld::new(triangles.clone());
    let world = annotated(triangles);
    for (start, end) in [
        (Vector3::new(-1., 1., -1.), Vector3::new(-1., 0.000005, -1.)),
        (
            Vector3::new(-1., -0.000005, -1.),
            Vector3::new(-1., -1., -1.),
        ),
        (
            Vector3::new(-2.00002, 1., -1.),
            Vector3::new(-2.00002, -1., -1.),
        ),
    ] {
        let expected = linear.query_thin_line(start, end).unwrap();
        assert!(
            expected.is_some(),
            "fixture must exercise the thin-leaf tolerance"
        );
        assert_eq!(world.query_thin_line(start, end).unwrap(), expected);
    }
}

#[test]
fn predictive_contacts_and_retention_match_full_scan_for_every_primitive() {
    let mut triangles = tiled();
    triangles.insert(0, face(0., 9000, 0.02));
    triangles.insert(0, face(0., 9001, 0.02));
    let mut linear = BoardWorld::new(triangles.clone());
    let mut world = annotated(triangles);
    let center = Vector3::new(-0.7, 0.25, -0.7);
    let primitives = [
        ContactPrimitive::Sphere(Sphere {
            center,
            radius: 0.2,
        }),
        ContactPrimitive::Capsule {
            center,
            axis: Vector3::new(1., 0., 0.),
            half_length: 0.3,
            radius: 0.2,
        },
        ContactPrimitive::RoundedBox {
            center,
            basis: Basis3 {
                columns: [[0.6, 0., 0.8], [0., 1., 0.], [-0.8, 0., 0.6]],
            },
            half_extents: Vector3::new(0.3, 0.2, 0.1),
            radius: 0.02,
        },
        ContactPrimitive::Triangle(triangle_from_volume(
            [
                Vector3::new(-1., 0.1, -1.),
                Vector3::new(-1., 0.1, 0.),
                Vector3::new(0., 0.1, -1.),
            ],
            0.03,
            [1.; 3],
            0xe0,
        )),
    ];
    let mut observed = false;
    for velocity in [-60., -1., 0., 1.] {
        let volumes: Vec<_> = primitives
            .iter()
            .enumerate()
            .map(|(i, &primitive)| BoardWorldVolume {
                body: CollisionBody::Attached(i),
                primitive,
                linear_velocity: Vector3::new(0., velocity, 0.),
                material: material(),
            })
            .collect();
        for (padding, maximum) in [(0., 0.), (0., 0.5), (0.2, 0.), (0.02, 0.5)] {
            let query = WorldContactSettings {
                volume_padding: padding,
                maximum_separating_distance: maximum,
                edge_cos_bend_normal_threshold: -1.,
                convexity_epsilon: 0.,
                is_object: false,
            };
            for capacity in [1, 3, 100] {
                for deferred_reduction in [false, true] {
                    let retention = ContactRetentionSettings {
                        capacity,
                        duplicate_distance_squared: 0.000001,
                        deferred_reduction,
                    };
                    let snapshot = |hits: &[BoardCollision]| {
                        hits.iter()
                            .map(|h| retention_record(h.body_a, h.contact))
                            .collect::<Vec<_>>()
                    };
                    let expected = snapshot(linear.query_primitives(&volumes, query, retention));
                    observed |= !expected.is_empty();
                    assert_eq!(
                        snapshot(world.query_primitives(&volumes, query, retention)),
                        expected
                    );
                    assert_eq!(world.dropped_contacts(), linear.dropped_contacts());
                }
            }
        }
    }
    assert!(observed);
}

// SkateV imported seams on sloped walkable faces (curb-bevel toes coplanar
// with a ramp, ramp plies). Skate space: Y up.
fn tri(points: [[f32; 3]; 3]) -> WorldTriangle {
    WorldTriangle::from_vertices(points.map(|p| Vector3::new(p[0], p[1], p[2])), material(), 0, 0xe0, [1.; 3], 0.).unwrap()
}
fn seam(triangles: &[WorldTriangle], source: usize, contact: [f32; 3], normal: [f32; 3]) -> bool {
    let bounds: Vec<Bounds> = triangles.iter().map(|t| Bounds::from_points(t.triangle.vertices).unwrap()).collect();
    let candidates: Vec<usize> = (0..triangles.len()).collect();
    let n = Vector3::new(normal[0], normal[1], normal[2]);
    let len = (n.x * n.x + n.y * n.y + n.z * n.z).sqrt();
    imported_internal_floor_edge(
        source,
        &triangles[source],
        Vector3::new(contact[0], contact[1], contact[2]),
        Vector3::new(n.x / len, n.y / len, n.z / len),
        &candidates,
        triangles,
        &bounds,
    )
}
/// A 15 degree ramp rising toward +x from its toe edge at x = 0 (height 0.1
/// at z = -1), its toe edge rising `lateral` metres along z, and optionally
/// its coplanar extension down to x = -0.37.
fn ramp_rising(extension: bool, lateral: f32) -> Vec<WorldTriangle> {
    let g = 15f32.to_radians().tan();
    let h = |x: f32, z: f32| 0.1 + g * x + lateral * (z + 1.) / 2.;
    let p = |x: f32, z: f32| [x, h(x, z), z];
    // Counterclockwise seen from +Y.
    let mut t = vec![tri([p(0., -1.), p(0., 1.), p(1., 1.)]), tri([p(0., -1.), p(1., 1.), p(1., -1.)])];
    if extension {
        t.push(tri([p(-0.37, -1.), p(-0.37, 1.), p(0., 1.)]));
        t.push(tri([p(-0.37, -1.), p(0., 1.), p(0., -1.)]));
    }
    t
}
fn ramp(extension: bool) -> Vec<WorldTriangle> {
    ramp_rising(extension, 0.)
}

#[test]
fn sloped_coplanar_seam_edge_contact_is_internal() {
    let world = ramp(true);
    // Edge contact on the ramp top's toe edge, normal nearly horizontal and
    // pointing back over the coplanar extension (the ghost that stopped the
    // owner's board at a garage kicker).
    assert!(seam(&world, 0, [0., 0.1, 0.2], [-0.66, -0.1, 0.0]));
    assert!(seam(&world, 0, [0., 0.1, 0.2], [-0.66, 0.2, 0.0]));
    // Without the extension the toe edge is a real lip.
    assert!(!seam(&ramp(false), 0, [0., 0.1, 0.2], [-0.66, -0.1, 0.0]));
    // A body under the ramp (normal pointing down) is never filtered.
    assert!(!seam(&world, 0, [0., 0.1, 0.2], [-0.1, -0.99, 0.0]));
}

#[test]
fn riser_buried_under_a_coplanar_toe_is_internal_but_a_wall_is_not() {
    // The toe edge rises 2.5 cm along the lip (not level), like the garage.
    let mut world = ramp_rising(true, 0.025);
    // The lip's riser below the toe edge, its top following the edge.
    let riser = world.len();
    world.push(tri([[0., 0.0, -1.], [0., 0.125, 1.], [0., 0.0, 1.]]));
    world.push(tri([[0., 0.0, -1.], [0., 0.1, -1.], [0., 0.125, 1.]]));
    // Contact at the low end of the riser's top edge: its far vertex is 2.5 cm
    // higher, but walkable faces cover it, so the riser is buried.
    assert!(seam(&world, riser + 1, [0., 0.1, -1.], [-1.0, 0.05, 0.0]));
    // Without the extension in front it is a real lip face.
    let mut bare = ramp_rising(false, 0.025);
    let r = bare.len();
    bare.push(tri([[0., 0.0, -1.], [0., 0.125, 1.], [0., 0.0, 1.]]));
    bare.push(tri([[0., 0.0, -1.], [0., 0.1, -1.], [0., 0.125, 1.]]));
    assert!(!seam(&bare, r + 1, [0., 0.1, -1.], [-1.0, 0.05, 0.0]));
    // A wall standing 30 cm above the contact with nothing walkable over it.
    let wall = world.len();
    world.push(tri([[2., 0.0, -1.], [2., 0.4, 1.], [2., 0.0, 1.]]));
    assert!(!seam(&world, wall, [2., 0.1, 0.], [-1.0, 0.05, 0.0]));
}

// SkateV near-coplanar gap rule. Skate space: Y up; the board travels +x.
fn floor(x0: f32, x1: f32, y: f32) -> [WorldTriangle; 2] {
    let p = |x: f32, z: f32| [x, y, z];
    [tri([p(x0, -1.), p(x0, 1.), p(x1, 1.)]), tri([p(x0, -1.), p(x1, 1.), p(x1, -1.)])]
}
/// A riser at `x` from `y0` up to `y1`, facing -x (toward the board).
fn riser_at(x: f32, y0: f32, y1: f32) -> [WorldTriangle; 2] {
    [tri([[x, y0, -1.], [x, y1, 1.], [x, y0, 1.]]), tri([[x, y0, -1.], [x, y1, -1.], [x, y1, 1.]])]
}
/// Floor at 0 before x = 0 and after x = `width`, a `depth` deep gap
/// between; returns the world and the far riser's first triangle.
fn gap(width: f32, depth: f32) -> (Vec<WorldTriangle>, usize) {
    let mut w: Vec<WorldTriangle> = Vec::new();
    w.extend(floor(-1., 0., 0.));
    w.extend(floor(0., width, -depth));
    w.extend(floor(width, width + 1., 0.));
    w.extend(riser_at(0., -depth, 0.));
    let far = w.len();
    w.extend(riser_at(width, -depth, 0.));
    (w, far)
}
fn gap_contact(triangles: &[WorldTriangle], source: usize, contact: [f32; 3], normal: [f32; 3]) -> bool {
    let bounds: Vec<Bounds> = triangles.iter().map(|t| Bounds::from_points(t.triangle.vertices).unwrap()).collect();
    let candidates: Vec<usize> = (0..triangles.len()).collect();
    let n = Vector3::new(normal[0], normal[1], normal[2]);
    let len = (n.x * n.x + n.y * n.y + n.z * n.z).sqrt();
    coplanar_gap_contact(
        &triangles[source],
        Vector3::new(contact[0], contact[1], contact[2]),
        Vector3::new(n.x / len, n.y / len, n.z / len),
        &candidates,
        triangles,
        &bounds,
    )
}

#[test]
fn narrow_crack_and_panel_gap_do_not_snag() {
    // A 5 cm wide, 4 cm deep crack and a 25 cm wide, 4.5 cm deep panel gap:
    // the riding surface continues in the same plane beyond both.
    for (width, depth) in [(0.05, 0.04), (0.25, 0.045)] {
        let (w, far) = gap(width, depth);
        assert!(gap_contact(&w, far, [width, -depth * 0.5, 0.], [-1., 0., 0.]), "{width} riser");
        // The far rim's own edge (the floor's edge, normal tilted up) too.
        let rim = 4;
        assert!(gap_contact(&w, rim, [width, 0., 0.2], [-0.9, 0.3, 0.]), "{width} rim");
        // A vertical push (wheel resting on the rim) is never dropped.
        assert!(!gap_contact(&w, rim, [width, 0., 0.2], [-0.2, 0.98, 0.]));
    }
}

#[test]
fn curbs_potholes_and_trenches_stay_obstacles() {
    // A 7.5 cm curb: road at 0, sidewalk at 0.075 beyond x = 0.
    let mut curb: Vec<WorldTriangle> = Vec::new();
    curb.extend(floor(-1., 0., 0.));
    curb.extend(floor(0., 1., 0.075));
    let r = curb.len();
    curb.extend(riser_at(0., 0., 0.075));
    assert!(!gap_contact(&curb, r, [0., 0.04, 0.], [-1., 0., 0.]));
    // A broad pothole wall (1 m wide, wider than the wheelbase).
    let (w, far) = gap(1.0, 0.05);
    assert!(!gap_contact(&w, far, [1.0, -0.025, 0.], [-1., 0., 0.]));
    // A narrow but deep trench (deeper than the board's clearance).
    let (w, far) = gap(0.2, 0.3);
    assert!(!gap_contact(&w, far, [0.2, -0.05, 0.], [-1., 0., 0.]));
}

// SkateV stacked-sheet rule (plywood piles).
fn sheet_lip(triangles: &[WorldTriangle], contact: [f32; 3], normal: [f32; 3]) -> bool {
    let bounds: Vec<Bounds> = triangles.iter().map(|t| Bounds::from_points(t.triangle.vertices).unwrap()).collect();
    let candidates: Vec<usize> = (0..triangles.len()).collect();
    let n = Vector3::new(normal[0], normal[1], normal[2]);
    let len = (n.x * n.x + n.y * n.y + n.z * n.z).sqrt();
    stacked_sheet_lip(
        Vector3::new(contact[0], contact[1], contact[2]),
        Vector3::new(n.x / len, n.y / len, n.z / len),
        &candidates,
        triangles,
        &bounds,
    )
}

#[test]
fn plank_lips_in_a_pile_are_passable_but_a_curb_is_not() {
    // A 4.7 cm sheet lying on a floor that continues underneath it.
    let mut pile: Vec<WorldTriangle> = Vec::new();
    pile.extend(floor(-1., 2., 0.));
    pile.extend(floor(0., 1., 0.047));
    pile.extend(riser_at(0., 0., 0.047));
    assert!(sheet_lip(&pile, [0., 0.02, 0.], [-1., 0., 0.]), "front edge of a sheet on the floor");
    // A lower sheet's edge tucked under an upper sheet the board rides: the
    // upper sheet (at 0.094) overhangs the contact on the board's side.
    let mut tucked = pile.clone();
    tucked.extend(floor(-0.5, 0.3, 0.094));
    assert!(sheet_lip(&tucked, [0., 0.047, 0.], [-1., 0., 0.]), "lip under an upper sheet");
    // A real 7.5 cm curb: the road ends at the curb face.
    let mut curb: Vec<WorldTriangle> = Vec::new();
    curb.extend(floor(-1., 0., 0.));
    curb.extend(floor(0., 1., 0.075));
    curb.extend(riser_at(0., 0., 0.075));
    assert!(!sheet_lip(&curb, [0., 0.04, 0.], [-1., 0., 0.]));
    // A step taller than the board's clearance, even on a continuing floor.
    let mut tall: Vec<WorldTriangle> = Vec::new();
    tall.extend(floor(-1., 2., 0.));
    tall.extend(floor(0., 1., 0.2));
    tall.extend(riser_at(0., 0., 0.2));
    assert!(!sheet_lip(&tall, [0., 0.1, 0.], [-1., 0., 0.]));
}

// SkateV wheel-scale steps.
fn wheel_step(triangles: &[WorldTriangle], body: CollisionBody, board: [f32; 3], contact: [f32; 3], normal: [f32; 3]) -> bool {
    let bounds: Vec<Bounds> = triangles.iter().map(|t| Bounds::from_points(t.triangle.vertices).unwrap()).collect();
    let candidates: Vec<usize> = (0..triangles.len()).collect();
    let n = Vector3::new(normal[0], normal[1], normal[2]);
    let len = (n.x * n.x + n.y * n.y + n.z * n.z).sqrt();
    wheel_scale_step(
        body,
        Vector3::new(board[0], board[1], board[2]),
        Vector3::new(contact[0], contact[1], contact[2]),
        Vector3::new(n.x / len, n.y / len, n.z / len),
        &candidates,
        triangles,
        &bounds,
    )
}
fn step_world(h: f32) -> Vec<WorldTriangle> {
    let mut w: Vec<WorldTriangle> = Vec::new();
    w.extend(floor(-1., 0., 0.));
    w.extend(floor(0., 1., h));
    w.extend(riser_at(0., 0., h));
    w
}

#[test]
fn wheels_roll_over_steps_below_their_axle_but_not_curbs() {
    let wheel = CollisionBody::Board(BodyId::RightFrontWheel);
    let r = RETAIL_WHEEL_RADIUS;
    // A wheel resting on the road (centre r up), touching the riser at its
    // equator: a 1.8 cm step (pagoda grass bed) and a 6 mm ramp-top lip pass.
    for h in [0.018f32, 0.006] {
        let w = step_world(h);
        assert!(wheel_step(&w, wheel, [-0.001, r, 0.], [0., h, 0.], [-0.9, -0.4, 0.]), "{h} edge below the axle");
    }
    // A 7.5 cm curb: its top is above the wheel centre.
    let w = step_world(0.075);
    assert!(!wheel_step(&w, wheel, [-0.001, r, 0.], [0., r, 0.], [-1., 0., 0.]));
    // Deck: a lip below its underside passes, a riser up to it does not.
    let deck = CollisionBody::Board(BodyId::Deck);
    let w = step_world(0.018);
    assert!(wheel_step(&w, deck, [-0.05, 0.088, 0.], [0., 0.018, 0.], [-1., 0.1, 0.]));
    let w = step_world(0.075);
    assert!(!wheel_step(&w, deck, [-0.05, 0.06, 0.], [0., 0.06, 0.], [-1., 0., 0.]));
    // Patch 0034: the contact may sit above the lip top (Skate's margins).
    let w = step_world(0.018);
    assert!(wheel_step(&w, deck, [-0.05, 0.088, 0.], [0., 0.06, 0.], [-1., 0.1, 0.]));
}

#[test]
fn deck_passes_over_faces_a_wheel_radius_below_it() {
    let deck = CollisionBody::Board(BodyId::Deck);
    let r = RETAIL_WHEEL_RADIUS;
    let bump = [Vector3::new(0., 0., 0.), Vector3::new(0., 0.02, 0.02), Vector3::new(0., 0., 1.)];
    let diagonal = Vector3::new(-0.68, 0.73, 0.);
    let rolling = Vector3::new(4.7, -0.1, 0.);
    // A 2 cm coping bump met at 43 degrees under a rolling deck.
    assert!(deck_clears_face(deck, Vector3::new(0., 0.02 + r, 0.), diagonal, rolling, &bump));
    // Not when the deck is down at the bump, lands steeply, or rests on it.
    assert!(!deck_clears_face(deck, Vector3::new(0., 0.02 + r * 0.5, 0.), diagonal, rolling, &bump));
    assert!(!deck_clears_face(deck, Vector3::new(0., 0.1, 0.), diagonal, Vector3::new(2., -5., 0.), &bump));
    assert!(!deck_clears_face(deck, Vector3::new(0., 0.1, 0.), Vector3::new(-0.3, 0.95, 0.), rolling, &bump));
    // Wheels and trucks are left to the wheel-scale step rule.
    assert!(!deck_clears_face(CollisionBody::Board(BodyId::FrontTruck), Vector3::new(0., 0.1, 0.), diagonal, rolling, &bump));
}

// SkateV 2026-12-11: camera / drop-probe lines use scene_line_candidates; a moving deck over open space must be in it.
#[test]
fn scene_line_candidates_include_moving_geometry_and_skip_far_ones() {
    let mut world = annotated(vec![face(40., 1, 0.)]);
    world.set_dynamic(vec![face(0., 2, 0.), face(20., 3, 0.)], vec![7, 8]);
    let hits: Vec<_> = world
        .scene_line_candidates(Vector3::new(-1., 3., -1.), Vector3::new(-1., -9., -1.), 0.1)
        .map(|(_, t)| t.tag)
        .collect();
    assert_eq!(hits, vec![2]);
}

// SkateV 2026-12-13: the dynamic segment is filtered by chunks of consecutive triangles (union bounds) before the
// per-triangle tests. Chunk size 1 is the old per-triangle filter: every query must give the same answer, in order.
#[test]
fn dynamic_chunks_match_the_per_triangle_filter() {
    // 300 scattered moving triangles in shuffled order (wide chunk unions), several near the queries
    let mut moving = Vec::new();
    let mut entities = Vec::new();
    for i in 0..300u32 {
        let k = (i * 97) % 300;
        let (x, z) = ((k % 20) as f32 * 1.5 - 15., (k / 20) as f32 * 1.5 - 11.);
        let y = ((k * 7) % 5) as f32 * 0.1;
        let mut t = WorldTriangle::from_vertices(
            [Vector3::new(x, y, z), Vector3::new(x, y + 0.05 * (k % 3) as f32, z + 1.2), Vector3::new(x + 1.2, y, z)],
            material(),
            k,
            0xe0,
            [1.; 3],
            0.,
        )
        .unwrap();
        t.tag = 100 + k;
        moving.push(t);
        entities.push(1 + k / 4);
    }
    let make = |chunk: usize| {
        let mut w = annotated(vec![face(60., 1, 0.)]);
        w.dynamic_chunk = chunk;
        w.set_dynamic(moving.clone(), entities.clone());
        w
    };
    let (mut one, mut many) = (make(1), make(8));
    let (mut lines, mut touched) = (0, 0);
    for i in 0..40 {
        let (x, z) = (i as f32 * 0.77 - 15., (i * 13 % 40) as f32 * 0.55 - 11.);
        let (a, b) = (Vector3::new(x, 2., z), Vector3::new(x + 0.3, -1., z + 0.2));
        for r in [0., 0.1] {
            let (p, q) = (one.query_swept_line(a, b, r).unwrap(), many.query_swept_line(a, b, r).unwrap());
            assert_eq!(p.map(|h| (h.geometry.fraction, h.tag)), q.map(|h| (h.geometry.fraction, h.tag)), "line {i} r {r}");
            lines += p.is_some() as usize;
            let c1: Vec<_> = one.scene_line_candidates(a, b, r).map(|(k, _)| k).collect();
            let c8: Vec<_> = many.scene_line_candidates(a, b, r).map(|(k, _)| k).collect();
            assert_eq!(c1, c8, "candidates {i}");
        }
        let volumes = [BoardWorldVolume {
            body: CollisionBody::Attached(0),
            primitive: ContactPrimitive::Sphere(Sphere { center: Vector3::new(x + 0.6, 0.15, z + 0.4), radius: 0.25 }),
            linear_velocity: Vector3::new(0., -1., 0.),
            material: material(),
        }];
        let query = WorldContactSettings {
            volume_padding: 0.02,
            maximum_separating_distance: 0.5,
            edge_cos_bend_normal_threshold: -1.,
            convexity_epsilon: 0.,
            is_object: false,
        };
        let retention = ContactRetentionSettings { capacity: 100, duplicate_distance_squared: 0.000001, deferred_reduction: false };
        let snap = |hits: &[BoardCollision]| hits.iter().map(|h| retention_record(h.body_a, h.contact)).collect::<Vec<_>>();
        let (s1, s8) = (snap(one.query_primitives(&volumes, query, retention)), snap(many.query_primitives(&volumes, query, retention)));
        assert_eq!(s1, s8, "contacts {i}");
        touched += !s1.is_empty() as usize;
        assert_eq!(one.dynamic_hits(), many.dynamic_hits(), "hits {i}");
    }
    assert!(lines > 5 && touched > 5, "{lines} {touched}");
}

// SkateV 2026-12-13: the seam filters get the walkable candidates near each contact instead of every candidate of the
// query's meshes. Every filter tests only walkable faces whose plan bounds hold a point within a wheelbase of the
// contact, so the answers must not change.
#[test]
fn seam_prefilter_matches_the_full_candidate_scan() {
    // a strip of floors, cracks, steps, sheets and risers along x, every 0.4 m
    let mut w: Vec<WorldTriangle> = Vec::new();
    for k in 0..30 {
        let x = k as f32 * 0.4;
        let y = match k % 5 { 0 => 0.0, 1 => -0.04, 2 => 0.015, 3 => 0.0, _ => 0.05 };
        w.extend(floor(x, x + 0.38, y));
        w.extend(riser_at(x + 0.38, y.min(0.0) - 0.05, y.max(0.0) + 0.02));
        if k % 4 == 0 {
            w.extend(floor(x + 0.1, x + 0.3, y + 0.012)); // a sheet on the floor
        }
    }
    // a long riser across z (corners 6 m from the contacts) standing 3 cm proud of a floor at wheel-centre height
    // (0.035), with walkable lips covering only its far corners: imported_internal_floor_edge's walkable_above probe
    // at the corners must still see the lips (a filter keyed on the contact alone would not), so the contact is a seam
    w.extend([
        tri([[12.2, 0.015, -6.], [12.2, 0.065, 6.], [12.2, 0.015, 6.]]),
        tri([[12.2, 0.015, -6.], [12.2, 0.065, -6.], [12.2, 0.065, 6.]]),
    ]);
    w.extend(floor(11.9, 12.5, 0.035)); // z -1..1
    w.push(tri([[12.0, 0.07, 5.5], [12.0, 0.07, 6.5], [12.5, 0.07, 6.5]]));
    w.push(tri([[12.0, 0.07, -6.5], [12.0, 0.07, -5.5], [12.5, 0.07, -6.5]]));
    let make = |prefilter: bool, seams: bool| {
        let mut b = BoardWorld::new(w.clone());
        b.seam_prefilter = prefilter;
        if seams {
            b.enable_imported_floor_seams();
        }
        b
    };
    let (mut full, mut pre, mut bare) = (make(false, true), make(true, true), make(true, false));
    let bodies = [
        CollisionBody::Board(BodyId::RightFrontWheel),
        CollisionBody::Board(BodyId::LeftBackWheel),
        CollisionBody::Board(BodyId::Deck),
    ];
    let query = WorldContactSettings {
        volume_padding: 0.02,
        maximum_separating_distance: 0.1,
        edge_cos_bend_normal_threshold: -1.,
        convexity_epsilon: 0.,
        is_object: false,
    };
    let retention = ContactRetentionSettings { capacity: 100, duplicate_distance_squared: 0.000001, deferred_reduction: false };
    let snap = |hits: &[BoardCollision]| hits.iter().map(|h| retention_record(h.body_a, h.contact)).collect::<Vec<_>>();
    let (mut contacts, mut filtered) = (0, 0);
    for i in 0..130 {
        let x = i as f32 * 0.1 - 0.4 * (i >= 120) as u8 as f32;
        let y = if i >= 120 { 0.035 } else { 0.025 + 0.01 * (i % 4) as f32 };
        let volumes: Vec<_> = bodies
            .iter()
            .enumerate()
            .map(|(j, &body)| BoardWorldVolume {
                body,
                primitive: ContactPrimitive::Sphere(Sphere {
                    center: Vector3::new(x + 0.02 * j as f32, y, -0.3 + 0.3 * j as f32),
                    radius: RETAIL_WHEEL_RADIUS,
                }),
                linear_velocity: Vector3::new(4.0, -0.5 * (i % 3) as f32, 0.),
                material: material(),
            })
            .collect();
        let a = snap(full.query_primitives(&volumes, query, retention));
        let b = snap(pre.query_primitives(&volumes, query, retention));
        assert_eq!(a, b, "volume set {i}");
        contacts += a.len();
        filtered += (snap(bare.query_primitives(&volumes, query, retention)).len() != a.len()) as usize;
    }
    assert!(contacts > 50 && filtered > 5, "{contacts} contacts, {filtered} sets filtered");
}

// SkateV 2026-12-13: seam_candidates must keep faces over the source triangle's far corners (walkable_above probes
// them), not only those near the contact.
#[test]
fn seam_candidates_cover_the_source_corners() {
    let mut w: Vec<WorldTriangle> = vec![
        tri([[12.2, 0.015, -6.], [12.2, 0.065, 6.], [12.2, 0.015, 6.]]),
        tri([[12.2, 0.015, -6.], [12.2, 0.065, -6.], [12.2, 0.065, 6.]]),
    ];
    w.extend(floor(11.9, 12.5, 0.035));
    w.push(tri([[12.0, 0.07, 5.5], [12.0, 0.07, 6.5], [12.5, 0.07, 6.5]]));
    w.push(tri([[12.0, 0.07, -6.5], [12.0, 0.07, -5.5], [12.5, 0.07, -6.5]]));
    let bounds: Vec<Bounds> = w.iter().map(|t| Bounds::from_points(t.triangle.vertices).unwrap()).collect();
    let all: Vec<usize> = (0..w.len()).collect();
    let walkable: Vec<usize> = all.iter().copied().filter(|&i| !(w[i].triangle.feature.normal.y < IMPORTED_SEAM_MIN_UP)).collect();
    let (contact, normal) = (Vector3::new(12.2, 0.035, 0.), Vector3::new(-1., 0., 0.));
    let mut near = Vec::new();
    for source in [0usize, 1] {
        seam_candidates(&walkable, contact, bounds[source], &bounds, &mut near);
        let full = imported_internal_floor_edge(source, &w[source], contact, normal, &all, &w, &bounds);
        let pre = imported_internal_floor_edge(source, &w[source], contact, normal, &near, &w, &bounds);
        assert!(full, "source {source}: the riser buried under the lips is a seam");
        assert_eq!(full, pre, "source {source}");
    }
}

// SkateV 2026-12-13 (user: props react while clearly not touched): the query makes contacts ahead of a fast volume
// (one frame of approach + padding) for the solver; only a touching contact counts as a dynamic hit.
#[test]
fn dynamic_hits_need_touching_contacts() {
    let tri = WorldTriangle::from_vertices(
        [Vector3::new(-1., 0., -1.), Vector3::new(-1., 0., 1.), Vector3::new(1., 0., -1.)],
        material(),
        0,
        0xe0,
        [1.; 3],
        0.,
    )
    .unwrap();
    let query = WorldContactSettings {
        volume_padding: 0.05,
        maximum_separating_distance: 0.5,
        edge_cos_bend_normal_threshold: -1.,
        convexity_epsilon: 0.,
        is_object: false,
    };
    let retention = ContactRetentionSettings { capacity: 100, duplicate_distance_squared: 0.000001, deferred_reduction: false };
    let at = |gap: f32, speed: f32| {
        let mut w = annotated(vec![face(60., 1, -5.)]);
        w.set_dynamic(vec![tri.clone()], vec![7]);
        let volumes = [BoardWorldVolume {
            body: CollisionBody::Attached(0),
            primitive: ContactPrimitive::Sphere(Sphere { center: Vector3::new(-0.3, 0.25 + gap, -0.3), radius: 0.25 }),
            linear_velocity: Vector3::new(0., -speed, 0.),
            material: material(),
        }];
        let contacts = w.query_primitives(&volumes, query, retention).len();
        (contacts, w.dynamic_hits().len())
    };
    let (c, h) = at(0.15, 12.0); // 15 cm away at 12 m/s: within the one-frame prediction (0.2 + 0.05 m)
    assert!(c > 0, "the solver still gets the predicted contact");
    assert_eq!(h, 0, "a predicted contact 15 cm away is not a hit");
    let (_, h) = at(0.005, 1.0);
    assert_eq!(h, 1, "a touching contact is a hit");
    let (_, h) = at(-0.02, 0.0);
    assert_eq!(h, 1, "an overlapping contact is a hit");
}

// SkateV 2026-12-13: a body part resting on a finely tessellated moving mesh (a prop) touched dozens of its
// triangles, each with its own points, and the solver slowed 5-25x. One volume's points on one entity and facing are
// cut to the retail 4-point manifold, near face contacts apart from the halo of edge points around; the deepest point
// survives on either side of the two-sided host triangles, and a body lying flat keeps support at both ends.
#[test]
fn dynamic_contacts_reduce_and_keep_support() {
    // a 2 x 2 m top of 20 x 20 quads (800 triangles, 10 cm), two-sided like the host's (0x1e1, -1 cosines), plus one
    // side face below its edge at x = 1
    let grid = |flip: bool| {
        let tri = |a: [f32; 3], b: [f32; 3], c: [f32; 3]| {
            let v = if flip { [a, c, b] } else { [a, b, c] };
            WorldTriangle::from_vertices(v.map(|p| Vector3::new(p[0], p[1], p[2])), material(), 0, 0x1e1, [-1.; 3], 0.).unwrap()
        };
        let (n, d) = (20, 0.1f32);
        let mut moving = Vec::new();
        for i in 0..n {
            for j in 0..n {
                let (x0, z0, x1, z1) = (-1. + i as f32 * d, -1. + j as f32 * d, -1. + (i + 1) as f32 * d, -1. + (j + 1) as f32 * d);
                moving.push(tri([x0, 0., z0], [x0, 0., z1], [x1, 0., z1]));
                moving.push(tri([x0, 0., z0], [x1, 0., z1], [x1, 0., z0]));
            }
        }
        moving.push(tri([1., 0., -1.], [1., -2., -1.], [1., -2., 1.]));
        moving.push(tri([1., 0., -1.], [1., -2., 1.], [1., 0., 1.]));
        let entities = vec![7; moving.len()];
        let mut w = annotated(vec![face(60., 1, -5.)]);
        w.set_dynamic(moving, entities);
        w
    };
    let query = WorldContactSettings {
        volume_padding: 0.05,
        maximum_separating_distance: 0.5,
        edge_cos_bend_normal_threshold: -1.,
        convexity_epsilon: 0.,
        is_object: false,
    };
    let retention = ContactRetentionSettings { capacity: u32::MAX, duplicate_distance_squared: -1.0, deferred_reduction: false };
    let volume = |primitive| BoardWorldVolume {
        body: CollisionBody::Attached(0),
        primitive,
        linear_velocity: Vector3::new(0., -1., 0.),
        material: material(),
    };
    let sphere = |c: [f32; 3]| volume(ContactPrimitive::Sphere(Sphere { center: Vector3::new(c[0], c[1], c[2]), radius: 0.12 }));
    // (gap along the normal, contact x) of each contact
    let gaps = |w: &mut BoardWorld, v: &[BoardWorldVolume]| -> Vec<(f32, f32)> {
        w.query_primitives(v, query, retention)
            .iter()
            .map(|c| {
                let (a, b, n) = (c.contact.position_on_a, c.contact.position_on_b, c.contact.normal);
                ((a.x - b.x) * n.x + (a.y - b.y) * n.y + (a.z - b.z) * n.z, b.x)
            })
            .collect()
    };
    for flip in [false, true] {
        let mut w = grid(flip);
        // a sphere 1 cm into the top (the volume behind the face when the winding is flipped)
        let g = gaps(&mut w, &[sphere([0.03, 0.11, 0.03])]);
        assert!(g.len() <= 8, "flip {flip}: {} contacts", g.len());
        let deepest = g.iter().map(|p| p.0).fold(f32::MAX, f32::min);
        assert!(deepest < -0.005, "flip {flip}: the penetrating contact survives, deepest {deepest}, {g:?}");
        assert_eq!(w.dynamic_hits().len(), 1);
        // a body part lying flat (a 0.8 m capsule, 1 cm in): both ends keep a penetrating support point
        let lying = volume(ContactPrimitive::Capsule {
            center: Vector3::new(0.03, 0.07, 0.03),
            axis: Vector3::new(1., 0., 0.),
            half_length: 0.4,
            radius: 0.08,
        });
        let g = gaps(&mut w, &[lying]);
        assert!(g.len() <= 8, "flip {flip}: {} contacts lying", g.len());
        let support: Vec<f32> = g.iter().filter(|p| p.0 <= 0.0).map(|p| p.1).collect();
        let (lo, hi) = support.iter().fold((f32::MAX, f32::MIN), |(l, h), &x| (l.min(x), h.max(x)));
        assert!(support.len() >= 2 && hi - lo > 0.5, "flip {flip}: support at both ends, got x {support:?} of {g:?}");
    }
    let mut w = grid(false);
    let edge = gaps(&mut w, &[sphere([1.05, -0.02, 0.0])]);
    assert!((2..=16).contains(&edge.len()), "over the edge: a manifold per facing (top, side), got {}", edge.len());
    let two = gaps(&mut w, &[sphere([-0.5, 0.11, 0.0]), sphere([0.5, 0.11, 0.0])]);
    assert!((2..=16).contains(&two.len()), "two volumes, got {}", two.len());
}

// SkateV 2026-12-13: host triangles are two-sided; a fast volume closing on a face from behind (a mirrored prop, the
// underside of a thin roof) must get the same one-frame predictive contacts as one closing from the front, or it
// passes through in one step. One-sided static faces keep the retail behaviour.
#[test]
fn dynamic_back_faces_predict_like_front_faces() {
    let query = WorldContactSettings {
        volume_padding: 0.05,
        maximum_separating_distance: 0.5,
        edge_cos_bend_normal_threshold: -1.,
        convexity_epsilon: 0.,
        is_object: false,
    };
    let retention = ContactRetentionSettings { capacity: u32::MAX, duplicate_distance_squared: -1.0, deferred_reduction: false };
    // a 2 x 2 m face at y = 0, normal +y (front) or -y (flipped winding), as one moving entity
    let run = |flip: bool, from_above: bool, speed: f32| {
        let q = |a: [f32; 3], b: [f32; 3], c: [f32; 3]| {
            let v = if flip { [a, c, b] } else { [a, b, c] };
            WorldTriangle::from_vertices(v.map(|p| Vector3::new(p[0], p[1], p[2])), material(), 0, 0x1e1, [-1.; 3], 0.).unwrap()
        };
        let mut w = annotated(vec![face(60., 1, -5.)]);
        w.set_dynamic(
            vec![q([-1., 0., -1.], [-1., 0., 1.], [1., 0., 1.]), q([-1., 0., -1.], [1., 0., 1.], [1., 0., -1.])],
            vec![7, 7],
        );
        // a 0.1 m sphere 0.15 m from the face, closing at `speed` (12 m/s: 0.2 m in one 60 Hz frame)
        let (y, vy) = if from_above { (0.25, -speed) } else { (-0.25, speed) };
        let volumes = [BoardWorldVolume {
            body: CollisionBody::Attached(0),
            primitive: ContactPrimitive::Sphere(Sphere { center: Vector3::new(0.1, y, 0.1), radius: 0.1 }),
            linear_velocity: Vector3::new(0., vy, 0.),
            material: material(),
        }];
        w.query_primitives(&volumes, query, retention).len()
    };
    let front = run(false, true, 12.0);
    assert!(front > 0, "closing on the front face fast: predicted contacts");
    assert_eq!(run(true, true, 12.0), front, "the same face wound the other way (the volume behind it)");
    assert_eq!(run(false, false, 12.0), front, "closing on the face from below");
    // moving away from the face is no approach on either side
    assert_eq!(run(false, true, -12.0), 0);
    assert_eq!(run(true, true, -12.0), 0);
}
