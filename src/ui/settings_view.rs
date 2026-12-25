use super::*;

impl Desktop {
    fn general(&self, cx: &mut Context<Self>) -> Div {
        let mut content = div().flex().flex_col().gap_6();
        if !self.reader.snapshot().model_ready {
            let paths = self.reader.assets_for_voice(self.settings.speech.voice);
            let downloading = self
                .downloading
                .as_ref()
                .filter(|progress| progress.model == paths.model);
            let installed = paths.ready();
            let is_downloading = downloading.is_some();
            let status = if let Some(progress) = downloading {
                let (done, total) = (progress.done, progress.total);
                format!("Downloading voices · {}%", done * 100 / total.max(1))
            } else if installed {
                "Loading voices…".into()
            } else {
                "Voices not installed".into()
            };
            content = content.child(
                group().child(
                    row(&status).border_b_0().child(
                        button(
                            "download",
                            if downloading.is_some() {
                                "Cancel"
                            } else if installed {
                                "Load voices"
                            } else {
                                "Download voices"
                            },
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !is_downloading && installed {
                                this.reader.retry_load();
                            } else {
                                this.download(cx);
                            }
                        })),
                    ),
                ),
            );
        }
        content = content.child(shortcuts::panel(
            native::activation_key(),
            self.settings.activation_key,
            cx.listener(
                |this, preference: &infotransfer::activation::KeyPreference, _, cx| {
                    this.cancel_capture();
                    this.settings.activation_key = *preference;
                    native::configure_activation(*preference);
                    this.writer.save(&this.settings);
                    cx.notify();
                },
            ),
        ));
        if self.settings.activation_key == infotransfer::activation::KeyPreference::Fn
            && !native::fn_unassigned()
        {
            content =
                content.child(div().text_size(px(12.)).text_color(rgb(WARNING)).child(
                    "Fn may be assigned in macOS. Choose right Option to avoid a conflict.",
                ));
        }
        let allowed = native::ax_trusted();
        let access = group().child(
            row("Accessibility").border_b_0().child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .id("selection-access-status")
                            .role(Role::Status)
                            .aria_label(if allowed { "Allowed" } else { "Not allowed" })
                            .text_size(px(12.))
                            .text_color(rgb(TEXT).opacity(0.6))
                            .child(if allowed { "Allowed" } else { "Not allowed" }),
                    )
                    .child(
                        button("accessibility", "Open settings").on_click(cx.listener(
                            |_, _, _, cx| {
                                if native::ax_trusted() {
                                    native::access_settings();
                                } else {
                                    native::request_ax();
                                }
                                cx.notify();
                            },
                        )),
                    ),
            ),
        );
        content = content.child(div().child(section("Access")).child(access));
        content.child(
            div().child(section("Reading")).child(
                group()
                    .child(row("Clipboard").child(
                        button("read-clipboard", "Read clipboard").on_click(cx.listener(
                            |this, _, window, cx| {
                                this.handle_native(
                                    native::Event {
                                        action: 2,
                                        pid: std::process::id() as i32,
                                        activation_ns: clock_ns(),
                                    },
                                    window,
                                    cx,
                                )
                            },
                        )),
                    ))
                    .child(self.speed_row(cx))
                    .child(self.setting_row(slider::Adjustment::SentencePause, cx))
                    .child(self.setting_row(slider::Adjustment::ParagraphPause, cx))
                    .child(self.setting_row(slider::Adjustment::Volume, cx))
                    .child(self.tone_row(cx))
                    .child(
                        row("Audio").border_b_0().child(
                            div()
                                .flex()
                                .gap_2()
                                .child(button("audio-preview", "Preview").on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.preview_voice(this.settings.speech.voice, cx)
                                    },
                                )))
                                .child(button("audio-reset", "Reset").on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.settings.speech.sound = Default::default();
                                        this.settings.speech.speed = 1.;
                                        this.preferences_changed();
                                        cx.notify();
                                    },
                                ))),
                        ),
                    ),
            ),
        )
    }

    fn tone_row(&self, cx: &mut Context<Self>) -> Div {
        let mut choices = div().id("speech-tone").flex().gap_1();
        for tone in infotransfer::sound::Tone::ALL {
            let selected = self.settings.speech.sound.tone == tone;
            choices = choices.child(
                tool_button(tone.label(), tone.label(), selected)
                    .role(Role::RadioButton)
                    .aria_toggled(if selected {
                        gpui::Toggled::True
                    } else {
                        gpui::Toggled::False
                    })
                    .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, _, cx| {
                        let tones = infotransfer::sound::Tone::ALL;
                        let step = match event.keystroke.key.as_str() {
                            "left" | "up" => tones.len() - 1,
                            "right" | "down" => 1,
                            _ => return,
                        };
                        let current = this.settings.speech.sound.tone;
                        let index = tones.iter().position(|tone| *tone == current);
                        this.settings.speech.sound.tone =
                            tones[(index.unwrap_or(0) + step) % tones.len()];
                        this.preferences_changed();
                        cx.stop_propagation();
                        cx.notify();
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.settings.speech.sound.tone = tone;
                        this.preferences_changed();
                        cx.notify();
                    })),
            );
        }
        row("Tone").child(choices.role(Role::RadioGroup).aria_label("Tone"))
    }

    fn advanced(&self, cx: &mut Context<Self>) -> Div {
        let toggle = switch(
            "memory-saver",
            "Memory saver",
            self.settings.speech.memory_saver,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.settings.speech.memory_saver = !this.settings.speech.memory_saver;
            this.preferences_changed();
            cx.notify();
        }));
        let login = self.login_item.unwrap_or(native::LoginItem::Off);
        let open_at_login = switch(
            "open-at-login",
            "Open at login",
            login != native::LoginItem::Off,
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            let changed = native::set_open_at_login(login == native::LoginItem::Off);
            let now = native::login_item();
            if !changed && now != native::LoginItem::NeedsApproval {
                this.reader.notice(
                    "Open at login could not be changed. Move InfoTransfer to Applications and \
                     try again."
                        .into(),
                );
            }
            this.login_item = Some(now);
            cx.notify();
        }));
        let repairing = self
            .downloading
            .as_ref()
            .map(|progress| progress.done * 100 / progress.total.max(1));
        let repair_status = match repairing {
            Some(percent) => format!("Checking · {percent}%"),
            None if self.voices_checked => "All files in place".into(),
            None => String::new(),
        };
        let repair = div()
            .flex()
            .items_center()
            .gap_3()
            .when(!repair_status.is_empty(), |view| {
                view.child(
                    div()
                        .id("repair-status")
                        .role(Role::Status)
                        .aria_label(repair_status.clone())
                        .text_size(px(12.))
                        .text_color(rgb(TEXT).opacity(0.6))
                        .child(repair_status),
                )
            })
            .child(
                button(
                    "repair-voices",
                    if repairing.is_some() {
                        "Cancel"
                    } else {
                        "Repair voices"
                    },
                )
                .on_click(cx.listener(|this, _, _, cx| this.download(cx))),
            );
        let startup = div()
            .child(section("Startup"))
            .child(group().child(row("Open at login").border_b_0().child(open_at_login)))
            .when(login == native::LoginItem::NeedsApproval, |view| {
                view.child(note(
                    "macOS is waiting for your approval. Allow InfoTransfer in System Settings → \
                     General → Login Items.",
                ))
            });
        let memory = div()
            .child(section("Memory"))
            .child(group().child(row("Memory saver").border_b_0().child(toggle)))
            .child(note(
                "Unload voices after five idle minutes. The next reading starts more slowly.",
            ));
        let voices = div()
            .child(section("Voices"))
            .child(group().child(row("Speech assets").border_b_0().child(repair)));
        div()
            .flex()
            .flex_col()
            .gap_6()
            .child(startup)
            .child(memory)
            .child(voices)
    }
}

