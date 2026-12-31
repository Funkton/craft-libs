//! What a host paints in place of the stock look ([`DockContent::paint_drag_ghost`],
//! [`DockContent::paint_drop_preview`], [`DockContent::paint_chrome`]), the room it takes before
//! the tabs ([`DockContent::group_lead`]), and how the area's menus look.

use super::testing::DockDriver;
use super::*;
use egui::{Color32, Rect, Shape, pos2, vec2};

const HOSTS: Color32 = Color32::from_rgb(1, 2, 3);

#[derive(Default)]
struct Host {
    ghosts: bool,
    previews: bool,
    chrome: bool,
    /// Width of the room before the tabs.
    lead: f32,
    lead_at: Option<Rect>,
    lead_clicked: bool,
    dividers: usize,
    /// The parts of the chrome asked for in the last frame, by name.
    parts: Vec<(&'static str, Rect)>,
    kinds: Vec<DropKind>,
}

impl DockContent<u32> for Host {
    fn body(&mut self, _ui: &mut egui::Ui, _panel: &u32) {}
    fn panel_menu(&mut self, ui: &mut egui::Ui, _panel: &u32) {
        let _ = ui.button("Host row");
    }
    fn paint_drag_ghost(&mut self, painter: &egui::Painter, ghost: &DragGhost<'_, u32>) -> bool {
        if self.ghosts {
            painter.rect_filled(ghost.rect, 5.0, HOSTS);
        }
        self.ghosts
    }
    fn paint_drop_preview(&mut self, painter: &egui::Painter, preview: &DropPreview) -> bool {
        self.kinds.push(preview.kind);
        if self.previews {
            painter.rect_filled(preview.rect, 7.0, HOSTS);
        }
        self.previews
    }
    fn paint_chrome(&mut self, painter: &egui::Painter, part: &ChromePart<'_, u32>) -> bool {
        let (name, rect) = match *part {
            ChromePart::TabStrip { rect, floating, .. } => (if floating { "floating strip" } else { "strip" }, rect),
            ChromePart::Tab { rect, active, .. } => (if active { "active tab" } else { "tab" }, rect),
            ChromePart::Body { rect, .. } => ("body", rect),
            ChromePart::GroupBorder { rect, .. } => ("border", rect),
            ChromePart::WindowBackground { rect, .. } => ("window", rect),
            ChromePart::WindowTitle { rect, .. } => ("title", rect),
            ChromePart::WindowClose { rect, .. } => ("close", rect),
            ChromePart::WindowOutline { rect, corner, .. } => (if corner { "outline, corner" } else { "outline" }, rect),
            ChromePart::ColumnBar { rect, .. } => ("column bar", rect),
        };
        self.parts.push((name, rect));
        if self.chrome {
            painter.rect_filled(rect, 3.0, HOSTS);
        }
        self.chrome
    }
    fn group_lead_width(&self, _panels: &[u32], _active: &u32, floating: bool, _strip_width: f32) -> f32 {
        if floating { 0.0 } else { self.lead }
    }
    fn group_lead(&mut self, ui: &mut egui::Ui, _panels: &[u32], _active: &u32, _floating: bool) {
        self.lead_at = Some(ui.max_rect());
        self.lead_clicked |= ui.interact(ui.max_rect(), egui::Id::unique("lead"), egui::Sense::click()).clicked();
    }
    fn menu_divider(&mut self, _ui: &mut egui::Ui) -> bool {
        self.dividers += 1;
        true
    }
}

type Driver = DockDriver<u32, Host>;

/// `[1, 2]` docked, `[3]` floating over it.
fn driver(host: Host, style: impl Fn(&mut DockStyle) + 'static) -> Driver {
    let layout = Layout {
        root: Some(Node::Tabs { panels: vec![1, 2], active: 0 }),
        floating: vec![Floating::new(Node::Tabs { panels: vec![3], active: 0 }, [400.0, 300.0, 240.0, 200.0])],
    };
    DockDriver::new(layout, host).with_style(style)
}

/// Rects filled in `fill` in the last frame.
fn filled(d: &Driver, fill: Color32) -> Vec<Rect> {
    fn add(shape: &Shape, fill: Color32, out: &mut Vec<Rect>) {
        match shape {
            Shape::Rect(rect) if rect.fill == fill => out.push(rect.rect),
            Shape::Vec(shapes) => shapes.iter().for_each(|shape| add(shape, fill, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    d.shapes().iter().for_each(|clipped| add(&clipped.shape, fill, &mut out));
    out
}

/// The texts of the last frame.
fn texts(d: &Driver) -> Vec<String> {
    d.shapes().iter().filter_map(|s| if let Shape::Text(t) = &s.shape { Some(t.galley.text().to_owned()) } else { None }).collect()
}

fn tab(d: &Driver, panel: u32) -> Rect {
    d.hit(&Hit::Tab(panel)).unwrap_or_else(|| panic!("tab {panel}"))
}

fn right_click(d: &mut Driver, at: egui::Pos2) {
    let button = egui::PointerButton::Secondary;
    for pressed in [true, false] {
        d.step(vec![egui::Event::PointerMoved(at), egui::Event::PointerButton { pos: at, button, pressed, modifiers: d.modifiers }]);
    }
    d.settle();
}

#[test]
fn paint_hooks_replace_the_stock_ghost_and_preview() {
    let mut d = driver(Host { ghosts: true, previews: true, ..Default::default() }, |style| style.drag_ghost = true);
    let source = tab(&d, 1);
    let to = pos2(200.0, 560.0);
    d.hold(source.center(), to);
    d.content.kinds.clear();
    d.move_to(to);
    let accent = DockStyle::from_visuals(&d.ctx.global_style().visuals).accent;
    assert_eq!(d.content.kinds, vec![DropKind::Space]);
    let painted = filled(&d, HOSTS);
    assert_eq!(painted.len(), 2, "the preview, then the ghost over it: {painted:?}");
    assert!(painted[1].contains(to) && painted[1].size() == source.size());
    let stock = d.shapes().iter().any(|s| matches!(&s.shape, Shape::Rect(r) if r.stroke.color == accent));
    assert!(!stock, "nothing of the stock ghost or outline");
    d.release(to);
    // A whole group is asked for too, with the size it would float at.
    let bar = d.hit(&Hit::Title(3)).map(|rect| rect.center());
    assert!(bar.is_some());
    let group = d.hit(&Hit::DragBar(3)).unwrap_or(Rect::NOTHING).center();
    d.hold(group, pos2(300.0, 300.0));
    assert!(filled(&d, HOSTS).iter().any(|rect| rect.contains(pos2(300.0, 300.0))));
}

#[test]
fn paint_hooks_left_alone_paint_as_before() {
    let mut d = driver(Host::default(), |style| style.drag_ghost = true);
    let style = DockStyle::from_visuals(&d.ctx.global_style().visuals);
    // Strips, tabs, bodies, the window and its outline in the stock colors, square.
    let strip = Rect::from_min_max(pos2(0.0, 0.0), pos2(800.0, style.tab_height));
    assert!(filled(&d, style.tab_background).contains(&strip));
    assert!(filled(&d, style.active_background).contains(&tab(&d, 1)));
    let window = Rect::from_min_size(pos2(400.0, 300.0), vec2(240.0, 200.0));
    assert!(filled(&d, style.floating_background).contains(&window));
    let square = |r: &egui::epaint::RectShape| r.corner_radius == egui::CornerRadius::ZERO;
    let near = |a: Rect, b: Rect| (a.min - b.min).length() + (a.max - b.max).length() < 0.01;
    let outlined = |d: &Driver, rect, stroke| {
        d.shapes().iter().any(|s| matches!(&s.shape, Shape::Rect(r) if near(r.rect, rect) && r.stroke == stroke && square(r)))
    };
    assert!(outlined(&d, window, style.floating_stroke));
    // The corner's mark, under the pointer.
    let corner = window.max - vec2(3.0, 3.0);
    let marked = |d: &Driver| {
        d.shapes().iter().any(|s| matches!(&s.shape, Shape::LineSegment { stroke, .. } if stroke.color == style.accent && stroke.width == 2.0))
    };
    assert!(!marked(&d));
    d.move_to(corner);
    d.move_to(corner);
    assert!(marked(&d));
    // A drag's ghost is the tab in the accent, its preview the accent's outline.
    let source = tab(&d, 1);
    let to = pos2(200.0, 560.0);
    d.hold(source.center(), to);
    let ghost = |r: &egui::epaint::RectShape| near(r.rect, Rect::from_min_size(r.rect.min, source.size())) && r.rect.contains(to) && square(r);
    let ghosts = d.shapes().iter().filter(|s| matches!(&s.shape, Shape::Rect(r) if ghost(r) && r.stroke == egui::Stroke::new(1.0, style.accent)));
    assert_eq!(ghosts.count(), 1);
    let bottom = d.shapes().iter().filter(|s| matches!(&s.shape, Shape::Rect(r) if r.stroke == egui::Stroke::new(2.0, style.accent))).count();
    assert_eq!(bottom, 1, "one landing outline");
}

#[test]
fn a_tab_menu_can_leave_out_the_stock_items() {
    let mut d = driver(Host::default(), |_| {});
    let at = tab(&d, 1).center();
    right_click(&mut d, at);
    let stock = texts(&d);
    assert!(stock.iter().any(|t| t == "Host row") && stock.iter().any(|t| t.contains("Float")), "{stock:?}");
    assert!(d.content.dividers > 0, "the host drew the divider");
    let mut d = driver(Host::default(), |style| style.stock_tab_menu = false);
    let plain = texts(&d).len();
    for at in [tab(&d, 1).center(), d.hit(&Hit::DragBar(1)).unwrap_or(Rect::NOTHING).center()] {
        right_click(&mut d, at);
        let menu = texts(&d);
        assert!(menu.iter().any(|t| t == "Host row"), "{menu:?}");
        assert_eq!(menu.len(), plain + 1, "the host's row alone: {menu:?}");
        d.key(egui::Key::Escape);
        d.settle();
    }
}

#[test]
fn the_menu_style_reaches_every_menu() {
    const MARGIN: i8 = 17;
    let labels = DockStyle::from_visuals(&egui::Visuals::dark());
    // How far right the rows of the tab's menu, of its submenu and of the drag bar's menu stand.
    let lefts = |style: Option<egui::style::StyleModifier>| {
        let mut d = driver(Host::default(), move |dock| dock.menu_style.clone_from(&style));
        let row = |d: &Driver, text: &str| {
            let rows = d.shapes().iter().filter(|s| matches!(&s.shape, Shape::Text(t) if t.galley.text() == text));
            rows.map(|s| s.shape.visual_bounding_rect()).next_back().unwrap_or_else(|| panic!("no {text:?} in {:?}", texts(d)))
        };
        let at = tab(&d, 1).center();
        right_click(&mut d, at);
        let opens = row(&d, &labels.move_panel_to_label);
        for _ in 0..40 {
            d.move_to(opens.center());
        }
        let (menu, submenu) = (row(&d, "Host row").left(), row(&d, "3").left());
        d.key(egui::Key::Escape);
        d.settle();
        let bar = d.hit(&Hit::DragBar(1)).unwrap_or(Rect::NOTHING).center();
        right_click(&mut d, bar);
        [menu, submenu, row(&d, &labels.close_group_label).left()]
    };
    let stock = lefts(None);
    let default = f32::from(egui::Style::default().spacing.menu_margin.left);
    let styled = lefts(Some(egui::style::StyleModifier::new(|style| {
        egui::containers::menu::menu_style(style);
        style.spacing.menu_margin = egui::Margin::same(MARGIN);
    })));
    let more = f32::from(MARGIN) - default;
    // The submenu stands beside the wider menu, and has the margin itself.
    for (at, (now, was)) in [more, 3.0 * more, more].into_iter().zip(styled.into_iter().zip(stock)) {
        assert!((now - was - at).abs() < 1.0, "{styled:?} {stock:?}");
    }
}

#[test]
fn the_host_paints_the_chrome() {
    let mut d = driver(Host { chrome: true, ..Default::default() }, |_| {});
    let style = DockStyle::from_visuals(&d.ctx.global_style().visuals);
    d.content.parts.clear();
    d.step(vec![]);
    let names: Vec<_> = d.content.parts.iter().map(|(name, _)| *name).collect();
    let docked = ["strip", "active tab", "tab", "body", "border"];
    let window = ["window", "title", "close", "floating strip", "active tab", "body", "border", "outline"];
    assert_eq!(names, docked.iter().chain(&window).copied().collect::<Vec<_>>());
    let part = |name: &str| d.content.parts.iter().find(|(n, _)| *n == name).map(|(_, rect)| *rect).unwrap_or(Rect::NOTHING);
    assert_eq!(part("strip"), Rect::from_min_max(pos2(0.0, 0.0), pos2(800.0, style.tab_height)));
    assert_eq!(part("active tab"), tab(&d, 1));
    assert_eq!(part("outline"), Rect::from_min_size(pos2(400.0, 300.0), vec2(240.0, 200.0)));
    assert_eq!(part("window"), part("outline"));
    // Nothing of the stock chrome is left.
    assert!(filled(&d, style.tab_background).is_empty() && filled(&d, style.active_background).is_empty());
    let lines = d.shapes().iter().filter(|s| matches!(&s.shape, Shape::LineSegment { .. })).count();
    assert_eq!(lines, 0, "no × of its own");
    let strokes = d.shapes().iter().any(|s| matches!(&s.shape, Shape::Rect(r) if r.stroke == style.floating_stroke && r.stroke.width > 0.0));
    assert!(!strokes);
    // The corner handle is told of, and still resizes.
    let corner = part("outline").max - vec2(3.0, 3.0);
    d.move_to(corner);
    d.content.parts.clear();
    d.move_to(corner);
    assert!(d.content.parts.iter().any(|(name, _)| *name == "outline, corner"));
    d.drag(corner, corner + vec2(50.0, 40.0));
    assert_eq!(d.layout.floating[0].rect, [400.0, 300.0, 290.0, 240.0]);
}

#[test]
fn the_lead_stands_before_the_tabs() {
    let before = tab(&driver(Host::default(), |_| {}), 1);
    let mut d = driver(Host { lead: 120.0, ..Default::default() }, |_| {});
    assert_eq!(tab(&d, 1), before.translate(vec2(120.0, 0.0)));
    let lead = d.content.lead_at.unwrap_or(Rect::NOTHING);
    assert_eq!(lead, Rect::from_min_size(before.min, vec2(120.0, before.height())));
    // Its whole height is the host's: the band that drags the group starts after it.
    let top = pos2(lead.left() + 20.0, lead.top() + 1.0);
    d.click(top);
    assert!(d.content.lead_clicked);
    d.drag(top, pos2(200.0, 560.0));
    assert_eq!(d.layout.root, Some(Node::Tabs { panels: vec![1, 2], active: 0 }));
    // It leaves the tabs their least width, and one that asks for nonsense gets nothing.
    for (asked, given) in [(10_000.0, true), (f32::NAN, false), (-5.0, false)] {
        let d = driver(Host { lead: asked, ..Default::default() }, |_| {});
        assert_eq!(d.content.lead_at.is_some(), given);
        assert_eq!(tab(&d, 1).width(), before.width(), "{asked}");
    }
}

#[test]
fn tabs_can_stand_below_the_strips_top() {
    let painted = |inset: f32| {
        let mut d = driver(Host::default(), move |style| {
            style.tab_inset = inset;
            style.tab_close_buttons = true;
        });
        let hit = tab(&d, 1);
        let text = d.shapes().iter().find(|s| matches!(&s.shape, Shape::Text(_))).map(|s| s.shape.visual_bounding_rect().center().y);
        let close = d.hit(&Hit::TabClose(1)).map(|rect| rect.center().y);
        let part = d.content.parts.iter().rev().find(|(name, rect)| *name == "active tab" && rect.left() == hit.left()).map(|(_, rect)| *rect);
        // A press in the room above it is still the tab's.
        let other = tab(&d, 2);
        d.click(pos2(other.center().x, other.top() + 5.0));
        assert_eq!(d.layout.root, Some(Node::Tabs { panels: vec![1, 2], active: 1 }));
        (hit, text, close, part)
    };
    let (flush, inset) = (painted(0.0), painted(6.0));
    assert_eq!(flush.0, inset.0, "the hit areas are the same");
    assert_eq!(flush.3, Some(flush.0));
    assert_eq!(inset.3, Some(flush.0.with_min_y(flush.0.top() + 6.0)));
    for (before, after) in [(flush.1, inset.1), (flush.2, inset.2)] {
        let moved = before.zip(after).map(|(before, after)| after - before);
        assert!(moved.is_some_and(|moved| (moved - 3.0).abs() <= 0.5), "{moved:?}");
    }
}

/// Window 3 where its strip is its title bar, and a point on the strip clear of its tab.
fn strip_window(minimized: bool, style: impl Fn(&mut DockStyle) + 'static) -> (Driver, egui::Pos2) {
    let mut d = driver(Host::default(), move |s| {
        s.strip_moves_window = true;
        style(s);
    });
    d.layout.floating[0].minimized = minimized;
    d.content.parts.clear();
    d.frame(vec![]);
    let at = pos2(600.0, tab(&d, 3).center().y);
    (d, at)
}

#[test]
fn the_strip_can_be_the_title_bar() {
    let (mut d, at) = strip_window(false, |_| {});
    let place = |d: &Driver| d.layout.floating[0].rect;
    // The strip is at the window's top, and there is no other bar.
    assert_eq!(tab(&d, 3).min, pos2(400.0, 300.0));
    assert!(!d.content.parts.iter().any(|(name, _)| matches!(*name, "title" | "close")));
    // The window itself moves, live, and Escape puts it back.
    d.hold(at, at - vec2(100.0, 50.0));
    assert_eq!(place(&d), [300.0, 250.0, 240.0, 200.0]);
    d.key(egui::Key::Escape);
    d.release(at - vec2(100.0, 50.0));
    d.settle();
    assert_eq!(place(&d), [400.0, 300.0, 240.0, 200.0]);
    d.drag(at, at + vec2(20.0, 30.0));
    assert_eq!(place(&d), [420.0, 330.0, 240.0, 200.0]);
    // Its top edge resizes it.
    d.drag(pos2(540.0, 331.0), pos2(540.0, 311.0));
    assert_eq!(place(&d), [420.0, 310.0, 240.0, 220.0]);
    // Its tab still drags the panel alone, with a ghost.
    let from = tab(&d, 3).center();
    d.hold(from, from + vec2(60.0, 60.0));
    assert_eq!(place(&d), [420.0, 310.0, 240.0, 220.0]);
    d.key(egui::Key::Escape);
    d.release(from + vec2(60.0, 60.0));
}

#[test]
fn a_window_moved_by_its_strip_docks_as_a_tab_does() {
    let joined = |at: egui::Pos2| {
        let (mut d, from) = strip_window(false, |_| {});
        d.drag(from, at);
        matches!(&d.layout.root, Some(Node::Tabs { panels, .. }) if panels.contains(&3) && panels.len() == 3) && d.layout.floating.is_empty()
    };
    // On another strip, and in the middle of a body.
    let strip = tab(&driver(Host::default(), |_| {}), 2).center();
    assert!(joined(strip) && joined(pos2(400.0, 310.0)));
    // A title bar's window floats over a body's middle.
    let mut d = driver(Host::default(), |_| {});
    d.drag(pos2(560.0, 312.0), pos2(400.0, 310.0));
    assert_eq!(d.layout.floating.len(), 1);
    assert_ne!(d.layout.floating[0].rect[0], 400.0);
}

#[test]
fn a_window_folds_to_its_strip() {
    let (mut d, at) = strip_window(true, |_| {});
    let height = DockStyle::default().tab_height;
    let window = |d: &Driver| d.content.parts.iter().rev().find(|(name, _)| *name == "window").map(|(_, rect)| *rect);
    assert_eq!(window(&d).map(|rect| rect.height()), Some(height));
    for minimized in [false, true] {
        d.click(at);
        d.click(at);
        // Past the time of a further click.
        for _ in 0..40 {
            d.frame(vec![]);
        }
        assert_eq!(d.layout.floating[0].minimized, minimized);
    }
    // A window of two groups would leave nothing to take hold of, so it stays open.
    let mut d = d;
    d.layout.floating[0] = Floating {
        minimized: true,
        ..Floating::new(
            Node::Split {
                axis: crate::layout::SplitAxis::Vertical,
                size: crate::layout::SplitSize::Ratio(0.5),
                first: Box::new(Node::Tabs { panels: vec![3], active: 0 }),
                second: Box::new(Node::Tabs { panels: vec![4], active: 0 }),
            },
            [400.0, 200.0, 240.0, 300.0],
        )
    };
    d.frame(vec![]);
    assert_eq!(window(&d).map(|rect| rect.height()), Some(300.0));
    // The upper strip moves the window; the lower one its own group.
    d.drag(pos2(600.0, 212.0), pos2(580.0, 232.0));
    assert_eq!(d.layout.floating[0].rect, [380.0, 220.0, 240.0, 300.0]);
    let lower = tab(&d, 4).center();
    d.hold(pos2(580.0, lower.y), pos2(560.0, lower.y + 60.0));
    assert_eq!(d.layout.floating[0].rect, [380.0, 220.0, 240.0, 300.0]);
}

/// `[1]` over `[2]` in a dock column at the left, `[3]` floating.
fn docked(style: impl Fn(&mut DockStyle) + 'static) -> Driver {
    let group = |panel| Group { panels: vec![panel], active: 0, minimized: false, height: None };
    let layout = Layout {
        root: Some(Node::Split {
            axis: crate::layout::SplitAxis::Horizontal,
            size: crate::layout::SplitSize::Ratio(0.3),
            first: Box::new(Node::Dock { side: Side::Start, columns: vec![Column::new(vec![group(1), group(2)], 240.0)] }),
            second: Box::new(Node::Tabs { panels: vec![9], active: 0 }),
        }),
        floating: vec![Floating::new(Node::Tabs { panels: vec![3], active: 0 }, [400.0, 300.0, 240.0, 200.0])],
    };
    let mut d = DockDriver::new(layout, Host::default()).with_style(style);
    d.frame(vec![]);
    d
}

#[test]
fn a_double_click_can_leave_groups_open() {
    for (on, strip) in [(true, false), (true, true), (false, false), (false, true)] {
        let mut d = docked(move |s| (s.double_click_minimizes, s.strip_moves_window) = (on, strip));
        let floating = tab(&d, 3);
        let beside = |tab: Rect| tab.right_center() + vec2(40.0, 0.0);
        // Each is tried from the same layout: a tab, the room beside it, and a window's bar.
        let before = d.layout.clone();
        for at in [tab(&d, 1).left_center() + vec2(12.0, 0.0), beside(tab(&d, 1)), beside(floating), pos2(560.0, 312.0)] {
            d.layout = before.clone();
            d.frame(vec![]);
            d.click(at);
            d.click(at);
            for _ in 0..40 {
                d.frame(vec![]);
            }
            assert_eq!(d.layout == before, !on, "{on} {strip} at {at:?}");
        }
    }
}

#[test]
fn a_column_menu_can_leave_out_auto_collapse() {
    for on in [true, false] {
        let mut d = docked(move |s| s.auto_collapse_item = on);
        let bar = d.hit(&Hit::ColumnBar(1)).unwrap_or(Rect::NOTHING);
        right_click(&mut d, bar.center());
        d.frame(vec![]);
        let said = texts(&d);
        assert!(said.iter().any(|text| text == "Collapse to Icons"), "{said:?}");
        assert_eq!(said.iter().any(|text| text == "Auto-Collapse Iconic Panels"), on, "{said:?}");
    }
}

#[test]
fn tabs_can_stand_apart() {
    let make = |gap: f32| driver(Host::default(), move |style| style.tab_gap = gap);
    let (close, apart) = (make(0.0), make(8.0));
    assert_eq!(tab(&close, 1).right(), tab(&close, 2).left());
    let (first, second) = (tab(&apart, 1), tab(&apart, 2));
    assert_eq!((first, second.width()), (tab(&close, 1), tab(&close, 2).width()));
    assert_eq!(second.left(), first.right() + 8.0);
    // A place between them is marked in its middle, and between touching ones at their edge.
    for (d, x) in [(&apart, first.right() + 4.0), (&close, first.right())] {
        let target = DropTarget {
            anchor: 1,
            rect: Rect::from_min_size(first.min, vec2(400.0, 300.0)),
            tab_strip: Some(Rect::from_min_size(first.min, vec2(400.0, first.height()))),
            tabs: vec![(1, tab(d, 1)), (2, tab(d, 2))],
            allow_splits: true,
            accepts_tabs: true,
            right_to_left: false,
        };
        assert_eq!(tab_insertion_marker(&target, Some(&2)).map(|rect| rect.center().x), Some(x));
        assert_eq!(tab_insertion_marker(&target, Some(&1)).map(|rect| rect.left()), Some(first.left()));
    }
}
