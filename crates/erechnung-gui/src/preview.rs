//! Custom `iced::widget::canvas::Program` zoom/pan A4 DIN 5008 preview viewport.

use erechnung_core::domain::LetterForm;
use erechnung_render::RgbaPage;
use iced::mouse;
use iced::widget::canvas::{self, Action, Event, Frame, Geometry, Path, Stroke, Text};
use iced::widget::image::Handle;
use iced::{Color, Point, Rectangle, Renderer, Size, Theme, Vector};

use crate::layout_bounds::address_window_top_mm;
use crate::style::CANVAS_BG;

pub const ZOOM_MIN: f32 = 0.4;
pub const ZOOM_MAX: f32 = 3.0;
pub const ZOOM_STEP: f32 = 0.15;

const A4_WIDTH_MM: f32 = 210.0;
const A4_HEIGHT_MM: f32 = 297.0;
const DIN_WINDOW_LEFT_MM: f32 = 20.0;
const DIN_WINDOW_WIDTH_MM: f32 = 85.0;
const DIN_WINDOW_HEIGHT_MM: f32 = 45.0;

#[derive(Debug, Clone)]
pub struct PreviewCanvas<Message> {
    pub page: Option<RgbaPage>,
    pub zoom: f32,
    pub pan: Vector,
    pub din_overlay: bool,
    pub letter_form: LetterForm,
    pub on_zoom: fn(f32) -> Message,
    pub on_pan: fn(Vector) -> Message,
}

#[derive(Debug, Default)]
pub struct PreviewCanvasState {
    dragging_from: Option<Point>,
    pan_at_drag_start: Vector,
}

impl<Message> canvas::Program<Message> for PreviewCanvas<Message> {
    type State = PreviewCanvasState;

    fn update(
        &self,
        state: &mut Self::State,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<Message>> {
        match event {
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                if cursor.position_in(bounds).is_some() {
                    let dy = match *delta {
                        mouse::ScrollDelta::Lines { y, .. } => y,
                        mouse::ScrollDelta::Pixels { y, .. } => y / 60.0,
                    };
                    if dy.abs() > f32::EPSILON {
                        let factor = if dy > 0.0 {
                            1.0 + ZOOM_STEP
                        } else {
                            1.0 / (1.0 + ZOOM_STEP)
                        };
                        let next_zoom = (self.zoom * factor).clamp(ZOOM_MIN, ZOOM_MAX);
                        return Some(Action::publish((self.on_zoom)(next_zoom)).and_capture());
                    }
                }
                None
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(pos) = cursor.position_in(bounds) {
                    state.dragging_from = Some(pos);
                    state.pan_at_drag_start = self.pan;
                    return Some(Action::capture());
                }
                None
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                if let Some(start) = state.dragging_from
                    && let Some(pos) = cursor.position_in(bounds)
                {
                    let delta = Vector::new(pos.x - start.x, pos.y - start.y);
                    let next_pan = state.pan_at_drag_start + delta;
                    return Some(Action::publish((self.on_pan)(next_pan)).and_capture());
                }
                None
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if state.dragging_from.take().is_some() {
                    return Some(Action::capture());
                }
                None
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry<Renderer>> {
        let mut frame = Frame::new(renderer, bounds.size());

        // Dark canvas backdrop
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), CANVAS_BG);

        let Some(page) = &self.page else {
            frame.fill_text(Text {
                content:
                    "No preview rendered yet. Add Seller, Bank Account, Client, and a Line Item."
                        .to_string(),
                position: Point::new(bounds.width * 0.5, bounds.height * 0.5),
                color: Color::from_rgb(0.55, 0.58, 0.66),
                size: 14.0.into(),
                align_x: iced::alignment::Horizontal::Center.into(),
                align_y: iced::alignment::Vertical::Center,
                ..Text::default()
            });
            return vec![frame.into_geometry()];
        };

        let aspect = if page.height > 0 {
            page.width as f32 / page.height as f32
        } else {
            A4_WIDTH_MM / A4_HEIGHT_MM
        };

        // Fit-to-viewport base scale at zoom == 1.0 with comfortable padding.
        let pad = 28.0;
        let avail_w = (bounds.width - pad * 2.0).max(120.0);
        let avail_h = (bounds.height - pad * 2.0).max(160.0);
        let base_h = avail_h.min(avail_w / aspect);
        let base_w = base_h * aspect;

        let draw_w = base_w * self.zoom;
        let draw_h = base_h * self.zoom;
        let origin_x = (bounds.width - draw_w) * 0.5 + self.pan.x;
        let origin_y = (bounds.height - draw_h).max(pad * 2.0) * 0.5 + self.pan.y;

        let page_rect = Rectangle {
            x: origin_x,
            y: origin_y,
            width: draw_w,
            height: draw_h,
        };

        // Drop shadow
        frame.fill_rectangle(
            Point::new(page_rect.x + 6.0, page_rect.y + 8.0),
            page_rect.size(),
            Color::from_rgba(0.0, 0.0, 0.0, 0.45),
        );

        // White paper background
        frame.fill_rectangle(page_rect.position(), page_rect.size(), Color::WHITE);

        // Draw RGBA bitmap rendered by `typst-render` or `hayro`
        let handle = Handle::from_rgba(page.width, page.height, page.data.clone());
        frame.draw_image(page_rect, &handle);

        // Subtle sheet outline
        frame.stroke(
            &Path::rectangle(page_rect.position(), page_rect.size()),
            Stroke::default()
                .with_color(Color::from_rgba(0.16, 0.19, 0.26, 0.8))
                .with_width(1.0),
        );

        // Optional crisp DIN 5008 85 x 45 mm locked address-window overlay
        if self.din_overlay {
            let px_per_mm_x = draw_w / A4_WIDTH_MM;
            let px_per_mm_y = draw_h / A4_HEIGHT_MM;
            let top_mm = address_window_top_mm(self.letter_form);

            let win_pos = Point::new(
                page_rect.x + DIN_WINDOW_LEFT_MM * px_per_mm_x,
                page_rect.y + top_mm * px_per_mm_y,
            );
            let win_size = Size::new(
                DIN_WINDOW_WIDTH_MM * px_per_mm_x,
                DIN_WINDOW_HEIGHT_MM * px_per_mm_y,
            );

            frame.fill_rectangle(
                win_pos,
                win_size,
                Color::from_rgba(0.937, 0.267, 0.267, 0.08),
            );
            frame.stroke(
                &Path::rectangle(win_pos, win_size),
                Stroke::default()
                    .with_color(Color::from_rgb(0.937, 0.267, 0.267))
                    .with_width(1.5),
            );
            frame.fill_text(Text {
                content: format!(
                    "DIN 5008 Form {} (85x45 mm @ {} mm)",
                    self.letter_form.as_str(),
                    top_mm as i32
                ),
                position: Point::new(win_pos.x + 4.0, (win_pos.y - 14.0).max(page_rect.y + 2.0)),
                color: Color::from_rgb(0.86, 0.15, 0.15),
                size: 11.0.into(),
                ..Text::default()
            });
        }

        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if state.dragging_from.is_some() {
            mouse::Interaction::Grabbing
        } else if cursor.position_in(bounds).is_some() {
            mouse::Interaction::Grab
        } else {
            mouse::Interaction::default()
        }
    }
}
