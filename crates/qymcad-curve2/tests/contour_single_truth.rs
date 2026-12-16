//! A contour has one truth: its exact edges. Canonical, a closed contour runs counter-clockwise whatever it came in as,
//! its area kept; its points are laid from its edges, a circle of two half arcs laid inside the exact area within half
//! a percent and starting at the start of the first edge; canonical twice is canonical once; an outer loop and a hole
//! made canonical whatever their windings leave a material of 8 400 mm^2 for 100 x 100 less 40 x 40; a spline edge
//! measures its exact area, in one span or in many, and any cubic Bezier the area its own points integrate to.
//!
//! A contour of the released program kept its points beside its edges and the probe
//! `polyline_is_rebuilt_from_exact_edges` broke them on purpose; a `Contour` here keeps no points (`Contour::points`
//! lays them), so that case has no input to give and is held by the type.

use core::f64::consts::PI;

use proptest::prelude::*;
use qymcad_curve2::{Arc2, BSpline, Contour, CubicBezier, Curve, Segment2, Sweep, TaggedEdge, Winding};
use qymcad_math::{Angle, Length, Point2};

#[macro_use]
#[expect(dead_code, reason = "each probe of the curves takes what it needs of the shared kit")]
#[path = "common/kit.rs"]
mod kit;

/// The way a rectangle is given.
#[derive(Clone, Copy, Debug)]
enum Way {
    CounterClockwise,
    Clockwise,
}

/// The rectangle `w` by `h` from the origin, its sides run the way asked.
struct Rect {
    w: f64,
    h: f64,
    way: Way,
}

fn rect(r: &Rect) -> Contour<u32> {
    let ccw = [p!(0.0, 0.0), p!(r.w, 0.0), p!(r.w, r.h), p!(0.0, r.h)];
    let corners = match r.way {
        Way::CounterClockwise => ccw,
        Way::Clockwise => [ccw[3], ccw[2], ccw[1], ccw[0]],
    };
    let side = |k: usize| Curve::Line(Segment2 { from: corners[k], to: corners[(k + 1) % 4] });
    let edges = (0..4_u32).zip(0..4_usize).map(|(tag, k)| TaggedEdge { curve: side(k), tag }).collect();
    Contour::new(edges).expect("a rectangle")
}

/// The circle of radius 10 about the origin as two half arcs, from (10, 0) round to (-10, 0) and back.
fn two_halves() -> Contour<u32> {
    let half = |start: Angle| {
        Curve::Round(Arc2 { centre: Point2::ORIGIN, radius: 10.0, start, sweep: Sweep::Part(Angle::HALF_TURN) })
    };
    let edges =
        vec![TaggedEdge { curve: half(Angle::ZERO), tag: 0 }, TaggedEdge { curve: half(Angle::HALF_TURN), tag: 1 }];
    Contour::new(edges).expect("two halves of a circle")
}

#[test]
fn closed_contour_is_counter_clockwise_after_canonical() {
    for way in [Way::CounterClockwise, Way::Clockwise] {
        let c = rect(&Rect { w: 30.0, h: 20.0, way }).canonical(Winding::CounterClockwise);
        assert!((c.signed_area() - 600.0).abs() < 1e-6, "input {way:?}: {}", c.signed_area());
    }
}

#[test]
fn points_follow_edges_on_arcs_too() {
    let c = two_halves().canonical(Winding::CounterClockwise);
    let laid = c.points(Length::mm(0.005));
    let exact = PI * 100.0;
    let area = qymcad_math::ring_area(&laid);
    assert!(area > 0.0 && area <= exact, "counter-clockwise and no larger than the exact area: {area} against {exact}");
    assert!((exact - area) / exact < 0.005, "the laid points follow the arcs: {area} against {exact}");
    assert!(laid.len() > 20, "the arcs are laid in {} points", laid.len());
    assert!(laid[0].distance(p!(10.0, 0.0)) < 1e-9, "the points start at the start of the first edge: {:?}", laid[0]);
    assert!((c.signed_area() - exact).abs() < 1e-9, "the edges measure the exact area: {}", c.signed_area());
}

#[test]
fn canonical_is_idempotent() {
    for c in [rect(&Rect { w: 7.0, h: 3.0, way: Way::Clockwise }), two_halves()] {
        let once = c.canonical(Winding::CounterClockwise);
        let twice = once.canonical(Winding::CounterClockwise);
        assert_eq!(once, twice, "a second canonical call moved the contour");
    }
}

#[test]
fn face_of_canonical_contours_subtracts_the_hole() {
    for outer_way in [Way::CounterClockwise, Way::Clockwise] {
        for hole_way in [Way::CounterClockwise, Way::Clockwise] {
            let outer = rect(&Rect { w: 100.0, h: 100.0, way: outer_way }).canonical(Winding::CounterClockwise);
            let hole = rect(&Rect { w: 40.0, h: 40.0, way: hole_way }).canonical(Winding::CounterClockwise);
            assert!(outer.signed_area() > 0.0 && hole.signed_area() > 0.0, "both loops brought counter-clockwise");
            let material = outer.signed_area() - hole.signed_area();
            assert!((material - 8400.0).abs() < 1e-6, "{outer_way:?} / {hole_way:?}: material {material}, not 8400");
        }
    }
}

