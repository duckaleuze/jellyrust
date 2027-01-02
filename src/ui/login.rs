use super::icons;
use crate::api::is_insecure_remote;
use crate::app::{Action, LoginForm};
use crate::theme;
use egui::{self, Button, CentralPanel, Frame, Key, Margin, Rect, RichText, Sense, TextEdit, vec2};

pub fn login(ui: &mut egui::Ui, form: &mut LoginForm, actions: &mut Vec<Action>) {
    let c = theme::get();
    CentralPanel::default().frame(Frame::new().fill(c.chrome)).show(ui, |ui| {
        let width = 380.0_f32.min(ui.available_width() - 24.0);
        let side = (ui.available_width() - width) / 2.0;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.add_space((ui.clip_rect().height() / 2.0 - 260.0).max(16.0));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(side);
                let card = Frame::new().fill(c.bg).corner_radius(c.radius(12.0)).inner_margin(28);
                card.show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing = vec2(8.0, 7.0);
                        ui.set_width(width - 56.0);
                        let (top, _) = ui.allocate_exact_size(vec2(ui.available_width(), 72.0), Sense::hover());
                        icons::logo(ui, Rect::from_center_size(top.center(), vec2(76.0, 76.0)));
                        ui.add_space(6.0);
                        if form.quick.is_some() {
                            quick_connect(ui, form, actions);
                        } else {
                            fields(ui, form, actions);
                        }
                    });
                });
            });
            ui.add_space(16.0);
        });
    });
}

/// The title and what to do, in the middle.
fn title(ui: &mut egui::Ui, title: &str, text: &str) {
    ui.vertical_centered(|ui| {
        ui.label(RichText::new(title).size(24.0));
        ui.label(RichText::new(text).color(theme::get().muted));
    });
    ui.add_space(10.0);
}

fn quick_connect(ui: &mut egui::Ui, form: &LoginForm, actions: &mut Vec<Action>) {
    title(
        ui,
        "Quick Connect",
        "On a device that's already signed in to Jellyfin, open the user menu, choose Quick Connect and enter this code:",
    );
    match form.quick.as_ref().and_then(|quick| quick.code.as_deref()) {
        Some(code) => {
            ui.add_space(12.0);
            let text = RichText::new(code).size(44.0).color(theme::get().accent);
            ui.vertical_centered(|ui| ui.add(egui::Label::new(text).selectable(true)));
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new("Waiting for you to enter it…").color(theme::get().muted));
            });
        }
        None => {
            ui.spinner();
        }
    }
    ui.add_space(16.0);
    let cancel = Button::new("Cancel").min_size(vec2(ui.available_width(), 36.0));
    if ui.vertical_centered(|ui| ui.add(cancel)).inner.clicked() {
        actions.push(Action::CancelQuickConnect);
    }
}

fn fields(ui: &mut egui::Ui, form: &mut LoginForm, actions: &mut Vec<Action>) {
    title(ui, "Jellyrust", "Sign in to your Jellyfin server");

    let was_empty = form.server.is_empty();
    let enabled = !form.busy;
    let mut submit = false;
    let (server, user, password) = ui
        .add_enabled_ui(enabled, |ui| {
            let mut field = |label: &str, hint: &'static str, value: &mut String, secret: bool| {
                let label = ui.label(RichText::new(label).color(theme::get().muted));
                let edit = TextEdit::singleline(value)
                    .password(secret)
                    .hint_text(hint)
                    .desired_width(f32::INFINITY)
                    .margin(Margin::symmetric(11, 8));
                let response = ui.add(edit).labelled_by(label.id);
                submit |= response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                ui.add_space(4.0);
                response
            };
            let server = field("Server address", "192.168.1.10:8096", &mut form.server, false);
            let user = field("Username", "", &mut form.user, false);
            let password = field("Password", "", &mut form.password, true);
            (server, user, password)
        })
        .inner;

    if is_insecure_remote(&form.server) {
        ui.label(
            RichText::new(
                "This address isn't encrypted. Your password could be read on the way there. Use https:// if you can.",
            )
            .small()
            .color(theme::get().warning),
        );
    }
    if let Some(error) = &form.error {
        ui.label(RichText::new(error).color(theme::get().error));
    }
    ui.add_space(8.0);

    let complete = !form.server.trim().is_empty() && !form.user.trim().is_empty();
    let label = if form.busy { "Signing in…" } else { "Sign in" };
    let text = RichText::new(label).color(theme::get().on_accent);
    let button = Button::new(text).fill(theme::get().accent).min_size(vec2(ui.available_width(), 36.0));
    let clicked = ui.vertical_centered(|ui| ui.add_enabled(enabled && complete, button)).inner.clicked();
    if (clicked || submit) && enabled && complete {
        actions.push(Action::SignIn);
    }

    let hint = "Sign in with a code instead of a password";
    let button = Button::new("Use Quick Connect").min_size(vec2(ui.available_width(), 36.0));
    let can_ask = enabled && !form.server.trim().is_empty();
    let response = ui.vertical_centered(|ui| ui.add_enabled(can_ask, button)).inner;
    if response.on_hover_text(hint).clicked() {
        actions.push(Action::QuickConnect);
    }

    // Start at the first field that still needs filling in.
    if ui.memory(|m| m.focused().is_none()) && ui.ctx().cumulative_frame_nr() < 3 {
        if was_empty {
            server.request_focus();
        } else if form.user.is_empty() {
            user.request_focus();
        } else {
            password.request_focus();
        }
    }
}
