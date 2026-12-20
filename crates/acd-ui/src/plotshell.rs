//! Shared plot chrome: a small export row (PNG of the plot, CSV of the plotted data) under a plot.
//!
//! The PNG is a crop of the frame the window draws, so it looks exactly like the plot on screen.
//! Saving goes through one place: a file dialog on Windows and macOS and in the browser (a download),
//! a file in the current folder elsewhere. The result shows on the status line.

use crate::controls::{self, Kind};
use eframe::egui::{self, Rect};

/// What a PNG request carries through the screenshot round trip.
#[derive(Clone)]
struct Shot {
    name: String,
    rect: Rect,
}

fn status_id() -> egui::Id {
    egui::Id::new("plotshell-status")
}

/// The export row. `csv` builds the file text only when the button is pressed.
pub fn bar(ui: &mut egui::Ui, name: &str, plot: Rect, csv: impl FnOnce() -> String) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Export").small().weak());
        if controls::button(ui, "PNG", Kind::Ghost)
            .on_hover_text("Save the plot as a picture")
            .clicked()
        {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::new(
                    Shot {
                        name: name.to_string(),
                        // The plot's own rect leaves out the tick numbers and axis titles.
                        rect: Rect::from_min_max(
                            plot.min - egui::vec2(52.0, 4.0),
                            plot.max + egui::vec2(4.0, 44.0),
                        ),
                    },
                )));
            ui.ctx().request_repaint();
        }
        if controls::button(ui, "CSV", Kind::Ghost)
            .on_hover_text("Save the plotted numbers as a table (display units)")
            .clicked()
        {
            save(ui.ctx(), &format!("{name}.csv"), csv().into_bytes());
        }
    });
}

/// Write `bytes` as `name` (see the module comment) and leave a message for the status line.
pub fn save(ctx: &egui::Context, name: &str, bytes: Vec<u8>) {
    let msg: String;
    #[cfg(target_arch = "wasm32")]
    {
        crate::plat::web::download(name, bytes);
        msg = format!("Saving {name}…");
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        #[cfg(any(windows, target_os = "macos"))]
        let path = rfd::FileDialog::new().set_file_name(name).save_file();
        #[cfg(not(any(windows, target_os = "macos")))]
        let path = Some(std::path::PathBuf::from(name));
        msg = match path {
            Some(p) => match std::fs::write(&p, bytes) {
                Ok(()) => format!("Wrote {}", p.display()),
                Err(e) => format!("Cannot write {}: {e}", p.display()),
            },
            None => return,
        };
    }
    ctx.data_mut(|d| d.insert_temp(status_id(), msg));
}

/// Finish PNG requests and return a message for the status line, if there is one.
/// Call once per frame.
pub fn poll(ctx: &egui::Context) -> Option<String> {
    let shots: Vec<(Shot, std::sync::Arc<egui::ColorImage>)> = ctx.input(|i| {
        i.events
            .iter()
            .filter_map(|e| match e {
                egui::Event::Screenshot {
                    image, user_data, ..
                } => user_data
                    .data
                    .as_ref()
                    .and_then(|d| d.downcast_ref::<Shot>().cloned())
                    .map(|s| (s, image.clone())),
                _ => None,
            })
            .collect()
    });
    for (shot, img) in shots {
        match crop_png(&img, shot.rect, ctx.pixels_per_point()) {
            Some(bytes) => save(ctx, &format!("{}.png", shot.name), bytes),
            None => ctx.data_mut(|d| {
                d.insert_temp(status_id(), "Cannot save the plot picture".to_string())
            }),
        }
    }
    ctx.data_mut(|d| d.remove_temp::<String>(status_id()))
}

/// The part of `img` under `rect` (in points) as PNG bytes.
fn crop_png(img: &egui::ColorImage, rect: Rect, ppp: f32) -> Option<Vec<u8>> {
    let (w, h) = (img.width() as f32, img.height() as f32);
    let x0 = (rect.min.x * ppp).floor().clamp(0.0, w) as usize;
    let y0 = (rect.min.y * ppp).floor().clamp(0.0, h) as usize;
    let x1 = (rect.max.x * ppp).ceil().clamp(0.0, w) as usize;
    let y1 = (rect.max.y * ppp).ceil().clamp(0.0, h) as usize;
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let (cw, ch) = (x1 - x0, y1 - y0);
    let mut rgba = Vec::with_capacity(cw * ch * 4);
    for y in y0..y1 {
        for x in x0..x1 {
            rgba.extend_from_slice(&img.pixels[y * img.width() + x].to_array());
        }
    }
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, cw as u32, ch as u32);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc.write_header().ok()?;
        w.write_image_data(&rgba).ok()?;
    }
    Some(out)
}

/// One CSV line with fields quoted where needed.
pub fn csv_row(cells: &[String]) -> String {
    let mut s = cells
        .iter()
        .map(|c| {
            if c.contains([',', '"', '\n']) {
                format!("\"{}\"", c.replace('"', "\"\""))
            } else {
                c.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(",");
    s.push('\n');
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_quotes_only_when_needed() {
        let r = csv_row(&["a".into(), "b,c".into(), "d\"e".into()]);
        assert_eq!(r, "a,\"b,c\",\"d\"\"e\"\n");
    }

    #[test]
    fn crop_has_the_requested_size() {
        let img = egui::ColorImage::filled([40, 30], egui::Color32::RED);
        let bytes = crop_png(
            &img,
            Rect::from_min_max([5.0, 4.0].into(), [25.0, 24.0].into()),
            1.0,
        )
        .unwrap();
        let dec = png::Decoder::new(std::io::Cursor::new(bytes));
        let r = dec.read_info().unwrap();
        assert_eq!((r.info().width, r.info().height), (20, 20));
        assert!(crop_png(&img, Rect::NOTHING, 1.0).is_none());
    }
}