impl Desktop {
    fn updates(&self, cx: &mut Context<Self>) -> Div {
        let installed = update::running_bundle().is_some();
        let (status, actions): (String, &[(&str, &str)]) = match &self.update {
            _ if !installed => ("Updates apply to the installed app".into(), &[]),
            UpdateState::Idle => ("Not checked yet".into(), &[("check", "Check now")]),
            UpdateState::Checking => ("Checking…".into(), &[]),
            UpdateState::Current => (
                "InfoTransfer is up to date".into(),
                &[("check", "Check now")],
            ),
            UpdateState::Available(release) => (
                format!("Version {} is available", release.version),
                &[("download", "Download")],
            ),
            UpdateState::Downloading {
                release,
                done,
                total,
                cancel,
            } => (
                if cancel.load(Ordering::Acquire) {
                    "Canceling…".into()
                } else {
                    format!(
                        "Downloading {} · {}%",
                        release.version,
                        done * 100 / (*total).max(1)
                    )
                },
                &[("cancel", "Cancel")],
            ),
            UpdateState::Ready { release, .. } => (
                format!("Version {} is ready", release.version),
                &[("install", "Install and restart")],
            ),
            UpdateState::ConfirmRestart { .. } => (
                "Restarting stops the current reading".into(),
                &[("later", "Later"), ("confirm", "Restart now")],
            ),
            UpdateState::Installing(version) => (format!("Installing {version}…"), &[]),
            UpdateState::RestartPending => ("Restarts when this reading ends".into(), &[]),
            UpdateState::Failed(error) => (error.clone(), &[("check", "Try again")]),
        };
        let mut status_row = row(&status);
        for &(kind, label) in actions {
            let kind = kind.to_owned();
            status_row = status_row.child(
                button(gpui::SharedString::from(format!("update-{kind}")), label).on_click(
                    cx.listener(move |this, _, _, cx| match kind.as_str() {
                        "download" => this.download_update(cx),
                        "cancel" => this.cancel_update_download(cx),
                        "install" => this.install_update(false, cx),
                        "confirm" => this.install_update(true, cx),
                        "later" => this.postpone_update(cx),
                        _ => this.check_for_update(true, cx),
                    }),
                ),
            );
        }
        let automatic = switch(
            "check-updates",
            "Check for updates automatically",
            self.settings.check_updates,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.settings.check_updates = !this.settings.check_updates;
            this.writer.save(&this.settings);
            cx.notify();
        }));
        let mut content = div().child(section("Updates")).child(
            group()
                .child(status_row)
                .child(row("Check automatically").border_b_0().child(automatic)),
        );
        content = match &self.update {
            UpdateState::Available(release) if !release.notes.is_empty() => {
                content.child(note(release.notes.clone()))
            }
            _ => content.child(note(
                "Updates come from GitHub Releases. Each one is signed, and InfoTransfer installs \
                 it only after checking the signature and that it was built by the same identity.",
            )),
        };
        content
    }
}

