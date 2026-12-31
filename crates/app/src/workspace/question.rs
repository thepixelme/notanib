//! A question before something that can't be undone. It lies over everything
//! until it is answered.

use super::options::shade;
use super::*;
use gpui::{BoxShadow, MouseButton, hsla};

type Act = Rc<dyn Fn(&mut Workspace, &mut Window, &mut Context<Workspace>)>;

#[derive(Clone)]
pub(super) struct Question {
    pub title: SharedString,
    pub says: SharedString,
    /// What the button that does it is called.
    pub yes: &'static str,
    pub act: Act,
}

pub(super) struct Questions {
    now: Option<Question>,
    there: There<Question>,
    /// No and yes.
    focus: [FocusHandle; 2],
    back: Option<WeakFocusHandle>,
}

impl Questions {
    pub fn new(cx: &mut App) -> Self {
        Self {
            now: None,
            there: There::default(),
            focus: [cx.focus_handle(), cx.focus_handle()],
            back: None,
        }
    }

    #[cfg(test)]
    pub fn asked(&self) -> Option<(&str, &str)> {
        let now = self.now.as_ref()?;
        Some((&now.title, &now.says))
    }
}

/// A button with a ground of its own, for the one thing that is asked about.
pub(super) fn filled(
    id: &'static str,
    label: &'static str,
    theme: Theme,
) -> gpui::Stateful<gpui::Div> {
    let el = div()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .tab_index(0)
        .flex()
        .flex_none()
        .items_center()
        .h(px(34.))
        .px(px(13.))
        .rounded(px(7.))
        .bg(theme.accent)
        .text_color(theme.paper)
        .whitespace_nowrap()
        .cursor_pointer()
        .child(glow(gpui::white().opacity(0.12), 7., RING))
        .on_mouse_down(MouseButton::Left, |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
        })
        .child(label);
    // The accent is its ground, so the ring is another colour.
    focus_ring(el, theme).focus_visible(|el| el.border_color(theme.ink))
}

impl Workspace {
    pub(super) fn ask_first(
        &mut self,
        question: Question,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_menu(window, cx);
        self.questions.back = window.focused(cx).map(|focus| focus.downgrade());
        self.questions.now = Some(question);
        // Return says no, until yes is chosen.
        window.focus(&self.questions.focus[0].clone(), cx);
        cx.notify();
    }

    pub(super) fn is_asking(&self) -> bool {
        self.questions.now.is_some()
    }

    fn settle_question(&mut self, yes: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(question) = self.questions.now.take() else {
            return;
        };
        let back = self.questions.back.take().and_then(|back| back.upgrade());
        match back {
            Some(back) => window.focus(&back, cx),
            None => self.focus_note(window, cx),
        }
        if yes {
            (question.act)(self, window, cx);
        }
        cx.notify();
    }

    pub(super) fn answer_no(&mut self, _: &AnswerNo, window: &mut Window, cx: &mut Context<Self>) {
        self.settle_question(false, window, cx);
    }

    #[cfg(test)]
    pub(super) fn answer_yes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settle_question(true, window, cx);
    }

    /// There are two answers, and Tab goes from one to the other.
    pub(super) fn next_answer(
        &mut self,
        _: &NextAnswer,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let on = self.questions.focus[0].is_focused(window);
        window.focus(&self.questions.focus[usize::from(on)].clone(), cx);
    }

    pub(super) fn question(
        &mut self,
        theme: Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        // A shortcut may have taken the keyboard elsewhere. That is a no.
        let mut focus = self.questions.focus.iter();
        if self.questions.now.is_some() && !focus.any(|focus| focus.is_focused(window)) {
            self.questions.now = None;
        }
        let now = self.questions.now.clone();
        let seen = self.questions.there.follow(now, motion::PANEL, window, cx);
        let (question, part, live) = seen?;
        let [no, yes] = self.questions.focus.clone();
        let shadow: Vec<BoxShadow> = vec![
            shade(hsla(0., 0., 0., 0.2), 14., 40., 0.),
            shade(hsla(0., 0., 0., 0.1), 2., 6., 0.),
        ];
        let cancel = title_bar::press("answer-no", "Cancel", theme)
            .track_focus(&no)
            .h(px(34.))
            .px(px(9.))
            .child("Cancel")
            .on_click(cx.listener(|this, _, window, cx| this.settle_question(false, window, cx)));
        let act = filled("answer-yes", question.yes, theme)
            .track_focus(&yes)
            .on_click(cx.listener(|this, _, window, cx| this.settle_question(true, window, cx)));
        let sheet = div()
            .id("question")
            .role(Role::AlertDialog)
            .aria_label(question.title.clone())
            .aria_description(question.says.clone())
            .occlude()
            .relative()
            .top(px(14. * (1. - part)))
            .w(px(430.))
            .max_w_full()
            .px(px(24.))
            .pt(px(24.))
            .pb(px(20.))
            .rounded(px(12.))
            .bg(theme.paper)
            .when_some(theme.edge, |el, edge| el.border_1().border_color(edge))
            .shadow(shadow)
            .font(Typography::get(cx).text)
            .text_size(px(16.))
            .line_height(px(22.))
            .text_color(theme.ink)
            .child(
                div()
                    .mb(px(8.))
                    .text_size(px(21.))
                    .line_height(px(28.))
                    .child(question.title.clone()),
            )
            .child(
                div()
                    .mb(px(20.))
                    .text_color(theme.soft)
                    .child(question.says.clone()),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(10.))
                    .child(cancel)
                    .child(act),
            );
        let ground = div()
            .id("question-ground")
            .key_context("Question")
            .on_action(cx.listener(Self::answer_no))
            .on_action(cx.listener(Self::next_answer))
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .px(px(20.))
            .bg(hsla(
                0.05,
                0.3,
                0.06,
                if theme.paper.l > 0.5 { 0.28 } else { 0.55 },
            ))
            .opacity(solid(part, live))
            .when(live, |el| {
                el.occlude().on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        window.prevent_default();
                        cx.stop_propagation();
                        this.settle_question(false, window, cx);
                    }),
                )
            })
            .child(sheet);
        let el = unless(live, ground);
        Some(gpui::deferred(el).with_priority(2).into_any_element())
    }
}
