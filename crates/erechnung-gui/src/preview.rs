//! Custom A4 DIN 5008 zoom/pan preview viewport.
//!
//! Renders the rasterized RGBA page via `iced`'s native image renderer inside a
//! strictly clipped layer (avoiding per-frame pixel cloning and `wgpu` canvas
//! `draw_image` atlas/clipping artifacts), topped by a transparent `Canvas`
//! overlay for the optional DIN 5008 address-window guardrail and wheel/drag
//! zoom & pan interaction.

use erechnung_core::domain::LetterForm;
use erechnung_render::RgbaPage;
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Quad};
use iced::advanced::widget::Tree;
use iced::advanced::{Clipboard, Shell, Widget};
use iced::widget::canvas::{self, Action, Event, Frame, Geometry, Path, Stroke, Text};
use iced::widget::image::Handle;
use iced::widget::{Canvas, stack};
use iced::{
    Background, Border, Color, Element, Length, Point, Rectangle, Renderer, Shadow, Size, Theme,
    Vector, mouse,
};

use crate::layout_bounds::address_window_top_mm;
use crate::style::CANVAS_BG;

pub const ZOOM_MIN: f32 = 0.4;
pub const ZOOM_MAX: f32 = 3.0;
pub const ZOOM_STEP: f32 = 0.15;

/// Default preview rasterization density (`1.5 px/pt` -> 893×1263 px for A4).
/// Crisp at 100–150% zoom while fitting comfortably inside a 2048×2048 GPU
/// texture atlas and keeping software rasterization responsive.
pub const PREVIEW_PIXEL_PER_PT: f32 = 1.5;

const A4_WIDTH_MM: f32 = 210.0;
const A4_HEIGHT_MM: f32 = 297.0;
const DIN_WINDOW_LEFT_MM: f32 = 20.0;
const DIN_WINDOW_WIDTH_MM: f32 = 85.0;
const DIN_WINDOW_HEIGHT_MM: f32 = 45.0;

/// A rasterized preview page whose `iced::widget::image::Handle` is allocated
/// once when rendered and cheaply shared (`Arc`) across frames.
#[derive(Debug, Clone)]
pub struct CachedPage {
    pub width: u32,
    pub height: u32,
    pub handle: Handle,
}

impl CachedPage {
    pub fn from_rgba_page(page: RgbaPage) -> Self {
        let width = page.width;
        let height = page.height;
        let handle = Handle::from_rgba(width, height, page.data);
        Self {
            width,
            height,
            handle,
        }
    }
}

/// Compute the local (viewport-relative) A4 page rectangle for a given viewport size.
fn compute_page_rect(
    viewport_size: Size,
    page_w: u32,
    page_h: u32,
    zoom: f32,
    pan: Vector,
) -> Rectangle {
    let aspect = if page_h > 0 {
        page_w as f32 / page_h as f32
    } else {
        A4_WIDTH_MM / A4_HEIGHT_MM
    };

    let pad = 28.0;
    let avail_w = (viewport_size.width - pad * 2.0).max(120.0);
    let avail_h = (viewport_size.height - pad * 2.0).max(160.0);
    let base_h = avail_h.min(avail_w / aspect);
    let base_w = base_h * aspect;

    let draw_w = base_w * zoom;
    let draw_h = base_h * zoom;
    let origin_x = (viewport_size.width - draw_w) * 0.5 + pan.x;
    let origin_y = (viewport_size.height - draw_h).max(pad * 2.0) * 0.5 + pan.y;

    Rectangle {
        x: origin_x,
        y: origin_y,
        width: draw_w,
        height: draw_h,
    }
}

/// Build the composite preview viewport: strictly-clipped native image layer
/// beneath a transparent interactive overlay `Canvas`.
pub fn preview_viewport<'a, Message: 'a>(
    page: Option<CachedPage>,
    zoom: f32,
    pan: Vector,
    din_overlay: bool,
    letter_form: LetterForm,
    on_zoom: fn(f32) -> Message,
    on_pan: fn(Vector) -> Message,
) -> Element<'a, Message> {
    let page_dims = page.as_ref().map(|p| (p.width, p.height));

    let image_layer: Element<'a, Message> = Element::new(PreviewPageLayer { page, zoom, pan });

    let overlay_layer = Canvas::new(PreviewOverlayCanvas {
        page_dims,
        zoom,
        pan,
        din_overlay,
        letter_form,
        on_zoom,
        on_pan,
    })
    .width(Length::Fill)
    .height(Length::Fill);

    stack![image_layer, overlay_layer]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

struct PreviewPageLayer {
    page: Option<CachedPage>,
    zoom: f32,
    pan: Vector,
}

impl<Message> Widget<Message, Theme, Renderer> for PreviewPageLayer {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::Node::new(limits.max())
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let Some(clip) = bounds.intersection(viewport) else {
            return;
        };

        use iced::advanced::Renderer as _;
        use iced::advanced::image::Renderer as ImageRenderer;

        renderer.with_layer(clip, |renderer| {
            // Dark canvas backdrop
            renderer.fill_quad(
                Quad {
                    bounds,
                    border: Border::default(),
                    shadow: Shadow::default(),
                    snap: true,
                },
                Background::Color(CANVAS_BG),
            );

            let Some(page) = &self.page else {
                return;
            };

            let local_rect =
                compute_page_rect(bounds.size(), page.width, page.height, self.zoom, self.pan);
            let page_rect = Rectangle {
                x: bounds.x + local_rect.x,
                y: bounds.y + local_rect.y,
                width: local_rect.width,
                height: local_rect.height,
            };

            // White A4 paper with subtle drop shadow & outline
            renderer.fill_quad(
                Quad {
                    bounds: page_rect,
                    border: Border {
                        color: Color::from_rgba(0.16, 0.19, 0.26, 0.8),
                        width: 1.0,
                        radius: 0.0.into(),
                    },
                    shadow: Shadow {
                        color: Color::from_rgba(0.0, 0.0, 0.0, 0.45),
                        offset: Vector::new(6.0, 8.0),
                        blur_radius: 12.0,
                    },
                    snap: true,
                },
                Background::Color(Color::WHITE),
            );

            // Rasterized page via iced's native image renderer (works cleanly on both wgpu & tiny-skia)
            ImageRenderer::draw_image(
                renderer,
                iced::advanced::image::Image::new(page.handle.clone()),
                page_rect,
                clip,
            );
        });
    }

    fn update(
        &mut self,
        _tree: &mut Tree,
        _event: &iced::Event,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        _shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
    }
}

#[derive(Debug, Clone)]
struct PreviewOverlayCanvas<Message> {
    page_dims: Option<(u32, u32)>,
    zoom: f32,
    pan: Vector,
    din_overlay: bool,
    letter_form: LetterForm,
    on_zoom: fn(f32) -> Message,
    on_pan: fn(Vector) -> Message,
}

#[derive(Debug, Default)]
struct PreviewCanvasState {
    dragging_from: Option<Point>,
    pan_at_drag_start: Vector,
}

impl<Message> canvas::Program<Message> for PreviewOverlayCanvas<Message> {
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

        let Some((page_w, page_h)) = self.page_dims else {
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

        if self.din_overlay {
            let page_rect = compute_page_rect(bounds.size(), page_w, page_h, self.zoom, self.pan);
            let px_per_mm_x = page_rect.width / A4_WIDTH_MM;
            let px_per_mm_y = page_rect.height / A4_HEIGHT_MM;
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
