//! Drags that keep their target: [`DockStyle::target_hold`] and [`DockStyle::target_delay`], and
//! the curve of what moves meanwhile, [`DockStyle::preview_easing`].

use super::testing::DockDriver;
use super::*;
use crate::layout::{SplitAxis, SplitSize};
use egui::{Pos2, Rect, pos2, vec2};

/// Records what the host is asked to paint for a drop, and paints it all itself.
#[derive(Default)]
struct Seen {
    parts: Vec<DropPreview>,
}

impl DockContent<u32> for Seen {
    fn body(&mut self, _ui: &mut egui::Ui, _panel: &u32) {}
    fn paint_drop_preview(&mut self, _painter: &egui::Painter, preview: &DropPreview) -> bool {
        self.parts.push(*preview);
        true
    }
}

type Driver = DockDriver<u32, Seen>;

const HOLD: f32 = 12.0;
/// Six frames of the driver's clock.
const DELAY: f32 = 0.1;

/// `[1]` beside `[2]` over `[3]`.
fn layout() -> Layout<u32> {
    Layout {
        root: Some(Node::Split {
            axis: SplitAxis::Horizontal,
            size: SplitSize::Ratio(0.5),
            first: Box::new(Node::Tabs { panels: vec![1], active: 0 }),
            second: Box::new(Node::Split {
                axis: SplitAxis::Vertical,
                size: SplitSize::Ratio(0.5),
                first: Box::new(Node::Tabs { panels: vec![2], active: 0 }),
                second: Box::new(Node::Tabs { panels: vec![3], active: 0 }),
            }),
        }),
        floating: Vec::new(),
    }
}

fn driver(hold: f32, delay: f32) -> Driver {
    DockDriver::new(layout(), Seen::default()).with_style(move |style| {
        (style.target_hold, style.target_delay, style.drag_ghost) = (hold, delay, true);
    })
}

fn tab(d: &Driver, panel: u32) -> Pos2 {
    d.hit(&Hit::Tab(panel)).unwrap_or_else(|| panic!("tab {panel}")).center()
}

/// What the frame at `at` previews: the part that shows where the drop goes.
fn shown(d: &mut Driver, at: Pos2) -> DropPreview {
    d.content.parts.clear();
    d.move_to(at);
    let places: Vec<_> = d.content.parts.iter().filter(|part| part.kind != DropKind::Tab).copied().collect();
    let [part] = places[..] else { panic!("one place at {at:?}, not {places:?}") };
    part
}

/// [`shown`] once the pointer has been at `at` for well over the delay.
fn settled(d: &mut Driver, at: Pos2) -> DropPreview {
    for _ in 0..12 {
        d.move_to(at);
    }
    shown(d, at)
}

/// Where [`layout`]'s panel 3 is dragged to open the upper half of panel 1.
const ABOVE_CANVAS: Pos2 = pos2(200.0, 60.0);

#[test]
fn target_hold_at_zero_changes_no_drop() {
    // Every point of a grid gives the drop it gave before there was a hold, straight away.
    for x in (10..800).step_by(65) {
        for y in (10..600).step_by(59) {
            let at = pos2(x as f32, y as f32);
            let (mut plain, mut zero) = (driver(0.0, 0.0), DockDriver::new(layout(), Seen::default()).with_style(|style| style.drag_ghost = true));
            let from = tab(&plain, 3);
            for d in [&mut plain, &mut zero] {
                d.hold(from, at);
                d.release(at);
            }
            assert_eq!(plain.layout, zero.layout, "{at:?}");
            assert!(plain.content.parts.iter().all(|part| !matches!(part.kind, DropKind::Home)), "no home without a hold");
        }
    }
}

#[test]
fn a_previewed_drop_is_kept_inside_the_rectangle_it_gives() {
    let mut d = driver(HOLD, DELAY);
    d.hold(tab(&d, 3), ABOVE_CANVAS);
    let part = settled(&mut d, ABOVE_CANVAS);
    assert_eq!(part.kind, DropKind::Space);
    let place = part.place;
    // Its middle and corners include places where another zone is under the pointer.
    for at in [place.center(), place.left_top(), place.right_top(), place.right_bottom() + vec2(0.0, HOLD - 1.0), place.left_bottom()] {
        let at = at.clamp(pos2(1.0, 1.0), pos2(799.0, 599.0));
        assert_eq!(settled(&mut d, at).place, place, "{at:?}");
    }
    // Without the hold the foot of that place is another drop.
    let at = place.left_bottom() + vec2(30.0, -4.0);
    let mut loose = driver(0.0, 0.0);
    loose.hold(tab(&loose, 3), at);
    assert_ne!(shown(&mut loose, at).place, place);
    // The release lands in the place shown.
    settled(&mut d, at);
    d.release(at);
    let mut direct = driver(0.0, 0.0);
    direct.drag(tab(&direct, 3), ABOVE_CANVAS);
    assert_eq!(d.layout, direct.layout);
}

