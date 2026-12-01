//! Minimal GPUI single-line text and masked password input field.
//!
//! Uses `Zeroizing<String>` internally so secret password buffers are wiped from memory on clear
//! or drop.

use gpui::{
    Context, ElementId, FocusHandle, KeyDownEvent, SharedString, Window, div, prelude::*, px, rgb,
};
use zeroize::Zeroizing;

pub struct TextField {
    pub id: SharedString,
    pub focus: FocusHandle,
    value: Zeroizing<String>,
    pub placeholder: SharedString,
    pub secret: bool,
    pub max_len: usize,
    pub monospace: bool,
}

impl TextField {
    pub fn new(
        id: impl Into<SharedString>,
        placeholder: impl Into<SharedString>,
        secret: bool,
        max_len: usize,
        monospace: bool,
        focus: FocusHandle,
    ) -> Self {
        Self {
            id: id.into(),
            focus,
            value: Zeroizing::new(String::new()),
            placeholder: placeholder.into(),
            secret,
            max_len,
            monospace,
        }
    }

    pub fn text(&self) -> &str {
        self.value.as_str()
    }

    pub fn clone_secret(&self) -> Zeroizing<String> {
        Zeroizing::new(self.value.as_str().to_owned())
    }

    pub fn is_empty(&self) -> bool {
        self.value.is_empty()
    }

    pub fn clear(&mut self) {
        self.value = Zeroizing::new(String::new());
    }

    pub fn push_str(&mut self, s: &str) {
        for ch in s.chars() {
            if ch.is_control() {
                continue;
            }
            if self.value.chars().count() >= self.max_len {
                break;
            }
            self.value.push(ch);
        }
    }

    /// Handles keyboard input on this field. Returns `true` if Enter was pressed.
    pub fn handle_key_down<V: 'static>(
        &mut self,
        event: &KeyDownEvent,
        cx: &mut Context<V>,
    ) -> bool {
        let ks = &event.keystroke;
        let cmd_or_ctrl = ks.modifiers.control || ks.modifiers.platform;

        if cmd_or_ctrl && ks.key.eq_ignore_ascii_case("v") {
            if let Some(pasted) = cx.read_from_clipboard().and_then(|item| item.text()) {
                let first_line = pasted.lines().next().unwrap_or("");
                self.push_str(first_line);
                cx.notify();
            }
            return false;
        }
        if cmd_or_ctrl && (ks.key.eq_ignore_ascii_case("u") || ks.key.eq_ignore_ascii_case("a")) {
            if ks.key.eq_ignore_ascii_case("u") {
                self.clear();
                cx.notify();
            }
            return false;
        }
        if ks.key == "enter" {
            return true;
        }
        if ks.key == "backspace" {
            self.value.pop();
            cx.notify();
            return false;
        }
        if ks.key == "escape" {
            return false;
        }
        if !cmd_or_ctrl
            && !ks.modifiers.alt
            && let Some(ch_str) = &ks.key_char
        {
            self.push_str(ch_str);
            cx.notify();
        }
        false
    }

    pub fn render<V: 'static>(
        &self,
        window: &Window,
        on_focus: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static,
        on_key: impl Fn(&mut V, &KeyDownEvent, &mut Window, &mut Context<V>) + 'static,
        cx: &Context<V>,
    ) -> impl IntoElement {
        let focused = self.focus.is_focused(window);
        let display: SharedString = if self.value.is_empty() {
            self.placeholder.clone()
        } else if self.secret {
            "•".repeat(self.value.chars().count()).into()
        } else {
            let s = self.value.as_str();
            if s.chars().count() > 54 {
                let tail: String = s
                    .chars()
                    .rev()
                    .take(53)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .collect();
                format!("…{tail}").into()
            } else {
                s.to_owned().into()
            }
        };

        let text_color = if self.value.is_empty() {
            rgb(0x6E7887)
        } else {
            rgb(0xECEFF4)
        };
        let border_color = if focused {
            rgb(0x3B82F6)
        } else {
            rgb(0x2A313C)
        };

        div()
            .id(ElementId::Name(self.id.clone()))
            .track_focus(&self.focus)
            .flex_1()
            .min_w(px(0.0))
            .px(px(10.0))
            .py(px(7.0))
            .rounded(px(5.0))
            .bg(rgb(0x14171C))
            .border_1()
            .border_color(border_color)
            .text_size(px(if self.monospace { 12.0 } else { 13.0 }))
            .text_color(text_color)
            .overflow_hidden()
            .cursor_text()
            .on_click(cx.listener(move |this, _, window, cx| {
                on_focus(this, window, cx);
            }))
            .on_key_down(cx.listener(on_key))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(1.0))
                    .child(display)
                    .when(focused, |el| {
                        el.child(div().w(px(1.5)).h(px(14.0)).bg(rgb(0x3B82F6)))
                    }),
            )
    }
}