/// Stays above the scrolling settings, so a message is seen from every tab.
pub(super) fn message_bar(text: String, dismiss: Option<AppButton>) -> Div {
    div()
        .flex_shrink_0()
        .mx_4()
        .mt_4()
        .p_3()
        .flex()
        .items_center()
        .gap_3()
        .border_1()
        .border_color(rgb(ACCENT))
        .rounded_md()
        .text_size(px(13.125))
        .line_height(px(18.75))
        .child(
            div()
                .id("settings-message")
                .role(Role::Status)
                .aria_label(text.clone())
                .flex_1()
                .min_w_0()
                .child(text),
        )
        .children(dismiss)
}

/// Small print under a group of settings.
fn note(text: impl Into<SharedString>) -> Div {
    div()
        .px_4()
        .mt_2()
        .text_size(px(12.))
        .line_height(px(18.))
        .text_color(rgb(TEXT).opacity(0.6))
        .child(text.into())
}

/// An on/off switch; the caller adds the click handler.
fn switch(id: &'static str, label: &'static str, on: bool) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Switch)
        .focusable()
        .tab_stop(true)
        .aria_label(label)
        .aria_toggled(if on {
            gpui::Toggled::True
        } else {
            gpui::Toggled::False
        })
        .w(px(41.25))
        .h(px(22.5))
        .relative()
        .rounded_full()
        .bg(if on {
            rgb(ACCENT_FILL)
        } else {
            rgb(NEUTRAL).opacity(0.2)
        })
        .cursor_pointer()
        .focus_visible(|style| style.border_1().border_color(rgb(TEXT)))
        .child(motion::tween(
            SharedString::from(format!("{id}-thumb")),
            div()
                .absolute()
                .top(px(2.))
                .left(px(2.))
                .size(px(18.75))
                .rounded_full()
                .border_1()
                .border_color(rgb(0xd1d5db))
                .bg(rgb(0xffffff)),
            if on { 18.75f32 } else { 0. },
            150,
            false,
            |view, offset| view.ml(px(offset)),
        ))
}