#[test]
fn the_middle_of_a_body_joins_under_an_open_place() {
    let mut d = driver(HOLD, DELAY);
    d.hold(tab(&d, 3), ABOVE_CANVAS);
    let above = settled(&mut d, ABOVE_CANVAS);
    assert_eq!(above.kind, DropKind::Space);
    // Still inside the place that opened, in the middle of panel 1's body.
    let at = pos2(200.0, 260.0);
    assert!(above.place.contains(at));
    let joined = settled(&mut d, at);
    assert_ne!(joined.place, above.place);
    d.release(at);
    let mut direct = driver(0.0, 0.0);
    direct.drag(tab(&direct, 3), at);
    assert_eq!(d.layout, direct.layout);
    assert!(matches!(&d.layout.root, Some(Node::Split { first, .. }) if matches!(&**first, Node::Tabs { panels, .. } if panels.len() == 2)));
}

#[test]
fn another_drop_shows_after_the_delay() {
    let mut d = driver(HOLD, DELAY);
    let from = tab(&d, 3);
    d.hold(from, ABOVE_CANVAS);
    // Home until the pointer has been over the drop for the delay.
    let frames = (0..30).take_while(|_| matches!(shown(&mut d, ABOVE_CANVAS).kind, DropKind::Home)).count();
    assert!((4..=7).contains(&frames), "{frames} frames of a 60th for {DELAY} s");
    let first = shown(&mut d, ABOVE_CANVAS);
    // A stray shorter than the delay changes nothing, and does not add up with the next.
    let far = pos2(200.0, 560.0);
    for _ in 0..4 {
        for _ in 0..3 {
            assert_eq!(shown(&mut d, far).place, first.place);
        }
        assert_eq!(shown(&mut d, ABOVE_CANVAS).place, first.place);
    }
    // Over the other long enough, it shows.
    assert_ne!(settled(&mut d, far).place, first.place);
    // Released before any drop shows, it lands under the pointer.
    let mut early = driver(HOLD, DELAY);
    early.hold(from, ABOVE_CANVAS);
    early.release(ABOVE_CANVAS);
    let mut direct = driver(0.0, 0.0);
    direct.drag(from, ABOVE_CANVAS);
    assert_eq!(early.layout, direct.layout);
    assert_ne!(early.layout, layout());
}

#[test]
fn a_drag_starts_at_home() {
    let mut d = driver(HOLD, DELAY);
    let from = tab(&d, 3);
    d.hold(from, from + vec2(12.0, 8.0));
    let part = shown(&mut d, from + vec2(12.0, 8.0));
    assert_eq!(part.kind, DropKind::Home);
    // Its own place, as the tab and body stand.
    assert_eq!(part.place, Rect::from_min_max(pos2(part.place.left(), part.place.top()), pos2(800.0, 600.0)));
    assert!(part.place.contains(from));
    // It is left empty: only the ghost shows the tab's name.
    let names = |d: &Driver| d.shapes().iter().filter(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == "3")).count();
    assert_eq!(names(&d), 1);
    assert!(d.shapes().iter().any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == "2")));
    d.release(from + vec2(12.0, 8.0));
    assert_eq!(d.layout, layout(), "a release at home moves nothing");
    // Escape forgets the drag: the next starts at home again.
    d.hold(from, ABOVE_CANVAS);
    settled(&mut d, ABOVE_CANVAS);
    d.key(egui::Key::Escape);
    d.release(ABOVE_CANVAS);
    assert_eq!(d.layout, layout());
    d.hold(from, ABOVE_CANVAS);
    assert!(matches!(shown(&mut d, ABOVE_CANVAS).kind, DropKind::Home));
    // Ctrl or Cmd floats it at once.
    d.modifiers = egui::Modifiers::COMMAND;
    assert_eq!(shown(&mut d, ABOVE_CANVAS).kind, DropKind::Float);
}

#[test]
fn a_panel_that_floats_alone_has_no_home() {
    let mut d = driver(HOLD, DELAY);
    d.layout.root = Some(Node::Tabs { panels: vec![1], active: 0 });
    d.layout.floating = vec![Floating::new(Node::Tabs { panels: vec![2], active: 0 }, [300.0, 200.0, 240.0, 200.0])];
    d.settle();
    let from = tab(&d, 2);
    let to = from + vec2(40.0, 30.0);
    d.hold(from, to);
    assert_eq!(shown(&mut d, to).kind, DropKind::Float);
}

