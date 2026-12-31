//! Which drop a drag previews, kept steady: [`crate::docking::DockStyle::target_hold`] and
//! [`crate::docking::DockStyle::target_delay`].
//!
//! A drag finds its target at the pointer, and what it previews opens room and moves what is
//! under the pointer. So the point that chose the previewed drop goes on finding it for as long
//! as the pointer stays in or near the zone that chose it, or the place the drop opens. That
//! place gives way where the pointer is in the middle of a body that joins its group, or that has
//! the dragged tab already, so a place opened over half of a body leaves its middle to be joined.
//! With [`crate::docking::DockStyle::open_place_holds`] off it keeps nothing. Another
//! drop is previewed only once the pointer has been over it for the delay. The zones overlap and
//! give way to one another, so none has a shape to measure: how near the pointer is to a zone is
//! found by asking what is at points around it.

use std::{fmt::Debug, hash::Hash};

use egui::{Context, Pos2, Rect, pos2, vec2};

use super::{Renderer, dock::group_action, preview::DragInput};
use crate::docking::{Action, Drag, GroupDrag, GroupGesture, Layout, Node, Permissions, Placement, Target, Zone, dock_model::Place, targets::usable};

/// What a drop at a point would do.
pub(super) enum Found<P> {
    /// Nothing: the thing stays where it is. `joins`: as a tab of the group that has it.
    Home { joins: bool },
    /// Float it at the pointer.
    Float,
    /// `action`, which opens `space` for it, or joins a group and opens none.
    Drop { action: Action<P>, opens: bool },
}

/// [`Found`], by the arrangement it leaves: two drops that leave the same one are one target.
#[derive(Clone, Debug)]
enum Landing<P> {
    Home,
    Float,
    Drop(Layout<P>),
}

impl<P: Clone + Eq + Hash + Debug> Landing<P> {
    fn same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Home, Self::Home) | (Self::Float, Self::Float) => true,
            (Self::Drop(a), Self::Drop(b)) => a.same_arrangement(b),
            _ => false,
        }
    }
}

/// The target of one drag from frame to frame, kept under the area's id.
#[derive(Clone, Debug)]
pub(in crate::docking) struct Aiming<P> {
    /// The drag: its first panel and where it was pressed.
    drag: (P, Pos2),
    /// What is previewed, and the point that chose it.
    shown: (Landing<P>, Pos2),
    /// Another the pointer is over, the point that chose it, and since when.
    waiting: Option<(Landing<P>, Pos2, f64)>,
}

/// Which of the area's left and right edges what a drag carries has been clear of, kept under
/// the area's id ([`Renderer::side_reached`]).
#[derive(Clone, Debug)]
pub(in crate::docking) struct SidesClear<P> {
    /// The drag: its first panel and where it was pressed.
    drag: (P, Pos2),
    sides: [bool; 2],
}

/// Where a drag is taken to be this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Aim {
    /// At home, whatever is under the pointer.
    Home,
    /// Over nothing, whatever is under the pointer.
    Float,
    /// At this point, for finding its target.
    At(Pos2),
}

impl Aim {
    /// The point to find a target at; none for a drag that only floats.
    pub(super) fn over(self, float_only: bool) -> Option<Pos2> {
        match self {
            Self::At(at) if !float_only => Some(at),
            _ => None,
        }
    }
}

/// A drag as [`Renderer::aim`] needs it.
pub(super) struct Aimed<'a, P> {
    /// Its first panel and where it was pressed, as the drag has them.
    pub key: (P, Pos2),
    pub members: &'a [P],
    /// The pointer, and where it pressed, in this window.
    pub pointer: Pos2,
    pub origin: Pos2,
    /// The thing's own place; `None` for a thing that floats alone, which has no home.
    pub home: Option<Rect>,
    pub released: bool,
    /// It floats whatever is under it: the modifier is held, or it is outside the window.
    pub floats: bool,
}

impl<P: Clone + Eq + Hash + Debug + Send + Sync + 'static> Renderer<'_, P> {
    /// Whether drags keep their target and start at home.
    pub(super) fn steady(&self) -> bool {
        self.style.target_hold > 0.0 || self.style.target_delay > 0.0
    }

