//! Native GPUI desktop installer for Tetrad on Quad Cortex over USB.

mod text_field;
mod worker;

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use gpui::{
    App, Bounds, Context, ElementId, FocusHandle, KeyBinding, PathPromptOptions, SharedString,
    TitlebarOptions, Window, WindowBounds, WindowOptions, actions, div, prelude::*, px, rgb, rgba,
    size,
};
use tetrad_services::ssh::{PublicKeyInfo, validate_public_key};
use tetrad_services::updater::tetrad::Channel;

use crate::text_field::TextField;
use crate::worker::{
    DeviceKind, InstallRequest, JobPhase, SharedState, fmt_bytes, parse_keys_from_file,
    spawn_install, spawn_probe, spawn_release_refresh,
};

actions!(tetrad_installer, [CloseWindow, QuitApp]);

// Color palette grounded in Quad Cortex dark anodized aluminum + Tetrad update blue.
const BG: u32 = 0x121417;
const SURFACE: u32 = 0x1A1E24;
const WELL: u32 = 0x14171C;
const LINE: u32 = 0x2A313C;
const LINE_STRONG: u32 = 0x394251;
const INK: u32 = 0xECEFF4;
const MUTED: u32 = 0x8E99A8;
const ACCENT: u32 = 0x3B82F6;
const ACCENT_HOVER: u32 = 0x2563EB;
const AMBER: u32 = 0xE5A037;
const AMBER_BTN: u32 = 0xC78420;
const AMBER_TEXT: u32 = 0xF3D19B;
const OK: u32 = 0x38B87C;
const OK_TEXT: u32 = 0xB4EBD0;
const DANGER: u32 = 0xE05252;
const DANGER_TEXT: u32 = 0xF5B4B4;

struct InstallerApp {
    root_focus: FocusHandle,
    shared: Arc<Mutex<SharedState>>,
    channel: Channel,
    local_dir: Option<PathBuf>,
    staged_keys: Vec<PublicKeyInfo>,
    key_input: TextField,
    key_error: Option<String>,
    pw_input: TextField,
    pw_confirm: TextField,
    allow_untested: bool,
    auto_install: bool,
    local_error: Option<String>,
}