#[test]
fn a_tab_that_shares_its_group_can_be_moved_within_it() {
    let mut d = driver(HOLD, DELAY);
    d.layout.root = Some(Node::Tabs { panels: vec![1, 2, 3], active: 0 });
    d.settle();
    let (from, to) = (tab(&d, 1), d.hit(&Hit::Tab(3)).map(|rect| rect.right_center() - vec2(3.0, 0.0)).unwrap_or(Pos2::ZERO));
    d.hold(from, from + vec2(9.0, 0.0));
    assert_eq!(shown(&mut d, from + vec2(9.0, 0.0)).kind, DropKind::Home);
    // Its place in the strip is a line, with no outline.
    for _ in 0..12 {
        d.move_to(to);
    }
    d.content.parts.clear();
    d.move_to(to);
    assert_eq!(d.content.parts.iter().map(|part| part.kind).collect::<Vec<_>>(), vec![DropKind::Tab]);
    d.release(to);
    assert_eq!(d.layout.root, Some(Node::Tabs { panels: vec![2, 3, 1], active: 2 }));
}

#[test]
fn the_style_curve_times_the_outline_and_the_slide() {
    let run = |easing: fn(f32) -> f32| {
        let mut d = DockDriver::new(layout(), Seen::default()).with_style(move |style| {
            style.preview_easing = easing;
            style.preview_animation_time = 0.5;
        });
        let from = tab(&d, 3);
        d.hold(from, ABOVE_CANVAS);
        let first = shown(&mut d, ABOVE_CANVAS);
        for _ in 0..14 {
            d.move_to(ABOVE_CANVAS);
        }
        // Panel 1's strip slides down for the drop.
        let strip = DockStyle::from_visuals(&d.ctx.global_style().visuals).tab_background;
        let tops: Vec<f32> = (d.shapes().iter())
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Rect(shape) if shape.fill == strip && shape.rect.left() < 1.0 && shape.rect.width() > 300.0 => Some(shape.rect.top()),
                _ => None,
            })
            .collect();
        (first.place, shown(&mut d, ABOVE_CANVAS).rect, tops)
    };
    let (place, still, tops) = run(|_| 0.0);
    assert_ne!(still, place, "a curve that covers nothing leaves the outline where it started");
    assert_eq!(tops, vec![0.0], "and the group too");
    let (place, there, tops) = run(|_| 1.0);
    assert_eq!(there, place, "a curve that is there at once puts it in place");
    assert!(tops[0] > 200.0, "{tops:?}");
    let ((place, half, _), (_, eased, _)) = (run(|t| t), run(DockStyle::from_visuals(&egui::Visuals::dark()).preview_easing));
    let left = |rect: Rect| (rect.bottom() - place.bottom()).abs() + (rect.right() - place.right()).abs();
    assert!(left(half) > left(eased) && left(eased) > 0.0, "the stock curve is ahead of an even one: {half:?} {eased:?}");
}

#[test]
fn the_middle_of_its_own_body_takes_a_tab_home_under_an_open_place() {
    // Panel 2 shares panel 1's group, and opens the upper half of it.
    let layout = Layout { root: Some(Node::Tabs { panels: vec![1, 2], active: 0 }), floating: Vec::new() };
    let mut d = DockDriver::new(layout.clone(), Seen::default())
        .with_style(|style| (style.target_hold, style.target_delay, style.drag_ghost) = (HOLD, DELAY, true));
    d.hold(tab(&d, 2), pos2(400.0, 60.0));
    let above = settled(&mut d, pos2(400.0, 60.0));
    assert_eq!(above.kind, DropKind::Space);
    let at = pos2(400.0, 260.0);
    assert!(above.place.contains(at));
    assert_eq!(settled(&mut d, at).kind, DropKind::Home);
    d.release(at);
    assert_eq!(d.layout, layout);
}

#[test]
fn an_open_place_that_does_not_hold_gives_way_at_the_next_zone() {
    let make = |holds: bool| {
        driver(HOLD, DELAY).with_style(move |style| {
            (style.target_hold, style.target_delay, style.drag_ghost) = (HOLD, DELAY, true);
            style.open_place_holds = holds;
        })
    };
    // Every other place inside the open one gives what is there without a hold, but near the
    // zone that opened it.
    let (mut held, mut free) = (make(true), make(false));
    held.hold(tab(&held, 3), ABOVE_CANVAS);
    free.hold(tab(&free, 3), ABOVE_CANVAS);
    let place = settled(&mut free, ABOVE_CANVAS).place;
    assert_eq!(settled(&mut held, ABOVE_CANVAS).place, place);
    // The left of the body, still inside the upper half that is open.
    let at = pos2(40.0, place.bottom() - 20.0);
    assert!(place.contains(at));
    assert_eq!(settled(&mut held, at).place, place);
    let next = settled(&mut free, at);
    assert_ne!(next.place, place);
    let mut direct = driver(0.0, 0.0);
    direct.hold(tab(&direct, 3), at);
    assert_eq!(shown(&mut direct, at).place, next.place);
    // It is still steady: a short stray changes nothing.
    free.move_to(ABOVE_CANVAS);
    assert_eq!(shown(&mut free, at).place, next.place);
}