    /// Where `drag` is taken to be, with `find` telling what a drop at a point would do.
    pub(super) fn aim(&self, ctx: &Context, drag: &Aimed<'_, P>, find: impl Fn(&Self, Pos2) -> Found<P>) -> Aim {
        if !self.steady() {
            return Aim::At(drag.pointer);
        }
        let key = self.id.with("aiming");
        let now = ctx.input(|i| i.time);
        // The landing at a point, and the place it opens.
        let look = |at: Pos2| match find(self, at) {
            Found::Home { .. } if drag.home.is_some() => (Landing::Home, None),
            Found::Home { .. } | Found::Float => (Landing::Float, None),
            Found::Drop { action, opens } => {
                let mut after = self.layout.clone();
                match after.apply_with_permissions(action.clone(), |p: &P| -> Permissions { self.permissions(p) }) {
                    Ok(_) => (Landing::Drop(after), opens.then_some(action)),
                    Err(_) => (Landing::Float, None),
                }
            }
        };
        let start = if drag.home.is_some() { Landing::Home } else { Landing::Float };
        let mut aiming = ctx.data(|d| d.get_temp::<Aiming<P>>(key)).filter(|aiming| aiming.drag == drag.key).unwrap_or_else(|| Aiming {
            drag: drag.key.clone(),
            shown: (start, drag.origin),
            waiting: None,
        });
        if drag.floats {
            aiming.shown = (Landing::Float, drag.pointer);
            aiming.waiting = None;
        } else {
            let hold = self.style.target_hold;
            // `landing` is found within the hold of the pointer.
            let near = |landing: &Landing<P>| {
                let mut points = vec![drag.pointer];
                if hold > 0.0 {
                    let diagonal = std::f32::consts::FRAC_1_SQRT_2;
                    for reach in [hold, hold * 0.5] {
                        for (x, y) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                            points.push(drag.pointer + vec2(x, y) * reach);
                            points.push(drag.pointer + vec2(x - y, x + y) * diagonal * reach);
                        }
                    }
                }
                points.into_iter().any(|at| look(at).0.same(landing))
            };
            // The middle of a body, whatever is open over it.
            let joins = !self.in_tab_strip(drag.pointer)
                && matches!(find(self, drag.pointer), Found::Drop { opens: false, .. } | Found::Home { joins: true });
            let holds = self.style.open_place_holds && !joins;
            let close = |rect: Option<Rect>| rect.is_some_and(|rect| rect.distance_to_pos(drag.pointer) <= hold);
            let unmoved = drag.home.is_some() && drag.pointer.distance(drag.origin) <= ctx.options(|o| o.input_options.max_click_dist);
            let kept = match &aiming.shown {
                // Floating keeps nothing: the first zone the pointer enters is taken.
                (Landing::Float, _) => false,
                (Landing::Home, _) => close(drag.home) || near(&Landing::Home),
                (landing, at) => {
                    let (own, action) = look(*at);
                    // Something else changed the layout under the drag: what was shown is gone.
                    own.same(landing) && ((holds && close(action.and_then(|action| self.result_rect(action, drag.members)))) || near(landing))
                }
            };
            let over = if unmoved {
                (Landing::Home, drag.origin)
            } else if kept {
                aiming.shown.clone()
            } else if let Some((landing, at, _)) = aiming.waiting.as_ref().filter(|(landing, ..)| near(landing)) {
                (landing.clone(), *at)
            } else {
                (look(drag.pointer).0, drag.pointer)
            };
            if drag.released {
                // What is previewed is where it lands. With no space open yet it lands where
                // the pointer is.
                if unmoved || !matches!(aiming.shown.0, Landing::Drop(_)) {
                    aiming.shown = over;
                }
                aiming.waiting = None;
            } else if over.0.same(&aiming.shown.0) {
                aiming.waiting = None;
            } else {
                let since = aiming.waiting.as_ref().filter(|(landing, ..)| landing.same(&over.0)).map_or(now, |(.., since)| *since);
                let left = f64::from(self.style.target_delay) - (now - since);
                // What floated has no place to wait in.
                if left <= 0.0 || (drag.home.is_none() && matches!(over.0, Landing::Float)) {
                    aiming.shown = over;
                    aiming.waiting = None;
                } else {
                    aiming.waiting = Some((over.0, over.1, since));
                    ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
                }
            }
        }
        let aim = match &aiming.shown {
            (Landing::Home, _) => Aim::Home,
            (Landing::Float, _) => Aim::Float,
            (Landing::Drop(_), at) => Aim::At(*at),
        };
        ctx.data_mut(|d| {
            if drag.released {
                d.remove::<Aiming<P>>(key);
            } else {
                d.insert_temp(key, aiming);
            }
        });
        aim
    }

    /// The point at the docked area's left or right edge that a drag is taken to be at
    /// ([`DockStyle::sides_reach_out`]): its pointer is past that edge, or, over no target, what
    /// it carries is. `rect` is where it would float, not held inside the area; `drag` is its
    /// first panel and where it was pressed.
    pub(super) fn side_reached(&self, ctx: &Context, drag: (&P, Pos2), rect: Rect, pointer: Pos2, over_none: bool) -> Option<Pos2> {
        let area = self.workspace;
        if !self.style.sides_reach_out || !usable(area) {
            return None;
        }
        // The sides it has been clear of, so that one picked up at a side does not go back there.
        let key = self.id.with("sides-clear");
        let before = ctx.data(|d| d.get_temp::<SidesClear<P>>(key)).filter(|before| before.drag.0 == *drag.0 && before.drag.1 == drag.1);
        let before = before.map_or([false; 2], |before| before.sides);
        let sides = [before[0] || rect.left() > area.left(), before[1] || rect.right() < area.right()];
        ctx.data_mut(|d| d.insert_temp(key, SidesClear { drag: (drag.0.clone(), drag.1), sides }));
        if !area.y_range().contains(pointer.y) {
            return None;
        }
        let inside = area.x_range().shrink(1.0);
        if !area.x_range().contains(pointer.x) {
            return Some(pos2(pointer.x.clamp(inside.min, inside.max), pointer.y));
        }
        let reaches = [sides[0] && rect.left() <= area.left(), sides[1] && rect.right() >= area.right()];
        match reaches {
            [true, false] if over_none => Some(pos2(inside.min, pointer.y)),
            [false, true] if over_none => Some(pos2(inside.max, pointer.y)),
            _ => None,
        }
    }

    /// Whether `panel` has no other tab in its group.
    pub(super) fn alone(&self, panel: &P) -> bool {
        match self.place(panel) {
            Some(place @ Place::Dock { .. }) => self.layout.group(place).is_some_and(|group| group.panels.len() == 1),
            Some(place) => match self.layout.node_of(place) {
                Some(Node::Tabs { panels, .. }) => panels.len() == 1,
                _ => false,
            },
            None => false,
        }
    }

    /// [`Self::aim`] of a tab drag.
    pub(super) fn aim_tab(&self, ctx: &Context, drag: &Drag<P>, pointer: Pos2, released: bool, floats: bool) -> Aim {
        let alone = self.alone(&drag.panel);
        // Its own strip and body take a tab that shares them, so only its tab is home.
        let home = if alone || !usable(drag.tab) { drag.source } else { drag.tab };
        let aimed = Aimed {
            key: (drag.panel.clone(), drag.origin),
            members: std::slice::from_ref(&drag.panel),
            pointer,
            origin: drag.origin,
            home: (!alone || !self.whole_window(&drag.panel)).then_some(home),
            released,
            floats,
        };
        self.aim(ctx, &aimed, |r, at| {
            if let Some((action, _)) = r.dock_tab_proposal(&drag.panel, at) {
                return action.map_or(Found::Home { joins: false }, |action| Found::Drop { action, opens: true });
            }
            match r.tab_proposal(&drag.panel, at) {
                Some(to) if !to.noop => Found::Drop {
                    opens: opens(&to.placement),
                    action: Action::Move { panel: drag.panel.clone(), anchor: to.anchor, placement: to.placement },
                },
                Some(to) => Found::Home { joins: !opens(&to.placement) },
                None => Found::Float,
            }
        })
    }

    /// [`Self::aim`] of a drag of a group, a column or a floating window. One that is to be
    /// canceled is at home.
    pub(super) fn aim_group(&self, ctx: &Context, drag: &GroupDrag<P>, input: &DragInput) -> Aim {
        let Some(pointer) = input.pointer.filter(|_| !input.escape && input.focused) else { return Aim::Home };
        let window = drag.gesture == GroupGesture::Window;
        let aimed = Aimed {
            key: (drag.panel.clone(), drag.origin),
            members: &drag.members,
            pointer,
            origin: drag.origin,
            home: (!self.looks_through(drag)).then_some(drag.source),
            released: !input.down,
            floats: input.command || (!window && !ctx.content_rect().contains(pointer)),
        };
        self.aim(ctx, &aimed, |r, at| {
            if let Some((action, _)) = r.dock_group_proposal(drag, at) {
                return action.map_or(Found::Home { joins: false }, |action| Found::Drop { action, opens: true });
            }
            match r.group_proposal(drag, at) {
                Some(to) if !to.noop => {
                    Found::Drop { opens: opens(&to.placement), action: group_action(drag, Target::At { anchor: to.anchor, placement: to.placement }) }
                }
                Some(_) => Found::Home { joins: false },
                None => Found::Float,
            }
        })
    }

    /// The drag went over another window: back in this one it starts from floating.
    #[cfg(feature = "native-windows")]
    pub(super) fn aim_elsewhere(&self, ctx: &Context) {
        ctx.data_mut(|d| {
            if let Some(mut aiming) = d.get_temp::<Aiming<P>>(self.id.with("aiming")) {
                aiming.shown.0 = Landing::Float;
                aiming.waiting = None;
                d.insert_temp(self.id.with("aiming"), aiming);
            }
        });
    }
}

/// Whether a drop at `placement` opens a place, rather than joining a group.
fn opens<P>(placement: &Placement<P>) -> bool {
    !matches!(placement, Placement::Tab { .. } | Placement::Split(Zone::Center))
}
