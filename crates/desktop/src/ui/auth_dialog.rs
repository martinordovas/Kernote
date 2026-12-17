//! Optional account dialog matching the web sign-in / account summary flow.

use adw::prelude::*;
use gtk::prelude::*;
use kernote_desktop_core::ClientSnapshot;
use libadwaita as adw;

use super::dialog_shell::dialog_with_header;
use super::util::{avatar_initials, label, send_command};
use crate::service::{await_reply, Command};
use tokio::sync::oneshot;

pub fn present_auth_dialog(
    window: &adw::ApplicationWindow,
    sender: &async_channel::Sender<Command>,
    snapshot: &ClientSnapshot,
) {
    if snapshot.authenticated {
        if let Some(user) = snapshot.user.clone() {
            present_account_dialog(window, sender, snapshot, &user);
        }
    } else {
        present_sign_in_dialog(window, sender, snapshot);
    }
}

fn present_account_dialog(
    window: &adw::ApplicationWindow,
    sender: &async_channel::Sender<Command>,
    snapshot: &ClientSnapshot,
    user: &kernote_core::UserPublic,
) {
    let content = gtk::Box::new(gtk::Orientation::Vertical, 14);
    content.set_margin_top(24);
    content.set_margin_bottom(24);
    content.set_margin_start(24);
    content.set_margin_end(24);
    content.set_halign(gtk::Align::Fill);

    let avatar = gtk::Label::new(Some(&avatar_initials(user)));
    avatar.add_css_class("avatar");
    avatar.add_css_class("account-avatar");
    avatar.set_halign(gtk::Align::Center);
    avatar.set_valign(gtk::Align::Center);
    avatar.set_size_request(64, 64);
    content.append(&avatar);

    if let Some(name) = user.name.as_deref().filter(|name| !name.trim().is_empty()) {
        let name_label = label(name, "section-title");
        name_label.set_halign(gtk::Align::Center);
        name_label.set_xalign(0.5);
        content.append(&name_label);
    }
    let email = label(&user.email, "page-subtitle");
    email.set_halign(gtk::Align::Center);
    email.set_xalign(0.5);
    content.append(&email);

    if user.email_verified {
        let verified = label("Email confirmed", "badge badge-date");
        verified.set_halign(gtk::Align::Center);
        verified.set_xalign(0.5);
        content.append(&verified);
    } else {
        let notice = gtk::Box::new(gtk::Orientation::Vertical, 8);
        notice.add_css_class("info-box");
        notice.append(&label("Confirm your email", "section-title"));
        let body = label(
            "We sent a confirmation link to your email address. Open it to verify your account.",
            "hint-text",
        );
        body.set_wrap(true);
        notice.append(&body);
        let resend_button = gtk::Button::with_label("Resend confirmation email");
        resend_button.add_css_class("pill");
        let resend_status = gtk::Label::new(None);
        resend_status.add_css_class("hint-text");
        resend_status.set_wrap(true);
        {
            let sender = sender.clone();
            let button = resend_button.clone();
            let status = resend_status.clone();
            resend_button.connect_clicked(move |_| {
                button.set_sensitive(false);
                button.set_label("Sending…");
                let sender = sender.clone();
                let button = button.clone();
                let status = status.clone();
                gtk::glib::MainContext::default().spawn_local(async move {
                    let (reply_tx, reply_rx) = oneshot::channel();
                    send_command(&sender, Command::ResendVerification { reply: reply_tx });
                    let result = await_reply(reply_rx).await;
                    button.set_sensitive(true);
                    button.set_label("Resend confirmation email");
                    status.remove_css_class("hint-text");
                    status.remove_css_class("error-box");
                    match result {
                        Ok(()) => {
                            status.add_css_class("hint-text");
                            status.set_text("Confirmation email sent.");
                        }
                        Err(error) => {
                            status.add_css_class("error-box");
                            status.set_text(&error);
                        }
                    }
                });
            });
        }
        notice.append(&resend_button);
        notice.append(&resend_status);
        content.append(&notice);
    }

    if let Some(email) = snapshot.pending_reauth_email.as_deref() {
        let reauth = label(
            &format!(
                "Your session expired. Sign in again as {email} to resume syncing. Your local changes are saved."
            ),
            "info-box",
        );
        reauth.set_wrap(true);
        content.append(&reauth);
    }

    let error_label = gtk::Label::new(None);
    error_label.add_css_class("error-box");
    error_label.set_wrap(true);
    error_label.set_visible(false);
    content.append(&error_label);

    let dialog_holder: std::rc::Rc<std::cell::RefCell<Option<adw::Dialog>>> =
        std::rc::Rc::new(std::cell::RefCell::new(None));
    let sign_out = gtk::Button::with_label("Sign out");
    sign_out.add_css_class("destructive-action");
    {
        let sender = sender.clone();
        let button = sign_out.clone();
        let error = error_label.clone();
        let dialog_holder = dialog_holder.clone();
        sign_out.connect_clicked(move |_| {
            button.set_sensitive(false);
            button.set_label("Signing out…");
            error.set_visible(false);
            let sender = sender.clone();
            let button = button.clone();
            let error = error.clone();
            let dialog_holder = dialog_holder.clone();
            gtk::glib::MainContext::default().spawn_local(async move {
                let (reply_tx, reply_rx) = oneshot::channel();
                send_command(&sender, Command::Logout { reply: reply_tx });
                match await_reply(reply_rx).await {
                    Ok(()) => {
                        if let Some(dialog) = dialog_holder.borrow().as_ref() {
                            dialog.close();
                        }
                    }
                    Err(message) => {
                        button.set_sensitive(true);
                        button.set_label("Sign out");
                        error.set_text(&message);
                        error.set_visible(true);
                    }
                }
            });
        });
    }
    content.append(&sign_out);

    let close_button = gtk::Button::with_label("Close");
    close_button.add_css_class("flat");
    content.append(&close_button);

    let dialog = dialog_with_header("Your account", &content, 400, None);
    *dialog_holder.borrow_mut() = Some(dialog.clone());
    let dialog_clone = dialog.clone();
    close_button.connect_clicked(move |_| {
        dialog_clone.close();
    });
    dialog.present(Some(window));
}

