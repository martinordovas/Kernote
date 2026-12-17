//! Kernote native desktop application (GTK4 + libadwaita).

mod service;
mod ui;

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::prelude::*;
use kernote_desktop_core::ClientSnapshot;
use libadwaita as adw;

use service::Command;
use ui::dialogs::{present_auth_dialog, present_notifications_dialog};
use ui::due::DuePage;
use ui::labels::LabelsPage;
use ui::notes::NotesPage;
use ui::rules::RulesPage;
use ui::settings::SettingsPage;
use ui::theme::ThemeController;
use ui::util::{avatar_initials, send_command};

fn main() -> gtk::glib::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--version") {
        println!("kernote-desktop {}", env!("CARGO_PKG_VERSION"));
        return gtk::glib::ExitCode::SUCCESS;
    }
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        print!(
            "Kernote desktop {}\n\nUSAGE:\n    kernote-desktop [OPTIONS]\n\nOPTIONS:\n    --version    Print the version and exit\n    -h, --help   Show this help\n\nENVIRONMENT:\n    KERNOTE_SERVER_URL    Default API base URL (default: http://127.0.0.1:8787)\n    RUST_LOG              Tracing filter for desktop warnings/errors\n",
            env!("CARGO_PKG_VERSION")
        );
        return gtk::glib::ExitCode::SUCCESS;
    }
    let filter = tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| {
        tracing_subscriber::EnvFilter::new("kernote_desktop=warn,kernote_desktop_core=warn")
    });
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .try_init();
    gtk::glib::set_prgname(Some("org.kernote.Kernote"));
    gtk::glib::set_application_name("Kernote");
    let _ = adw::init();
    let app = adw::Application::builder()
        .application_id("org.kernote.Kernote")
        .build();
    app.connect_activate(build_ui);
    app.run()
}

struct AppUi {
    snapshot: Rc<RefCell<ClientSnapshot>>,
    notes: Rc<NotesPage>,
    due: Rc<DuePage>,
    labels: Rc<LabelsPage>,
    rules: Rc<RulesPage>,
    settings: Rc<SettingsPage>,
    theme: ThemeController,
    notifications_button: gtk::Button,
    notifications_badge: gtk::Label,
    account_button: gtk::Button,
}

impl AppUi {
    fn apply_snapshot(&self, snapshot: ClientSnapshot) {
        let effective_theme = snapshot
            .settings
            .as_ref()
            .map(|settings| settings.theme)
            .unwrap_or(snapshot.local_theme);
        self.theme.apply(effective_theme);

        let unread = snapshot
            .notifications
            .iter()
            .filter(|notification| notification.read_at.is_none())
            .count();
        if unread > 0 {
            self.notifications_badge.set_text(&if unread > 99 {
                "99+".into()
            } else {
                unread.to_string()
            });
            self.notifications_badge.set_visible(true);
        } else {
            self.notifications_badge.set_visible(false);
        }
        self.notifications_button
            .set_tooltip_text(Some(&if unread > 0 {
                format!("Open notifications, {unread} unread")
            } else {
                "Open notifications".into()
            }));

        if let Some(user) = snapshot.user.as_ref().filter(|_| snapshot.authenticated) {
            self.account_button.set_label(&avatar_initials(user));
            self.account_button.remove_css_class("pill");
            self.account_button.add_css_class("avatar");
            self.account_button.set_tooltip_text(Some(&format!(
                "Account: {}",
                user.name.as_deref().unwrap_or(&user.email)
            )));
        } else {
            self.account_button.set_label("Sign in");
            self.account_button.remove_css_class("avatar");
            self.account_button.add_css_class("pill");
            self.account_button.set_tooltip_text(Some("Account"));
        }

        *self.snapshot.borrow_mut() = snapshot.clone();
        self.notes.refresh(&snapshot);
        self.due.refresh(&snapshot);
        self.labels.refresh(&snapshot);
        self.rules.refresh(&snapshot);
        self.settings.refresh(&snapshot);
    }
}

