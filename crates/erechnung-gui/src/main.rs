//! Entrypoint for the `erechnung-gui` desktop application.

use erechnung_gui::state::App;
use erechnung_gui::views;
use iced::{Size, Theme};

fn main() -> iced::Result {
    iced::application(App::boot, App::update, views::view)
        .title(|_app: &App| "erechnung — E-Rechnung Desktop".to_string())
        .theme(|_app: &App| Theme::Dark)
        .subscription(App::subscription)
        .window_size(Size::new(1360.0, 860.0))
        .run()
}