fn present_sign_in_dialog(
    window: &adw::ApplicationWindow,
    sender: &async_channel::Sender<Command>,
    snapshot: &ClientSnapshot,
) {
    let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
    content.set_margin_top(18);
    content.set_margin_bottom(22);
    content.set_margin_start(22);
    content.set_margin_end(22);

    let title = label("Welcome to Kernote", "dialog-title");
    content.append(&title);
    let hint = label(
        "Optional — you can keep using Kernote without an account.",
        "hint-text",
    );
    hint.set_wrap(true);
    content.append(&hint);

    if let Some(email) = snapshot.pending_reauth_email.as_deref() {
        let reauth = label(
            &format!(
                "Your session expired. Sign in again as {email} to resume syncing. Your local changes are saved."
            ),
            "info-box",
        );
        reauth.set_wrap(true);
        content.append(&reauth);
    }

    let mode_box = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    mode_box.add_css_class("linked");
    mode_box.set_homogeneous(true);
    let sign_in_mode = gtk::ToggleButton::with_label("Sign in");
    let register_mode = gtk::ToggleButton::with_label("Create account");
    register_mode.set_group(Some(&sign_in_mode));
    sign_in_mode.set_active(true);
    mode_box.append(&sign_in_mode);
    mode_box.append(&register_mode);
    content.append(&mode_box);

    let name_entry = gtk::Entry::new();
    name_entry.set_placeholder_text(Some("Your name"));
    name_entry.set_max_length(80);
    let name_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
    name_box.append(&label("Name (optional)", "hint-text"));
    name_box.append(&name_entry);
    name_box.set_visible(false);

    let email_entry = gtk::Entry::new();
    email_entry.set_placeholder_text(Some("you@example.com"));
    email_entry.set_input_purpose(gtk::InputPurpose::Email);
    let email_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
    email_box.append(&label("Email", "hint-text"));
    email_box.append(&email_entry);

    let password_entry = gtk::PasswordEntry::new();
    password_entry.set_show_peek_icon(true);
    password_entry.set_placeholder_text(Some("Your password"));
    let password_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
    password_box.append(&label("Password", "hint-text"));
    password_box.append(&password_entry);

    let confirm_entry = gtk::PasswordEntry::new();
    confirm_entry.set_show_peek_icon(true);
    confirm_entry.set_placeholder_text(Some("Repeat your password"));
    let confirm_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
    confirm_box.append(&label("Repeat password", "hint-text"));
    confirm_box.append(&confirm_entry);
    confirm_box.set_visible(false);

    let server_entry = gtk::Entry::new();
    server_entry.set_text(&snapshot.server_url);
    server_entry.set_placeholder_text(Some("http://127.0.0.1:8787"));
    let server_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
    server_box.append(&label("Kernote server URL", "hint-text"));
    server_box.append(&server_entry);

    content.append(&name_box);
    content.append(&email_box);
    content.append(&password_box);
    content.append(&confirm_box);
    content.append(&server_box);

    let error_label = gtk::Label::new(None);
    error_label.add_css_class("error-box");
    error_label.set_wrap(true);
    error_label.set_visible(false);
    content.append(&error_label);

    let submit = gtk::Button::with_label("Sign in");
    submit.add_css_class("suggested-action");
    content.append(&submit);

    {
        let name_box = name_box.clone();
        let confirm_box = confirm_box.clone();
        let password_entry = password_entry.clone();
        let submit = submit.clone();
        register_mode.clone().connect_toggled(move |button| {
            let register = button.is_active();
            name_box.set_visible(register);
            confirm_box.set_visible(register);
            password_entry.set_placeholder_text(Some(if register {
                "At least 8 characters"
            } else {
                "Your password"
            }));
            submit.set_label(if register {
                "Create account"
            } else {
                "Sign in"
            });
        });
    }

    {
        let sender = sender.clone();
        let email_entry = email_entry.clone();
        let password_entry = password_entry.clone();
        let confirm_entry = confirm_entry.clone();
        let name_entry = name_entry.clone();
        let server_entry = server_entry.clone();
        let register_mode = register_mode.clone();
        let submit_button = submit.clone();
        let error_label = error_label.clone();
        let current_server = snapshot.server_url.clone();
        let pending_email = snapshot.pending_reauth_email.clone();
        let dialog_holder = std::rc::Rc::new(std::cell::RefCell::new(None::<adw::Dialog>));
        let dialog_holder_submit = dialog_holder.clone();
        submit.connect_clicked(move |_| {
            let register = register_mode.is_active();
            let email = email_entry.text().trim().to_owned();
            let password = password_entry.text().to_string();
            let confirm = confirm_entry.text().to_string();
            let name = name_entry.text().trim().to_owned();
            let server_url = server_entry.text().trim().to_owned();

            let validation = if email.is_empty() {
                Err("Enter your email.".to_owned())
            } else if !email.contains('@')
                || !email.split_once('@').is_some_and(|(_, d)| d.contains('.'))
            {
                Err("Enter a valid email address.".to_owned())
            } else if register && password.chars().count() < 8 {
                Err("Password must be at least 8 characters.".to_owned())
            } else if !register && password.is_empty() {
                Err("Enter your password.".to_owned())
            } else if register && confirm.is_empty() {
                Err("Repeat your password.".to_owned())
            } else if register && password != confirm {
                Err("Passwords do not match.".to_owned())
            } else {
                Ok(())
            };
            if let Err(message) = validation {
                error_label.set_text(&message);
                error_label.set_visible(true);
                return;
            }
            error_label.set_visible(false);
            submit_button.set_sensitive(false);
            submit_button.set_label("Please wait…");

            let sender = sender.clone();
            let submit_button = submit_button.clone();
            let error_label = error_label.clone();
            let dialog_holder = dialog_holder_submit.clone();
            let current_server = current_server.clone();
            let _ = &pending_email;
            gtk::glib::MainContext::default().spawn_local(async move {
                if server_url != current_server {
                    let (reply_tx, reply_rx) = oneshot::channel();
                    send_command(
                        &sender,
                        Command::SetServerUrl {
                            url: server_url,
                            reply: reply_tx,
                        },
                    );
                    if let Err(message) = await_reply(reply_rx).await {
                        error_label.set_text(&message);
                        error_label.set_visible(true);
                        submit_button.set_sensitive(true);
                        submit_button.set_label(if register {
                            "Create account"
                        } else {
                            "Sign in"
                        });
                        return;
                    }
                }
                let (reply_tx, reply_rx) = oneshot::channel();
                let command = if register {
                    Command::Register {
                        email,
                        password,
                        name: (!name.is_empty()).then_some(name),
                        reply: reply_tx,
                    }
                } else {
                    Command::Login {
                        email,
                        password,
                        reply: reply_tx,
                    }
                };
                send_command(&sender, command);
                match await_reply(reply_rx).await {
                    Ok(()) => {
                        if let Some(dialog) = dialog_holder.borrow().as_ref() {
                            dialog.close();
                        }
                    }
                    Err(message) => {
                        error_label.set_text(&message);
                        error_label.set_visible(true);
                        submit_button.set_sensitive(true);
                        submit_button.set_label(if register {
                            "Create account"
                        } else {
                            "Sign in"
                        });
                    }
                }
            });
        });

        let dialog = dialog_with_header("Welcome to Kernote", &content, 430, None);
        *dialog_holder.borrow_mut() = Some(dialog.clone());
        dialog.present(Some(window));
    }
}