fn build_ui(app: &adw::Application) {
    let data_dir = gtk::glib::user_data_dir().join("kernote");
    let db_path = data_dir.join("kernote-desktop.db");
    let token_fallback = data_dir.join("session-token");
    let _ = std::fs::create_dir_all(&data_dir);
    let (sender, events) = service::spawn(db_path, token_fallback);
    let initial = events
        .recv_blocking()
        .unwrap_or_else(|_| ClientSnapshot::default());

    gtk::Window::set_default_icon_name("org.kernote.Kernote");
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("Kernote")
        .default_width(1240)
        .default_height(780)
        .width_request(980)
        .height_request(540)
        .build();
    window.set_icon_name(Some("org.kernote.Kernote"));

    let stack = adw::ViewStack::new();
    let search = Rc::new(RefCell::new(String::new()));

    let notes = Rc::new(NotesPage::new(&window, &sender, search.clone()));
    stack.add_titled_with_icon(
        &notes.root,
        Some("notes"),
        "Notes",
        "x-office-document-symbolic",
    );

    let stack_for_due = stack.clone();
    let show_notes: Rc<dyn Fn()> = Rc::new(move || {
        stack_for_due.set_visible_child_name("notes");
    });
    let due = Rc::new(DuePage::new(&window, &sender, show_notes));
    stack.add_titled_with_icon(&due.root, Some("due"), "Due", "x-office-calendar-symbolic");

    let stack_for_labels = stack.clone();
    let notes_for_labels = notes.clone();
    let select_label: Rc<dyn Fn(String)> = Rc::new(move |label| {
        notes_for_labels.set_label(Some(label));
        stack_for_labels.set_visible_child_name("notes");
    });
    let labels = Rc::new(LabelsPage::new(&sender, select_label));
    stack.add_titled_with_icon(&labels.root, Some("labels"), "Labels", "tag-symbolic");

    let rules = Rc::new(RulesPage::new(&window, &sender));
    stack.add_titled_with_icon(
        &rules.root,
        Some("rules"),
        "Rules",
        "emblem-system-symbolic",
    );

    let settings = Rc::new(SettingsPage::new(&window, &sender));
    stack.add_titled_with_icon(
        &settings.root,
        Some("settings"),
        "Settings",
        "preferences-system-symbolic",
    );

    // Header bar: brand, view switcher, search, notifications, account.
    let header = adw::HeaderBar::new();
    let brand = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let brand_icon = gtk::gdk::Texture::from_bytes(&gtk::glib::Bytes::from_static(include_bytes!(
        "../resources/logo.svg"
    )))
    .map(|texture| {
        let image = gtk::Image::from_paintable(Some(&texture));
        image.set_pixel_size(26);
        image
    })
    .unwrap_or_else(|_| {
        let image = gtk::Image::from_icon_name("x-office-document-symbolic");
        image.set_pixel_size(24);
        image
    });
    brand.append(&brand_icon);
    let brand_label = gtk::Label::new(Some("Kernote"));
    brand_label.add_css_class("brand-title");
    brand.append(&brand_label);
    header.pack_start(&brand);

    let switcher = adw::ViewSwitcher::new();
    switcher.set_stack(Some(&stack));
    switcher.set_policy(adw::ViewSwitcherPolicy::Wide);
    header.set_title_widget(Some(&switcher));

    let search_entry = gtk::SearchEntry::new();
    search_entry.set_placeholder_text(Some("Search notes and labels…"));
    search_entry.set_width_chars(16);
    {
        let search = search.clone();
        let notes = notes.clone();
        let stack = stack.clone();
        search_entry.connect_search_changed(move |entry| {
            let query = entry.text().to_string();
            if !query.trim().is_empty() {
                stack.set_visible_child_name("notes");
            }
            *search.borrow_mut() = query;
            notes.refresh_from_cached();
        });
    }
    header.pack_end(&search_entry);

    let notifications_button = gtk::Button::new();
    notifications_button.add_css_class("flat");
    notifications_button.set_tooltip_text(Some("Open notifications"));
    let notifications_content = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    let bell = gtk::Image::from_icon_name("preferences-system-notifications-symbolic");
    notifications_content.append(&bell);
    let notifications_badge = gtk::Label::new(None);
    notifications_badge.add_css_class("badge");
    notifications_badge.add_css_class("badge-date");
    notifications_badge.set_visible(false);
    notifications_content.append(&notifications_badge);
    notifications_button.set_child(Some(&notifications_content));
    header.pack_end(&notifications_button);

    let account_button = gtk::Button::with_label("Sign in");
    account_button.add_css_class("pill");
    header.pack_end(&account_button);

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&stack));
    window.set_content(Some(&toolbar));

    let snapshot = Rc::new(RefCell::new(ClientSnapshot::default()));
    {
        let snapshot = snapshot.clone();
        let window = window.clone();
        let sender = sender.clone();
        account_button.connect_clicked(move |_| {
            present_auth_dialog(&window, &sender, &snapshot.borrow());
        });
    }
    {
        let snapshot = snapshot.clone();
        let window = window.clone();
        let sender = sender.clone();
        notifications_button.connect_clicked(move |_| {
            present_notifications_dialog(&window, &sender, &snapshot.borrow());
        });
    }

    let theme = ThemeController::new();
    let ui = Rc::new(AppUi {
        snapshot: snapshot.clone(),
        notes: notes.clone(),
        due,
        labels,
        rules,
        settings,
        theme,
        notifications_button,
        notifications_badge,
        account_button,
    });

    // Initial render before the event loop starts.
    ui.apply_snapshot(initial);

    // Background snapshot stream.
    {
        let ui = ui.clone();
        gtk::glib::MainContext::default().spawn_local(async move {
            while let Ok(snapshot) = events.recv().await {
                ui.apply_snapshot(snapshot);
            }
        });
    }

    // Network monitor feeds online/offline transitions to the sync worker.
    {
        let monitor = gtk::gio::NetworkMonitor::default();
        let online = monitor.is_network_available();
        if !online {
            send_command(&sender, Command::SetOnline(false));
        }
        let sender = sender.clone();
        monitor.connect_network_changed(move |monitor, _| {
            send_command(&sender, Command::SetOnline(monitor.is_network_available()));
        });
    }

    // Focus changes trigger a lightweight sync pull.
    {
        let sender = sender.clone();
        window.connect_is_active_notify(move |window| {
            if window.is_active() {
                send_command(&sender, Command::SyncNow);
            }
        });
    }

    window.present();
}