impl Render for Desktop {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.tab != 1 {
            native::search_visible(false);
        }
        let mut navigation = div()
            .w(px(150.))
            .flex_shrink_0()
            .h_full()
            .flex()
            .flex_col()
            .border_r_1()
            .border_color(rgb(BORDER))
            .px_2()
            .child(
                div()
                    .h(px(72.323))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .text_color(rgb(ACCENT))
                    .child(Icon::Voices.element(23.).text_color(rgb(ACCENT)))
                    .child(
                        div()
                            .text_size(px(14.5))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child("InfoTransfer"),
                    ),
            )
            .child(div().h(px(1.)).bg(rgb(BORDER)).mb_2());
        let mut tabs = div()
            .id("settings-tabs")
            .role(Role::TabList)
            .aria_label("Settings")
            .aria_orientation(gpui::Orientation::Vertical);
        for (index, (label, icon)) in [
            ("General", Icon::General),
            ("Voices", Icon::Models),
            ("Dictionary", Icon::Dictionary),
            ("Advanced", Icon::Advanced),
            ("About", Icon::About),
        ]
        .into_iter()
        .enumerate()
        {
            let active = self.tab == index;
            tabs = tabs.child(AppButton::sidebar(
                ("tab-motion", index).into(),
                div()
                    .id(("tab", index))
                    .role(Role::Tab)
                    .aria_selected(active)
                    .focusable()
                    .tab_stop(true)
                    .aria_label(label)
                    .w_full()
                    .h(px(39.))
                    .mb_1()
                    .px_2()
                    .flex()
                    .items_center()
                    .gap_2()
                    .rounded(px(7.5))
                    .bg(if active {
                        rgb(ACCENT_DEEP)
                    } else {
                        rgb(BG).opacity(0.)
                    })
                    .text_color(rgb(TEXT))
                    .opacity(if active { 1. } else { 0.85 })
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_size(px(13.125))
                    .line_height(px(18.75))
                    .cursor_pointer()
                    .when(!active, |view| view.hover(|style| style.opacity(1.)))
                    .focus_visible(|style| style.border_1().border_color(rgb(TEXT)))
                    .child(icon.element(24.).text_color(rgb(TEXT)))
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.tab = index;
                        if index == 3 {
                            this.login_item = Some(native::login_item());
                        }
                        this.voice_menu = None;
                        this.footer_open = false;
                        cx.notify();
                    })),
                active,
            ));
        }
        navigation = navigation.child(tabs);
        let content = match self.tab {
            1 => self.voices(window, cx),
            2 => self.dictionary(cx),
            3 => self.advanced(cx),
            4 => div()
                .flex()
                .flex_col()
                .gap_4()
                .child(section("About"))
                .child(
                    group()
                        .child(row("InfoTransfer").child(update::current_version()))
                        .child(row("License").border_b_0().child("Apache-2.0")),
                )
                .child(self.updates(cx))
                .child(
                    button("source", "Source code")
                        .on_click(|_, _, cx| cx.open_url("https://github.com/sxxrfx/infotransfer")),
                )
                .child(
                    button("licenses", "Third-party notices").on_click(
                        cx.listener(|this, _, _, cx| cx.reveal_path(&this.paths.notices())),
                    ),
                ),
            _ => self.general(cx),
        };
        let message = self.message.clone().or_else(|| {
            self.reader
                .snapshot()
                .notice
                .filter(|text| in_progress(text))
        });
        let dismiss = self.message.is_some().then(|| {
            button("dismiss-message", "Dismiss").on_click(cx.listener(|this, _, _, cx| {
                this.message = None;
                cx.notify();
            }))
        });
        let footer = self.footer(window, cx);
        div()
            .id("settings")
            .key_context("InfoTransferSettings")
            .role(Role::Application)
            .aria_label("InfoTransfer settings")
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &Tab, window, cx| {
                if !this.search_focused {
                    window.focus_next(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &PreviousTab, window, cx| {
                if !this.search_focused {
                    window.focus_prev(cx);
                }
            }))
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(BG))
            .text_color(rgb(TEXT))
            .font_family(".SystemUIFont")
            .text_size(px(15.))
            .line_height(px(24.))
            .child(
                div()
                    .h(px(32.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .pl(px(84.))
                    .window_control_area(gpui::WindowControlArea::Drag)
                    .border_b_1()
                    .border_color(rgb(BORDER))
                    .text_size(px(13.))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(TEXT).opacity(0.6))
                    .child("InfoTransfer"),
            )
            .child(
                div().flex_1().min_h_0().flex().child(navigation).child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .flex()
                        .flex_col()
                        .when_some(message, |view, text| view.child(message_bar(text, dismiss)))
                        .child(
                            div()
                                .id("settings-content")
                                .flex_1()
                                .min_h_0()
                                .flex()
                                .flex_col()
                                .overflow_y_scroll()
                                .p_4()
                                .child(content),
                        ),
                ),
            )
            .child(footer)
    }
}
