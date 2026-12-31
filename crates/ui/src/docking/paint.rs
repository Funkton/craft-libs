//! What a host may paint in place of the stock look: the feedback of a drag
//! ([`super::DockContent::paint_drag_ghost`], [`super::DockContent::paint_drop_preview`]) and the
//! chrome of groups and floating windows ([`super::DockContent::paint_chrome`]). Each hook is
//! called where the stock painting would be done and returns true when the host painted instead.

use egui::Rect;

/// What follows the pointer of a drag.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct DragGhost<'a, P> {
    /// Where it is this frame: a tab at its own size, a group or column at the size it would
    /// float at. Both are held where the pointer took hold of them.
    pub rect: Rect,
    /// The panels dragged, in the order of their tabs.
    pub panels: &'a [P],
    /// A whole group or column is dragged, not one tab.
    pub group: bool,
}

/// One part of the preview of a drop.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct DropPreview {
    /// Where it is this frame, on its way to `place` ([`super::DockStyle::preview_animation_time`]).
    pub rect: Rect,
    /// Where it comes to rest.
    pub place: Rect,
    pub kind: DropKind,
}

/// Which part of a drop's preview a [`DropPreview`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum DropKind {
    /// The place the moved panels would take.
    Space,
    /// The group they would join as tabs.
    Join,
    /// Their own place: the drop would change nothing. It is left empty when nothing else is
    /// there. Only a drag that starts at home has it ([`super::DockStyle::target_hold`]).
    Home,
    /// The line at a tab's place in a strip.
    Tab,
    /// The line along an edge where a drop that shows no place would go.
    Line,
    /// Where they would float. The stock look paints none for a group, whose ghost shows it.
    Float,
}

/// A part of the chrome of a group or a floating window, for
/// [`super::DockContent::paint_chrome`]. `floating` tells a part in a floating window from one in
/// the docked layout.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub enum ChromePart<'a, P> {
    /// The strip behind a group's tabs, from one side of the group to the other.
    TabStrip { rect: Rect, active: &'a P, floating: bool },
    /// A tab's background, in `strip`. Its label and × are painted over it.
    Tab { rect: Rect, strip: Rect, panel: &'a P, active: bool, hovered: bool, floating: bool },
    /// The background of a panel's body.
    Body { rect: Rect, panel: &'a P, floating: bool },
    /// The line around a group, painted after its tabs and body.
    GroupBorder { rect: Rect, active: &'a P, floating: bool },
    /// An in-window floating window's background, painted before anything in it. The painter
    /// reaches outside the window, for a shadow.
    WindowBackground { rect: Rect, panel: &'a P },
    /// Its title bar, without the ×. `window` is the whole window.
    WindowTitle { rect: Rect, window: Rect, panel: &'a P },
    /// The × on its title bar, in the square that takes the click.
    WindowClose { rect: Rect, panel: &'a P, hovered: bool, held: bool },
    /// Its outline, painted after everything in it. `resizable` when its edges take a drag, and
    /// `corner` when the pointer or the keyboard is on the bottom right corner's handle.
    WindowOutline { rect: Rect, panel: &'a P, resizable: bool, corner: bool },
    /// [D] The bar above a dock column, with [`super::DockStyle::column_bar_toggles`]. `left` when
    /// its arrows point left, the way the column goes when the bar is clicked. `iconic` over icons,
    /// which have no border of their own under it. `lit` under the pointer or with the keyboard,
    /// `held` while pressed.
    ColumnBar { rect: Rect, panel: &'a P, iconic: bool, left: bool, lit: bool, held: bool },
}