#[test]
fn a_place_at_a_length_of_a_contour_stands_that_far_along_its_edges() {
    let contours = [rect(&Rect { w: 40.0, h: 30.0, way: Way::Clockwise }), two_halves()];
    let mut failures = Vec::new();
    for contour in &contours {
        let total = contour.length();
        for share in [0.0, 0.2, 0.25, 0.5, 0.61, 1.0] {
            let along = share * total;
            let Some(station) = contour.at_length(along) else {
                failures.push(format!("no place {along} of {total}"));
                continue;
            };
            let edges = contour.edges();
            let before: f64 = edges.iter().take(station.edge).map(|e| e.curve.length()).sum();
            let curve = &edges[station.edge].curve;
            let range = curve.range();
            let on = if station.at.t <= range.from {
                0.0
            } else {
                curve.piece(qymcad_curve2::Span { from: range.from, to: station.at.t }).length()
            };
            let unit = station.tangent.is_some_and(|t| (t.get().length() - 1.0).abs() < 1e-12);
            if (before + on - along).abs() > 1e-9 || !unit {
                failures.push(format!("{along} asked of {total}: edge {} at {}", station.edge, before + on));
            }
        }
        // the place nearest a point off the contour is the place at its own length, square to it
        for share in [0.1, 0.4, 0.8] {
            let Some(on) = contour.at_length(share * total) else { continue };
            let Some(way) = on.tangent else { continue };
            let off = on.at.point + way.get().left() * 0.5;
            let near = contour.nearest_station(off);
            if near.is_none_or(|n| (n.along - on.along).abs() > 1e-6) {
                failures.push(format!("the nearest of a point 0.5 off {} of {total}: {near:?}", on.along));
            }
        }
        if contour.at_length(total + 1.0).is_some() || contour.at_length(-1.0).is_some() {
            failures.push(format!("a place off the contour of {total} answered"));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// A polynomial curve from the origin to (10, 10) as one cubic Bezier, and the exact area between it and the X axis.
struct Under {
    name: &'static str,
    piece: CubicBezier,
    area: f64,
}

/// The closed contour that runs along `spline` from the origin to (10, 10), down to (10, 0) and back to the origin:
/// clockwise, the area under the curve.
fn under(spline: BSpline) -> Contour<u32> {
    let edges = vec![
        TaggedEdge { curve: Curve::Spline(spline), tag: 0 },
        TaggedEdge { curve: Curve::Line(Segment2 { from: p!(10.0, 10.0), to: p!(10.0, 0.0) }), tag: 1 },
        TaggedEdge { curve: Curve::Line(Segment2 { from: p!(10.0, 0.0), to: Point2::ORIGIN }), tag: 2 },
    ];
    Contour::new(edges).expect("the curve, the side and the base meet")
}

#[test]
fn the_edges_measure_the_exact_area_of_a_spline_in_one_span_or_in_many() {
    let third = 10.0 / 3.0;
    let cases = [
        Under {
            name: "y = x^3 / 100",
            piece: CubicBezier {
                start: Point2::ORIGIN,
                start_pull: p!(third, 0.0),
                end_pull: p!(2.0 * third, 0.0),
                end: p!(10.0, 10.0),
            },
            area: 25.0,
        },
        Under {
            name: "y = x^2 / 10",
            piece: CubicBezier {
                start: Point2::ORIGIN,
                start_pull: p!(third, 0.0),
                end_pull: p!(2.0 * third, third),
                end: p!(10.0, 10.0),
            },
            area: 100.0 / 3.0,
        },
    ];
    let mut faults = Vec::new();
    for case in &cases {
        let whole = BSpline::bezier(case.piece);
        let split = whole.inserted(0.3, 1).inserted(0.7, 1);
        for spline in [whole, split] {
            let spans = spline.spans();
            let area = under(spline).signed_area();
            if (area + case.area).abs() > 1e-9 {
                faults.push(format!("{} in {spans} spans: {area}, not -{}", case.name, case.area));
            }
        }
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

/// How many steps of Simpson's rule the area of a Bezier is integrated over in the generated check: its integrand is a
/// polynomial of degree 4, so the rule is off by under 1e-12 of the area of poles within 100 mm at this count.
const SIMPSON_STEPS: u32 = 2000;

/// Half the line integral of `x dy - y dx` along `spline`, by Simpson's rule over its points and velocities: a
/// measurement of the area independent of the control points.
fn simpson_area(spline: &BSpline) -> f64 {
    let span = spline.range();
    let step = (span.to - span.from) / f64::from(SIMPSON_STEPS);
    let integrand = |k: u32| {
        let t = span.from + step * f64::from(k);
        0.5 * spline.at(t).to_vec().cross(spline.velocity(t))
    };
    let weighted: f64 = (0..=SIMPSON_STEPS)
        .map(|k| {
            let weight = if k == 0 || k == SIMPSON_STEPS {
                1.0
            } else if k % 2 == 1 {
                4.0
            } else {
                2.0
            };
            weight * integrand(k)
        })
        .sum();
    weighted * step / 3.0
}

fn a_pole() -> impl Strategy<Value = Point2> {
    (-100.0..100.0_f64, -100.0..100.0_f64).prop_map(|(x, y)| Point2 { x, y })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn any_cubic_bezier_closed_by_its_chord_measures_the_area_its_points_integrate_to(
        start in a_pole(),
        start_pull in a_pole(),
        end_pull in a_pole(),
        end in a_pole(),
    ) {
        prop_assume!(start.distance(end) > 1.0);
        let spline = BSpline::bezier(CubicBezier { start, start_pull, end_pull, end });
        let want = simpson_area(&spline) + 0.5 * end.to_vec().cross(start.to_vec());
        let edges = vec![
            TaggedEdge { curve: Curve::Spline(spline), tag: 0 },
            TaggedEdge { curve: Curve::Line(Segment2 { from: end, to: start }), tag: 1 },
        ];
        let area = Contour::new(edges).expect("the curve and its chord meet").signed_area();
        prop_assert!((area - want).abs() <= 1e-9 * want.abs().max(1.0), "{} against {}", area, want);
    }
}