impl InstallerApp {
    fn new(cx: &mut Context<Self>) -> Self {
        let shared = Arc::new(Mutex::new(SharedState::default()));

        // Kick off initial USB probe and GitHub release check on startup.
        spawn_probe(Arc::clone(&shared));
        spawn_release_refresh(Arc::clone(&shared));

        // Poll shared worker state smoothly on GPUI's reactive loop so progress bars & logs stay
        // live without blocking the UI thread.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(120))
                    .await;
                let ok = this.update(cx, |_app, cx| cx.notify()).is_ok();
                if !ok {
                    break;
                }
            }
        })
        .detach();

        Self {
            root_focus: cx.focus_handle(),
            shared,
            channel: Channel::Stable,
            local_dir: None,
            staged_keys: Vec::new(),
            key_input: TextField::new(
                "ssh-key-input",
                "Paste ssh-ed25519 AAAA... or click Load .pub",
                false,
                4096,
                true,
                cx.focus_handle(),
            ),
            key_error: None,
            pw_input: TextField::new(
                "ssh-pw-input",
                "Leave blank for none",
                true,
                64,
                false,
                cx.focus_handle(),
            ),
            pw_confirm: TextField::new(
                "ssh-pw-confirm",
                "Repeat password",
                true,
                64,
                false,
                cx.focus_handle(),
            ),
            allow_untested: false,
            auto_install: true,
            local_error: None,
        }
    }

    fn snapshot(&self) -> SharedState {
        self.shared
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn add_key_from_input(&mut self, cx: &mut Context<Self>) {
        self.key_error = None;
        let raw = self.key_input.text().trim().to_owned();
        if raw.is_empty() {
            return;
        }
        match validate_public_key(&raw) {
            Ok(info) => {
                if !self.staged_keys.iter().any(|k| k.line == info.line) {
                    self.staged_keys.push(info);
                }
                self.key_input.clear();
            }
            Err(e) => self.key_error = Some(e.to_string()),
        }
        cx.notify();
    }

    fn pick_ssh_key_file(&mut self, cx: &mut Context<Self>) {
        self.key_error = None;
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Select SSH public key (.pub)".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                let _ = this.update(cx, |app, cx| {
                    if app.snapshot().job.phase == JobPhase::Running {
                        return;
                    }
                    for path in paths {
                        match parse_keys_from_file(&path) {
                            Ok(keys) => {
                                for info in keys {
                                    if !app.staged_keys.iter().any(|k| k.line == info.line) {
                                        app.staged_keys.push(info);
                                    }
                                }
                            }
                            Err(err) => app.key_error = Some(err),
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn pick_local_release_dir(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Select signed Tetrad release folder".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(mut paths))) = rx.await
                && let Some(dir) = paths.pop()
            {
                let _ = this.update(cx, |app, cx| {
                    if app.snapshot().job.phase == JobPhase::Running {
                        return;
                    }
                    app.local_dir = Some(dir);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn password_status(&self) -> (bool, String, u32) {
        let pw = self.pw_input.text();
        let cf = self.pw_confirm.text();
        if pw.is_empty() && cf.is_empty() {
            return (
                true,
                "Hashed locally to salted SHA-512 ($6$) before transfer. Never stored in plaintext."
                    .into(),
                MUTED,
            );
        }
        let len = pw.chars().count();
        if !(8..=64).contains(&len) {
            return (false, "Password must be 8 to 64 characters.".into(), DANGER);
        }
        if pw != cf {
            return (false, "Passwords do not match.".into(), DANGER);
        }
        (
            true,
            "Password ready (will be hashed locally to salted SHA-512).".into(),
            OK,
        )
    }

    fn start_install(&mut self, cx: &mut Context<Self>) {
        self.local_error = None;
        let (pw_ok, pw_msg, _) = self.password_status();
        if !pw_ok {
            self.local_error = Some(pw_msg);
            cx.notify();
            return;
        }
        let ssh_password = if self.pw_input.is_empty() {
            None
        } else {
            Some(self.pw_input.clone_secret())
        };
        // Clear plaintext password inputs from UI state as soon as the job begins.
        self.pw_input.clear();
        self.pw_confirm.clear();

        let req = InstallRequest {
            channel: self.channel,
            local_dir: self.local_dir.clone(),
            ssh_keys: self.staged_keys.clone(),
            ssh_password,
            allow_untested: self.allow_untested,
            auto_install: self.auto_install,
        };
        if let Err(err) = spawn_install(Arc::clone(&self.shared), req) {
            self.local_error = Some(err);
        }
        cx.notify();
    }
}

fn step_badge(num: &str) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .justify_center()
        .w(px(21.0))
        .h(px(21.0))
        .rounded(px(4.0))
        .bg(rgb(WELL))
        .border_1()
        .border_color(rgb(LINE_STRONG))
        .text_size(px(11.5))
        .text_color(rgb(MUTED))
        .child(num.to_owned())
}

fn small_button(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    disabled: bool,
) -> gpui::Stateful<gpui::Div> {
    let mut el = div()
        .id(ElementId::Name(id.into()))
        .px(px(10.0))
        .py(px(5.0))
        .rounded(px(5.0))
        .bg(rgb(WELL))
        .border_1()
        .border_color(rgb(LINE_STRONG))
        .text_size(px(12.0))
        .text_color(rgb(INK));
    if disabled {
        el = el.opacity(0.45);
    } else {
        el = el
            .cursor_pointer()
            .hover(|s| s.bg(rgb(0x232831)).border_color(rgb(0x4A5568)));
    }
    el.child(label.into())
}

fn kv_row(label: &str, value: String) -> impl IntoElement {
    div()
        .flex()
        .gap(px(12.0))
        .py(px(2.5))
        .child(
            div()
                .w(px(104.0))
                .flex_shrink_0()
                .text_size(px(12.5))
                .text_color(rgb(MUTED))
                .child(label.to_owned()),
        )
        .child(
            div()
                .flex_1()
                .text_size(px(12.5))
                .text_color(rgb(INK))
                .child(value),
        )
}

impl Render for InstallerApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.snapshot();
        let dev = &state.device;
        let rel = &state.releases;
        let job = &state.job;
        let running = job.phase == JobPhase::Running;
        let is_tetrad = dev.kind == DeviceKind::Tetrad;
        let is_nightly = self.channel == Channel::Nightly;

        let (pill_text, pill_dot, pill_border, pill_bg) = match dev.kind {
            DeviceKind::Stock => (
                format!(
                    "Stock CorOS {}",
                    dev.coros_version.as_deref().unwrap_or("?")
                ),
                rgb(OK),
                rgba(0x38B87C73),
                rgba(0x38B87C1D),
            ),
            DeviceKind::Tetrad => (
                format!("Tetrad {}", dev.tetrad_version.as_deref().unwrap_or("?")),
                rgb(OK),
                rgba(0x38B87C73),
                rgba(0x38B87C1D),
            ),
            DeviceKind::Probing => (
                "Checking USB...".into(),
                rgb(MUTED),
                rgba(0x2A313CFF),
                rgba(0x1A1E24FF),
            ),
            DeviceKind::None => (
                "Not connected".into(),
                rgb(DANGER),
                rgba(0xE0525273),
                rgba(0xE052521F),
            ),
        };

        let (conn_text, fw_text, hw_text, mode_text) = match dev.kind {
            DeviceKind::Stock => (
                "Connected over USB HID".into(),
                format!("CorOS {}", dev.coros_version.as_deref().unwrap_or("?")),
                dev.hardware.clone().unwrap_or_else(|| "Quad Cortex".into()),
                "First-time USB install (bootstrap)".into(),
            ),
            DeviceKind::Tetrad => (
                "Connected (Tetrad running)".into(),
                format!("Tetrad {}", dev.tetrad_version.as_deref().unwrap_or("?")),
                "Quad Cortex".into(),
                "USB update (TTRD)".into(),
            ),
            DeviceKind::Probing => (
                "Probing USB HID interface...".into(),
                "—".into(),
                "—".into(),
                "—".into(),
            ),
            DeviceKind::None => (
                dev.error
                    .clone()
                    .unwrap_or_else(|| "No Quad Cortex detected on USB".into()),
                "—".into(),
                "—".into(),
                "Connect USB and close Cortex Control".into(),
            ),
        };

        let stable_ver = if rel.checking {
            "Checking...".into()
        } else if let Some(s) = &rel.stable {
            format!("v{} ({})", s.version, fmt_bytes(s.total_bytes))
        } else {
            "Unavailable".into()
        };

        let nightly_ver = if rel.checking {
            "Checking...".into()
        } else if let Some(n) = &rel.nightly {
            let short = n.version.split('+').next().unwrap_or(&n.version);
            format!("{short} ({})", fmt_bytes(n.total_bytes))
        } else {
            "Unavailable".into()
        };

        let (pw_ok, pw_hint, pw_hint_color) = self.password_status();
        let can_install = !running && pw_ok;

        let pct: u64 = if job.bytes_total > 0 {
            job.bytes_sent
                .saturating_mul(100)
                .checked_div(job.bytes_total)
                .unwrap_or(0)
                .min(100)
        } else if job.phase == JobPhase::Done {
            100
        } else {
            0
        };

        let cta_label = if running {
            "Installing...".into()
        } else if is_tetrad {
            format!("Update Tetrad ({})", self.channel.name())
        } else {
            format!("Install Tetrad ({})", self.channel.name())
        };

        let steps = [
            (1u8, "Verify and load signed release"),
            (2u8, "Prepare USB package"),
            (3u8, "Transfer to Quad Cortex (~21 KiB/s)"),
            (4u8, "Stage and finish on unit"),
        ];

        div()
            .id("root")
            .track_focus(&self.root_focus)
            .on_action(|_: &CloseWindow, window, _| window.remove_window())
            .on_action(|_: &QuitApp, _, cx| cx.quit())
            .size_full()
            .bg(rgb(BG))
            .text_color(rgb(INK))
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .p(px(22.0))
            .gap(px(18.0))
            // Top bar
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .pb(px(14.0))
                    .border_b_1()
                    .border_color(rgb(LINE))
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap(px(12.0))
                            .child(
                                div()
                                    .text_size(px(19.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .child("Tetrad USB Installer"),
                            )
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .text_color(rgb(MUTED))
                                    .child("Signed release installer for Quad Cortex"),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .px(px(12.0))
                            .py(px(6.0))
                            .rounded(px(6.0))
                            .bg(pill_bg)
                            .border_1()
                            .border_color(pill_border)
                            .text_size(px(13.0))
                            .child(div().w(px(8.0)).h(px(8.0)).rounded_full().bg(pill_dot))
                            .child(pill_text),
                    ),
            )
            // Main 2-column workbench
            .child(
                div()
                    .flex()
                    .flex_1()
                    .gap(px(18.0))
                    .items_start()
                    // Left column: Setup & Controls
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w(px(460.0))
                            .gap(px(14.0))
                            // Panel 1: Quad Cortex
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(10.0))
                                    .p(px(16.0))
                                    .rounded(px(6.0))
                                    .bg(rgb(SURFACE))
                                    .border_1()
                                    .border_color(rgb(LINE))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(9.0))
                                                    .child(step_badge("1"))
                                                    .child(
                                                        div()
                                                            .text_size(px(14.5))
                                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                                            .child("Quad Cortex"),
                                                    ),
                                            )
                                            .child(
                                                small_button("probe-btn", "Check USB", running)
                                                    .when(!running, |el| {
                                                        el.on_click(cx.listener(|this, _, _, _| {
                                                            spawn_probe(Arc::clone(&this.shared));
                                                        }))
                                                    }),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .p(px(11.0))
                                            .rounded(px(5.0))
                                            .bg(rgb(WELL))
                                            .border_1()
                                            .border_color(rgb(LINE))
                                            .child(kv_row("Connection", conn_text))
                                            .child(kv_row("Firmware", fw_text))
                                            .child(kv_row("Hardware", hw_text))
                                            .child(kv_row("Install mode", mode_text)),
                                    )
                                    .when_some(dev.unsupported_reason.clone(), |el, reason| {
                                        el.child(
                                            div()
                                                .p(px(10.0))
                                                .rounded(px(5.0))
                                                .bg(rgba(0xE5A0371A))
                                                .border_1()
                                                .border_color(rgba(0xE5A03773))
                                                .text_size(px(12.5))
                                                .text_color(rgb(AMBER_TEXT))
                                                .child(reason),
                                        )
                                    })
                                    .when(dev.allow_untested_possible, |el| {
                                        let checked = self.allow_untested;
                                        el.child(
                                            div()
                                                .id("allow-untested-toggle")
                                                .flex()
                                                .items_center()
                                                .gap(px(8.0))
                                                .when(running, |el| el.opacity(0.45))
                                                .when(!running, |el| {
                                                    el.cursor_pointer().on_click(cx.listener(
                                                        |this, _, _, cx| {
                                                            this.allow_untested =
                                                                !this.allow_untested;
                                                            cx.notify();
                                                        },
                                                    ))
                                                })
                                                .child(checkbox_box(checked))
                                                .child(
                                                    div()
                                                        .text_size(px(12.5))
                                                        .text_color(rgb(MUTED))
                                                        .child("Continue on untested hardware revision"),
                                                ),
                                        )
                                    }),
                            )
                            // Panel 2: Release channel
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(10.0))
                                    .p(px(16.0))
                                    .rounded(px(6.0))
                                    .bg(rgb(SURFACE))
                                    .border_1()
                                    .border_color(rgb(LINE))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(9.0))
                                                    .child(step_badge("2"))
                                                    .child(
                                                        div()
                                                            .text_size(px(14.5))
                                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                                            .child("Release channel"),
                                                    ),
                                            )
                                            .child(
                                                small_button(
                                                    "refresh-rel-btn",
                                                    "Refresh releases",
                                                    running || rel.checking,
                                                )
                                                .when(!(running || rel.checking), |el| {
                                                    el.on_click(cx.listener(|this, _, _, _| {
                                                        spawn_release_refresh(Arc::clone(
                                                            &this.shared,
                                                        ));
                                                    }))
                                                }),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .gap(px(8.0))
                                            .child(
                                                div()
                                                    .id("ch-stable")
                                                    .flex_1()
                                                    .flex()
                                                    .flex_col()
                                                    .gap(px(3.0))
                                                    .p(px(11.0))
                                                    .rounded(px(5.0))
                                                    .bg(if !is_nightly {
                                                        rgba(0x3B82F61C)
                                                    } else {
                                                        rgba(0x14171CFF)
                                                    })
                                                    .border_1()
                                                    .border_color(if !is_nightly {
                                                        rgb(ACCENT)
                                                    } else {
                                                        rgb(LINE)
                                                    })
                                                    .when(running, |el| el.opacity(0.65))
                                                    .when(!running, |el| {
                                                        el.cursor_pointer().on_click(cx.listener(
                                                            |this, _, _, cx| {
                                                                this.channel = Channel::Stable;
                                                                cx.notify();
                                                            },
                                                        ))
                                                    })
                                                    .child(
                                                        div()
                                                            .text_size(px(13.5))
                                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                                            .child("Stable"),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_size(px(11.5))
                                                            .text_color(rgb(0xC9D2DF))
                                                            .child(stable_ver),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_size(px(12.0))
                                                            .text_color(rgb(MUTED))
                                                            .child("Tested releases for stage use"),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .id("ch-nightly")
                                                    .flex_1()
                                                    .flex()
                                                    .flex_col()
                                                    .gap(px(3.0))
                                                    .p(px(11.0))
                                                    .rounded(px(5.0))
                                                    .bg(if is_nightly {
                                                        rgba(0xE5A0371C)
                                                    } else {
                                                        rgba(0x14171CFF)
                                                    })
                                                    .border_1()
                                                    .border_color(if is_nightly {
                                                        rgb(AMBER)
                                                    } else {
                                                        rgb(LINE)
                                                    })
                                                    .when(running, |el| el.opacity(0.65))
                                                    .when(!running, |el| {
                                                        el.cursor_pointer().on_click(cx.listener(
                                                            |this, _, _, cx| {
                                                                this.channel = Channel::Nightly;
                                                                cx.notify();
                                                            },
                                                        ))
                                                    })
                                                    .child(
                                                        div()
                                                            .text_size(px(13.5))
                                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                                            .child("Nightly"),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_size(px(11.5))
                                                            .text_color(rgb(0xC9D2DF))
                                                            .child(nightly_ver),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_size(px(12.0))
                                                            .text_color(rgb(MUTED))
                                                            .child("Daily main build for testing"),
                                                    ),
                                            ),
                                    )
                                    .child(if let Some(err) = rel.error.as_ref().filter(|_| self.local_dir.is_none()) {
                                        div()
                                            .p(px(9.0))
                                            .rounded(px(5.0))
                                            .bg(rgba(0xE052521F))
                                            .border_1()
                                            .border_color(rgba(0xE0525273))
                                            .text_size(px(12.5))
                                            .text_color(rgb(DANGER_TEXT))
                                            .child(format!("Could not fetch GitHub releases: {err}"))
                                    } else if is_nightly {
                                        div()
                                            .p(px(9.0))
                                            .rounded(px(5.0))
                                            .bg(rgba(0xE5A0371A))
                                            .border_1()
                                            .border_color(rgba(0xE5A03773))
                                            .text_size(px(12.5))
                                            .text_color(rgb(AMBER_TEXT))
                                            .child("Nightly is an untested build from main. Do not use it on stage. The unit's update channel will be set to Nightly.")
                                    } else {
                                        div()
                                            .p(px(9.0))
                                            .rounded(px(5.0))
                                            .bg(rgb(WELL))
                                            .border_1()
                                            .border_color(rgb(LINE))
                                            .text_size(px(12.5))
                                            .text_color(rgb(MUTED))
                                            .child("Signed with the Tetrad Ed25519 release key. The unit's update channel will be set to Stable.")
                                    })
                                    // Local signed folder row
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .gap(px(8.0))
                                            .pt(px(8.0))
                                            .border_t_1()
                                            .border_color(rgb(LINE))
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w(px(0.0))
                                                    .text_size(px(12.0))
                                                    .text_color(rgb(MUTED))
                                                    .child(match &self.local_dir {
                                                        Some(p) => format!("Local signed folder: {}", p.display()),
                                                        None => "Or choose a local signed release folder (unsigned builds are CLI-only)".into(),
                                                    }),
                                            )
                                            .child(
                                                div()
                                                    .flex()
                                                    .gap(px(6.0))
                                                    .child(
                                                        small_button("pick-dir-btn", "Browse...", running)
                                                            .when(!running, |el| {
                                                                el.on_click(cx.listener(
                                                                    |this, _, _, cx| {
                                                                        this.pick_local_release_dir(
                                                                            cx,
                                                                        );
                                                                    },
                                                                ))
                                                            }),
                                                    )
                                                    .when(self.local_dir.is_some(), |el| {
                                                        el.child(
                                                            small_button("clear-dir-btn", "Clear", running)
                                                                .when(!running, |el| {
                                                                    el.on_click(cx.listener(
                                                                        |this, _, _, cx| {
                                                                            this.local_dir = None;
                                                                            cx.notify();
                                                                        },
                                                                    ))
                                                                }),
                                                        )
                                                    }),
                                            ),
                                    ),
                            )
                            // Panel 3: SSH pre-setup (hidden when unit already runs Tetrad)
                            .when(!is_tetrad, |col| {
                                let auto_checked = self.auto_install;
                                col.child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(10.0))
                                        .p(px(16.0))
                                        .rounded(px(6.0))
                                        .bg(rgb(SURFACE))
                                        .border_1()
                                        .border_color(rgb(LINE))
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .justify_between()
                                                .child(
                                                    div()
                                                        .flex()
                                                        .items_center()
                                                        .gap(px(9.0))
                                                        .child(step_badge("3"))
                                                        .child(
                                                            div()
                                                                .text_size(px(14.5))
                                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                                .child("SSH pre-setup (optional)"),
                                                        ),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(px(12.0))
                                                        .text_color(rgb(MUTED))
                                                        .child("Starts off on the unit"),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(12.5))
                                                .text_color(rgb(MUTED))
                                                .child("Pre-stage an SSH public key and/or root password during stock CorOS install. No port opens until you turn SSH on in Settings > Tetrad > SSH."),
                                        )
                                        // Public key input row
                                        .child(
                                            div()
                                                .flex()
                                                .flex_col()
                                                .gap(px(5.0))
                                                .child(
                                                    div()
                                                        .text_size(px(12.5))
                                                        .font_weight(gpui::FontWeight::MEDIUM)
                                                        .child("SSH public key (ed25519 recommended)"),
                                                )
                                                .child(
                                                    div()
                                                        .flex()
                                                        .items_center()
                                                        .gap(px(6.0))
                                                        .child(self.key_input.render(
                                                            window,
                                                            move |this, window, cx| {
                                                                if !running {
                                                                    this.key_input.focus.focus(window, cx);
                                                                    cx.notify();
                                                                }
                                                            },
                                                            move |this, ev, _, cx| {
                                                                if !running
                                                                    && this.key_input.handle_key_down(ev, cx)
                                                                {
                                                                    this.add_key_from_input(cx);
                                                                }
                                                            },
                                                            cx,
                                                        ))
                                                        .child(
                                                            small_button("add-key-btn", "Add", running)
                                                                .when(!running, |el| {
                                                                    el.on_click(cx.listener(
                                                                        |this, _, _, cx| {
                                                                            this.add_key_from_input(
                                                                                cx,
                                                                            );
                                                                        },
                                                                    ))
                                                                }),
                                                        )
                                                        .child(
                                                            small_button("load-pub-btn", "Load .pub...", running)
                                                                .when(!running, |el| {
                                                                    el.on_click(cx.listener(
                                                                        |this, _, _, cx| {
                                                                            this.pick_ssh_key_file(
                                                                                cx,
                                                                            );
                                                                        },
                                                                    ))
                                                                }),
                                                        ),
                                                )
                                                .when_some(self.key_error.clone(), |el, err| {
                                                    el.child(
                                                        div()
                                                            .text_size(px(12.0))
                                                            .text_color(rgb(DANGER))
                                                            .child(err),
                                                    )
                                                }),
                                        )
                                        // Staged keys list
                                        .when(!self.staged_keys.is_empty(), |el| {
                                            el.child(
                                                div().flex().flex_col().gap(px(6.0)).children(
                                                    self.staged_keys.iter().enumerate().map(|(idx, k)| {
                                                        let title = if k.comment.is_empty() {
                                                            k.algorithm.clone()
                                                        } else {
                                                            format!("{} ({})", k.comment, k.algorithm)
                                                        };
                                                        let fp = k.fingerprint.clone();
                                                        div()
                                                            .flex()
                                                            .items_center()
                                                            .justify_between()
                                                            .gap(px(8.0))
                                                            .p(px(8.0))
                                                            .rounded(px(5.0))
                                                            .bg(rgb(WELL))
                                                            .border_1()
                                                            .border_color(rgb(LINE))
                                                            .child(
                                                                div()
                                                                    .flex()
                                                                    .flex_col()
                                                                    .gap(px(2.0))
                                                                    .child(div().text_size(px(12.5)).child(title))
                                                                    .child(
                                                                        div()
                                                                            .text_size(px(11.5))
                                                                            .text_color(rgb(MUTED))
                                                                            .child(fp),
                                                                    ),
                                                            )
                                                            .child(
                                                                small_button(
                                                                    format!("rm-key-{idx}"),
                                                                    "Remove",
                                                                    running,
                                                                )
                                                                .when(!running, |el| {
                                                                    el.on_click(cx.listener(
                                                                        move |this, _, _, cx| {
                                                                            if idx < this.staged_keys.len() {
                                                                                this.staged_keys.remove(idx);
                                                                                cx.notify();
                                                                            }
                                                                        },
                                                                    ))
                                                                }),
                                                            )
                                                    }),
                                                ),
                                            )
                                        })
                                        // Password + Confirm row
                                        .child(
                                            div()
                                                .flex()
                                                .gap(px(10.0))
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .flex()
                                                        .flex_col()
                                                        .gap(px(4.0))
                                                        .child(
                                                            div()
                                                                .text_size(px(12.5))
                                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                                .child("SSH root password (8-64 chars)"),
                                                        )
                                                        .child(self.pw_input.render(
                                                            window,
                                                            move |this, window, cx| {
                                                                if !running {
                                                                    this.pw_input.focus.focus(window, cx);
                                                                    cx.notify();
                                                                }
                                                            },
                                                            move |this, ev, window, cx| {
                                                                if running {
                                                                    return;
                                                                }
                                                                if ev.keystroke.key == "tab" {
                                                                    this.pw_confirm.focus.focus(window, cx);
                                                                    cx.notify();
                                                                } else {
                                                                    this.pw_input.handle_key_down(ev, cx);
                                                                }
                                                            },
                                                            cx,
                                                        )),
                                                )
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .flex()
                                                        .flex_col()
                                                        .gap(px(4.0))
                                                        .child(
                                                            div()
                                                                .text_size(px(12.5))
                                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                                .child("Confirm password"),
                                                        )
                                                        .child(self.pw_confirm.render(
                                                            window,
                                                            move |this, window, cx| {
                                                                if !running {
                                                                    this.pw_confirm.focus.focus(window, cx);
                                                                    cx.notify();
                                                                }
                                                            },
                                                            move |this, ev, _, cx| {
                                                                if !running {
                                                                    this.pw_confirm.handle_key_down(ev, cx);
                                                                }
                                                            },
                                                            cx,
                                                        )),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(12.0))
                                                .text_color(rgb(pw_hint_color))
                                                .child(pw_hint),
                                        )
                                        .child(
                                            div()
                                                .id("auto-install-toggle")
                                                .flex()
                                                .items_center()
                                                .gap(px(8.0))
                                                .when(running, |el| el.opacity(0.45))
                                                .when(!running, |el| {
                                                    el.cursor_pointer().on_click(cx.listener(
                                                        |this, _, _, cx| {
                                                            this.auto_install = !this.auto_install;
                                                            cx.notify();
                                                        },
                                                    ))
                                                })
                                                .child(checkbox_box(auto_checked))
                                                .child(
                                                    div()
                                                        .text_size(px(12.5))
                                                        .text_color(rgb(MUTED))
                                                        .child("Start the unit's installer automatically after transfer"),
                                                ),
                                        ),
                                )
                            }),
                    )
                    // Right column: Install progress & log
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .w(px(380.0))
                            .flex_shrink_0()
                            .p(px(16.0))
                            .gap(px(12.0))
                            .rounded(px(6.0))
                            .bg(rgb(SURFACE))
                            .border_1()
                            .border_color(rgb(LINE))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .text_size(px(14.5))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .child("Install progress"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .text_color(rgb(OK))
                                            .child("Ed25519 verified"),
                                    ),
                            )
                            // Step list
                            .child(
                                div().flex().flex_col().gap(px(7.0)).children(steps.into_iter().map(
                                    |(idx, text)| {
                                        let is_done =
                                            job.phase == JobPhase::Done || idx < job.step_index;
                                        let is_active =
                                            job.phase == JobPhase::Running && idx == job.step_index;
                                        let is_err =
                                            job.phase == JobPhase::Error && idx == job.step_index;
                                        let (fg, dot_border) = if is_done {
                                            (rgb(OK), rgb(OK))
                                        } else if is_err {
                                            (rgb(DANGER), rgb(DANGER))
                                        } else if is_active {
                                            (rgb(INK), rgb(ACCENT))
                                        } else {
                                            (rgb(MUTED), rgb(LINE_STRONG))
                                        };
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(9.0))
                                            .text_size(px(13.0))
                                            .text_color(fg)
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .w(px(18.0))
                                                    .h(px(18.0))
                                                    .rounded_full()
                                                    .border_1()
                                                    .border_color(dot_border)
                                                    .text_size(px(10.5))
                                                    .child(idx.to_string()),
                                            )
                                            .child(text)
                                    },
                                )),
                            )
                            // Primary action button
                            .child({
                                let (bg, hover_bg, fg) = if is_nightly {
                                    (rgb(AMBER_BTN), rgb(AMBER), rgb(BG))
                                } else {
                                    (rgb(ACCENT), rgb(ACCENT_HOVER), rgb(0xFFFFFF))
                                };
                                let mut btn = div()
                                    .id("install-btn")
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .w_full()
                                    .py(px(10.0))
                                    .rounded(px(5.0))
                                    .bg(bg)
                                    .text_size(px(14.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(fg)
                                    .child(cta_label);
                                if can_install {
                                    btn = btn
                                        .cursor_pointer()
                                        .hover(move |s| s.bg(hover_bg))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.start_install(cx);
                                        }));
                                } else {
                                    btn = btn.opacity(0.45);
                                }
                                btn
                            })
                            // Progress bar + meta
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(5.0))
                                    .child(
                                        div()
                                            .w_full()
                                            .h(px(8.0))
                                            .rounded(px(4.0))
                                            .bg(rgb(WELL))
                                            .border_1()
                                            .border_color(rgb(LINE))
                                            .overflow_hidden()
                                            .child(
                                                div()
                                                    .h_full()
                                                    .w(gpui::relative(pct as f32 / 100.0))
                                                    .bg(if job.phase == JobPhase::Done {
                                                        rgb(OK)
                                                    } else if is_nightly {
                                                        rgb(AMBER)
                                                    } else {
                                                        rgb(ACCENT)
                                                    }),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .justify_between()
                                            .text_size(px(11.5))
                                            .text_color(rgb(MUTED))
                                            .child(job.step.clone())
                                            .child(if job.bytes_total > 0 {
                                                format!(
                                                    "{} / {} ({pct}%)",
                                                    fmt_bytes(job.bytes_sent),
                                                    fmt_bytes(job.bytes_total)
                                                )
                                            } else {
                                                format!("{pct}%")
                                            }),
                                    ),
                            )
                            // Outcome or error banner
                            .when_some(
                                self.local_error.clone().or_else(|| job.error.clone()),
                                |el, err| {
                                    el.child(
                                        div()
                                            .p(px(10.0))
                                            .rounded(px(5.0))
                                            .bg(rgba(0xE052521F))
                                            .border_1()
                                            .border_color(rgba(0xE0525273))
                                            .text_size(px(12.5))
                                            .text_color(rgb(DANGER_TEXT))
                                            .child(err),
                                    )
                                },
                            )
                            .when_some(job.result.clone(), |el, msg| {
                                el.child(
                                    div()
                                        .p(px(10.0))
                                        .rounded(px(5.0))
                                        .bg(rgba(0x38B87C1D))
                                        .border_1()
                                        .border_color(rgba(0x38B87C73))
                                        .text_size(px(12.5))
                                        .text_color(rgb(OK_TEXT))
                                        .child(msg),
                                )
                            })
                            // Activity log
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .text_size(px(12.5))
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .child("Activity log"),
                                    )
                                    .child(
                                        div()
                                            .id("activity-log")
                                            .h(px(200.0))
                                            .p(px(10.0))
                                            .rounded(px(5.0))
                                            .bg(rgb(WELL))
                                            .border_1()
                                            .border_color(rgb(LINE))
                                            .overflow_y_scroll()
                                            .flex()
                                            .flex_col()
                                            .gap(px(3.0))
                                            .children(job.logs.iter().map(|line| {
                                                div()
                                                    .text_size(px(11.5))
                                                    .text_color(rgb(0xC4CDD9))
                                                    .child(line.clone())
                                            })),
                                    ),
                            ),
                    ),
            )
    }
}

fn checkbox_box(checked: bool) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .justify_center()
        .w(px(16.0))
        .h(px(16.0))
        .rounded(px(3.0))
        .bg(if checked { rgb(ACCENT) } else { rgb(WELL) })
        .border_1()
        .border_color(if checked {
            rgb(ACCENT)
        } else {
            rgb(LINE_STRONG)
        })
        .text_size(px(11.0))
        .text_color(rgb(0xFFFFFF))
        .child(if checked { "✓" } else { "" })
}

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        cx.bind_keys([
            KeyBinding::new("cmd-w", CloseWindow, None),
            KeyBinding::new("cmd-q", QuitApp, None),
            KeyBinding::new("ctrl-q", QuitApp, None),
        ]);
        cx.on_window_closed(|cx, _window_id| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let bounds = Bounds::centered(None, size(px(1040.0), px(780.0)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Tetrad USB Installer".into()),
                    appears_transparent: false,
                    traffic_light_position: None,
                }),
                ..Default::default()
            },
            |window, cx| {
                cx.activate(true);
                cx.new(|cx| {
                    let app = InstallerApp::new(cx);
                    app.root_focus.focus(window, cx);
                    app
                })
            },
        )
        .expect("open Tetrad USB Installer window");
    });
}
