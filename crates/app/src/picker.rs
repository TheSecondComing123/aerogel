// The lists that open beside the mic and camera buttons.
use call::Choice;
use gpui::{
    Anchor, Context, Div, FontWeight, IntoElement, MouseButton, Rgba, Stateful, Window, anchored,
    deferred, div, point, prelude::*, px,
};

use crate::theme::Edge;
use crate::{Device, Stage, icon};

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Mic,
    Camera,
}

pub struct Picker {
    kind: Kind,
    /// None until the call answers.
    choices: Option<Vec<Choice>>,
}

impl Picker {
    pub fn fill(&mut self, mics: Vec<Choice>, cameras: Vec<Choice>) {
        self.choices = Some(match self.kind {
            Kind::Mic => mics,
            Kind::Camera => cameras,
        });
    }
}

impl Stage {
    fn pick(&mut self, kind: Kind, id: String) {
        // One that couldn't be used gets a fresh start with the new device.
        let revive = |device| match device {
            Device::Unavailable => Device::On,
            device => device,
        };
        match kind {
            Kind::Mic => {
                self.call.use_mic(id.clone());
                self.join.mic_device = Some(id);
            }
            Kind::Camera => {
                self.call.use_camera(id.clone());
                self.join.camera_device = Some(id);
                self.camera = revive(self.camera);
                self.call.set_camera(self.camera == Device::On);
            }
        }
        self.picker = None;
    }

    /// The button with an arrow after it that opens the list.
    pub fn with_picker(
        &self,
        kind: Kind,
        button: Stateful<Div>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = &self.theme;
        let id = match kind {
            Kind::Mic => "pick mic",
            Kind::Camera => "pick camera",
        };
        let arrow = div()
            .id(id)
            .px(px(6.))
            .py(px(8.))
            .rounded(px(5.))
            .cursor_pointer()
            .hover(|arrow| arrow.bg(Rgba { a: 0.08, ..theme.ink }))
            .child(icon(icon::CARET, theme.text - 1., theme.ink))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.picker = Some(Picker { kind, choices: None });
                this.call.list_devices();
                cx.notify();
            }));
        let open = self.picker.as_ref().filter(|picker| picker.kind == kind);
        let choices = open.and_then(|picker| picker.choices.as_ref());
        div()
            .relative()
            .flex()
            .items_center()
            .child(button)
            .child(arrow)
            .children(choices.map(|choices| {
                // Under the list, over the rest: a click anywhere else only closes it.
                let backdrop = div()
                    .size_full()
                    .occlude()
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                        this.picker = None;
                        cx.notify();
                    }));
                let backdrop = anchored()
                    .position(point(px(0.), px(0.)))
                    .child(div().w(window.viewport_size().width).h(window.viewport_size().height).child(backdrop));
                let (spot, corner) = match theme.bar_at {
                    Edge::Bottom => (div().top(px(-6.)), Anchor::BottomLeft),
                    Edge::Top => (div().bottom(px(-6.)), Anchor::TopLeft),
                };
                let list = anchored()
                    .anchor(corner)
                    .snap_to_window_with_margin(px(8.))
                    .child(self.list(kind, choices, cx));
                spot.absolute()
                    .left_0()
                    .child(deferred(backdrop))
                    .child(deferred(list).priority(1))
            }))
    }

    fn list(&self, kind: Kind, choices: &[Choice], cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        let none = match kind {
            Kind::Mic => "no microphones found",
            Kind::Camera => "no cameras found",
        };
        div()
            .occlude()
            .p(px(4.))
            .rounded(px(6.))
            .border_1()
            .border_color(Rgba { a: 0.14, ..theme.ink })
            .bg(theme.base)
            .font_family(theme.font.clone())
            .font_weight(FontWeight(theme.weight))
            .text_size(px(theme.text))
            .text_color(theme.ink)
            .when(choices.is_empty(), |list| {
                list.child(div().px(px(8.)).py(px(5.)).text_color(theme.quiet).child(none))
            })
            .children(choices.iter().enumerate().map(|(i, choice)| {
                let id = choice.id.clone();
                div()
                    .id(i)
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .pl(px(8.))
                    .pr(px(14.))
                    .py(px(5.))
                    .rounded(px(4.))
                    .cursor_pointer()
                    .hover(|row| row.bg(Rgba { a: 0.08, ..theme.ink }))
                    .child(div().size(px(theme.text)).when(choice.used, |mark| {
                        mark.child(icon(icon::CHECK, theme.text, theme.accent))
                    }))
                    .child(choice.name.clone())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.pick(kind, id.clone());
                        cx.notify();
                    }))
            }))
    }
}
