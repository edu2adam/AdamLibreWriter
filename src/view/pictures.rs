//! Las imágenes del documento: las prepara en otro hilo, para no trabar la ventana, y las
//! dibuja.

use crate::model::picture::Picture;
use eframe::egui::{self, Color32, ColorImage, Pos2, Rect, TextureHandle, TextureOptions, pos2};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

/// Lado más grande con el que se las muestra, en píxeles. En el archivo quedan completas.
const LARGEST: u32 = 2048;
/// Las que son más chicas que esto se preparan en el momento, y no se ven aparecer.
const SMALL: u32 = 256 * 256;

/// La misma imagen cada vez a la mitad: dibujar chiquita una foto grande la deja dentada.
type Levels<T> = Vec<T>;

enum State {
    Loading(Receiver<Levels<ColorImage>>),
    Ready(Levels<TextureHandle>),
    Failed,
}

#[derive(Default)]
pub struct Pictures {
    known: HashMap<usize, State>,
    /// Las que se vieron en este cuadro.
    used: HashSet<usize>,
}

fn load(picture: Picture) -> Option<Levels<ColorImage>> {
    let mut image = picture.source().decode()?;
    if image.width().max(image.height()) > LARGEST {
        image = image.thumbnail(LARGEST, LARGEST);
    }
    let mut image = image.into_rgba8();
    let mut levels = Vec::new();
    loop {
        let (width, height) = image.dimensions();
        let size = [width as usize, height as usize];
        levels.push(ColorImage::from_rgba_unmultiplied(size, image.as_raw()));
        if width.min(height) < 32 {
            return Some(levels);
        }
        image = image::imageops::thumbnail(&image, width / 2, height / 2);
    }
}

fn textures(ctx: &egui::Context, picture: Picture, levels: Levels<ColorImage>) -> State {
    let load = |(level, image)| {
        let name = format!("imagen {} nivel {level}", picture.id());
        ctx.load_texture(name, image, TextureOptions::LINEAR)
    };
    State::Ready(levels.into_iter().enumerate().map(load).collect())
}

/// La más chica que alcanza para esa cantidad de píxeles.
fn level(levels: &[TextureHandle], width: f32) -> Option<&TextureHandle> {
    let enough = |t: &&TextureHandle| t.resolution()[0] as f32 >= width * 0.8;
    levels.iter().rev().find(enough).or(levels.first())
}

impl Pictures {
    pub fn draw(&mut self, painter: &egui::Painter, picture: Picture, rect: Rect) {
        let ctx = painter.ctx();
        self.used.insert(picture.id());
        let state = self.known.entry(picture.id()).or_insert_with(|| {
            let source = picture.source();
            if source.width * source.height <= SMALL {
                return load(picture).map_or(State::Failed, |i| textures(ctx, picture, i));
            }
            let (send, receive) = channel();
            let repaint = ctx.clone();
            std::thread::spawn(move || {
                // Si falla, `send` se cierra sin haber mandado nada.
                if let Some(levels) = load(picture) {
                    let _ = send.send(levels);
                }
                repaint.request_repaint();
            });
            State::Loading(receive)
        });
        if let State::Loading(receive) = state {
            match receive.try_recv() {
                Ok(levels) => *state = textures(ctx, picture, levels),
                Err(TryRecvError::Disconnected) => *state = State::Failed,
                Err(TryRecvError::Empty) => {}
            }
        }
        match state {
            State::Ready(levels) => {
                let whole = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
                if let Some(texture) = level(levels, rect.width() * ctx.pixels_per_point()) {
                    painter.image(texture.id(), rect, whole, Color32::WHITE);
                }
            }
            State::Loading(_) => {
                painter.rect_filled(rect, 0.0, Color32::from_gray(235));
            }
            State::Failed => {
                painter.rect_filled(rect, 0.0, Color32::from_gray(235));
                let font = egui::FontId::proportional(13.0);
                let text = "Imagen dañada";
                let center = egui::Align2::CENTER_CENTER;
                painter.text(rect.center(), center, text, font, Color32::from_gray(90));
            }
        }
    }

    /// Libera las que no se ven hace rato, si hay muchas.
    pub fn finish(&mut self) {
        const MANY: usize = 60;
        if self.known.len() > MANY {
            let used = &self.used;
            self.known.retain(|id, _| used.contains(id));
        }
        self.used.clear();
    }
}
