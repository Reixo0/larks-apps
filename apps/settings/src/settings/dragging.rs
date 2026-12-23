//! Rows put in order by dragging the handle at their side.

use gpui::{
    Context, DispatchPhase, Div, HitboxBehavior, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Stateful, TouchDragEvent, TouchPhase, canvas, div, prelude::*,
};
use larks_look::mobile::TOUCH;
use larks_look_gpui::{dp, solid};

use super::Settings;

/// The lists whose rows can be dragged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DragList {
    Languages,
    HomeMenu,
}

/// The row being dragged: its place, how many places there are and how far
/// apart, and where the finger started and is.
#[derive(Clone, Copy)]
pub(super) struct Drag {
    list: DragList,
    row: usize,
    count: usize,
    step: f32,
    start: f32,
    at: f32,
}

/// Where a dragged row came from, the place it is over, and how far it
/// moved.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Dragged {
    pub from: usize,
    pub to: usize,
    pub moved: f32,
}

impl Dragged {
    fn of(from: usize, moved: f32, count: usize, step: f32) -> Self {
        let last = count.saturating_sub(1) as f32;
        let to = (from as f32 + (moved / step).round()).clamp(0., last) as usize;
        Dragged { from, to, moved }
    }

    /// How far row `ix` is from its place meanwhile: the dragged one under
    /// the finger, those it passed a place aside.
    pub(super) fn shift(dragged: Option<Self>, ix: usize, step: f32) -> f32 {
        let Some(Dragged { from, to, moved }) = dragged else {
            return 0.;
        };
        if ix == from {
            moved
        } else if ix > from && ix <= to {
            -step
        } else if ix >= to && ix < from {
            step
        } else {
            0.
        }
    }
}

impl Settings {
    pub(super) fn drop_dragged(&mut self) {
        self.dragging = None;
    }

    /// The row of `list` being dragged, among `count` rows `step` apart.
    pub(super) fn dragged(&self, list: DragList, count: usize, step: f32) -> Option<Dragged> {
        let drag = self
            .dragging
            .filter(|drag| drag.list == list && drag.row < count)?;
        Some(Dragged::of(drag.row, drag.at - drag.start, count, step))
    }

    fn drag_to(&mut self, y: Pixels, done: bool, cx: &mut Context<Self>) {
        let Some(drag) = self.dragging.as_mut() else {
            return;
        };
        drag.at = f32::from(y);
        if done {
            let drag = *drag;
            self.dragging = None;
            let Dragged { from, to, .. } =
                Dragged::of(drag.row, drag.at - drag.start, drag.count, drag.step);
            if from != to {
                match drag.list {
                    DragList::Languages => self.move_language(from, to, cx),
                    DragList::HomeMenu => self.move_menu_row(from, to, cx),
                }
            }
        }
        cx.notify();
    }

    /// The handle row `row` of `count` is dragged by. A touch on it claims
    /// the drag, so the page does not scroll under the finger.
    pub(super) fn drag_handle(
        &self,
        list: DragList,
        (row, count): (usize, usize),
        step: f32,
        live: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let ink = solid(self.look.palette.secondary);
        // Gboard's has four lines, Lawnchair's two.
        let (lines, wide, apart) = match list {
            DragList::Languages => (4, 20., 3.),
            DragList::HomeMenu => (2, 16., 3.),
        };
        let lines = (0..lines).fold(
            div().w(dp(wide)).flex().flex_col().gap(dp(apart)),
            |lines, _| lines.child(div().h(dp(2.)).w_full().rounded_full().bg(ink)),
        );
        let handle = div()
            .id(("drag", row))
            .relative()
            .flex_none()
            .size(dp(TOUCH))
            .flex()
            .items_center()
            .justify_center()
            .child(lines);
        if !live {
            return handle;
        }
        let view = cx.weak_entity();
        handle.on_click(|_, _, cx| cx.stop_propagation()).child(
            canvas(
                |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
                move |_, hitbox, window, _| {
                    let start = {
                        move |this: &mut Settings, y: Pixels| {
                            this.dragging = Some(Drag {
                                list,
                                row,
                                count,
                                step,
                                start: f32::from(y),
                                at: f32::from(y),
                            });
                        }
                    };
                    let dragging = move |this: &Settings| {
                        this.dragging
                            .is_some_and(|drag| drag.list == list && drag.row == row)
                    };
                    let (touch_view, touch_hitbox) = (view.clone(), hitbox.clone());
                    window.on_mouse_event(move |event: &TouchDragEvent, phase, window, cx| {
                        if phase != DispatchPhase::Bubble {
                            return;
                        }
                        let started = event.phase == TouchPhase::Started;
                        if started && !touch_hitbox.is_hovered(window) {
                            return;
                        }
                        let done = matches!(event.phase, TouchPhase::Ended | TouchPhase::Cancelled);
                        let taken = touch_view.update(cx, |this, cx| {
                            if started {
                                start(this, event.position.y);
                            } else if !dragging(this) {
                                return false;
                            }
                            this.drag_to(event.position.y, done, cx);
                            true
                        });
                        if started && taken.unwrap_or(false) {
                            window.prevent_default();
                            cx.stop_propagation();
                        }
                    });
                    let down_view = view.clone();
                    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                        if phase.bubble()
                            && event.button == MouseButton::Left
                            && hitbox.is_hovered(window)
                        {
                            let _ = down_view.update(cx, |this, cx| {
                                start(this, event.position.y);
                                cx.notify();
                            });
                        }
                    });
                    let move_view = view.clone();
                    window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                        if phase.bubble() && event.pressed_button == Some(MouseButton::Left) {
                            let _ = move_view.update(cx, |this, cx| {
                                if dragging(this) {
                                    this.drag_to(event.position.y, false, cx);
                                }
                            });
                        }
                    });
                    let up_view = view.clone();
                    window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                        if phase.bubble() && event.button == MouseButton::Left {
                            let _ = up_view.update(cx, |this, cx| {
                                if dragging(this) {
                                    this.drag_to(event.position.y, true, cx);
                                }
                            });
                        }
                    });
                },
            )
            .absolute()
            .inset_0(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dragged_row_takes_the_place_it_is_over() {
        let down = Dragged::of(1, 130., 5, 60.);
        assert_eq!((down.from, down.to), (1, 3));
        let shifts: Vec<f32> = (0..5)
            .map(|ix| Dragged::shift(Some(down), ix, 60.))
            .collect();
        assert_eq!(shifts, [0., 130., -60., -60., 0.]);
        let up = Dragged::of(3, -500., 5, 60.);
        assert_eq!(up.to, 0);
        assert_eq!(Dragged::shift(Some(up), 0, 60.), 60.);
        assert_eq!(Dragged::shift(Some(up), 4, 60.), 0.);
        assert_eq!(Dragged::shift(None, 2, 60.), 0.);
    }
}
