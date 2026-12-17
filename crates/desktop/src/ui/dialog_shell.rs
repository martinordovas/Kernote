use adw::prelude::*;
use gtk::prelude::*;
use libadwaita as adw;

/// Build a modal libadwaita dialog with a compact header bar and close button.
pub fn dialog_with_header(
    title: &str,
    content: &impl IsA<gtk::Widget>,
    width: i32,
    height: Option<i32>,
) -> adw::Dialog {
    let dialog = adw::Dialog::new();
    dialog.set_title(title);
    dialog.set_content_width(width);
    if let Some(height) = height {
        dialog.set_content_height(height);
    }
    dialog.set_follows_content_size(height.is_none());

    let toolbar = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();
    header.set_show_title(false);
    header.set_show_start_title_buttons(false);
    header.set_show_end_title_buttons(false);
    header.set_title_widget(Some(&adw::WindowTitle::new(title, "")));

    let close = gtk::Button::from_icon_name("window-close-symbolic");
    close.add_css_class("flat");
    close.set_tooltip_text(Some("Close"));
    let dialog_clone = dialog.clone();
    close.connect_clicked(move |_| {
        dialog_clone.close();
    });
    header.pack_end(&close);
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(content));
    dialog.set_child(Some(&toolbar));
    dialog
}
