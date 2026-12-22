//! Excel data appendices: contents sheet, one sheet per table, one per figure.

use super::model::*;
use crate::ReportError;
use acd_core::symbols::plain_text as pt;
use rust_xlsxwriter::{Format, FormatAlign, FormatBorder, Workbook};

fn sheet_name(prefix: &str, n: &str, title: &str, used: &mut Vec<String>) -> String {
    let clean: String = title
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let mut name = format!("{prefix}{n}_{clean}");
    name.truncate(31);
    let mut k = 2;
    while used.contains(&name) {
        name = format!("{}{k}", &name[..name.len().min(28)]);
        k += 1;
    }
    used.push(name.clone());
    name
}

pub fn workbook(r: &Report) -> Result<Vec<u8>, ReportError> {
    let mut wb = Workbook::new();
    let head = Format::new()
        .set_bold()
        .set_font_color(0xFFFFFF)
        .set_background_color(0x1F3A5F)
        .set_border(FormatBorder::Thin)
        .set_align(FormatAlign::Center);
    let bold = Format::new().set_bold();
    let mut used = vec!["Contents".to_string()];
    let tables = r.tables();
    let figs = r.figures();
    let mut index: Vec<(String, String, String)> = Vec::new();
    {
        let ws = wb.add_worksheet();
        ws.set_name("Contents")?;
    }
    for (n, t) in &tables {
        let name = sheet_name("T", n, &pt(&t.caption), &mut used);
        let ws = wb.add_worksheet();
        ws.set_name(&name)?;
        ws.write_with_format(0, 0, pt(&format!("Table {n}. {}", t.caption)), &bold)?;
        for (c, h) in t.header.iter().enumerate() {
            ws.write_with_format(2, c as u16, pt(h), &head)?;
            ws.set_column_width(c as u16, if c == 0 { 38.0 } else { 16.0 })?;
        }
        for (ri, row) in t.rows.iter().enumerate() {
            for (c, cell) in row.iter().enumerate() {
                let r0 = 3 + ri as u32;
                match cell.parse::<f64>() {
                    Ok(v) if v.is_finite() && c > 0 => ws.write_number(r0, c as u16, v)?,
                    _ => ws.write_string(r0, c as u16, pt(cell))?,
                };
            }
        }
        ws.set_freeze_panes(3, 0)?;
        if !t.note.is_empty() {
            ws.write_string(4 + t.rows.len() as u32, 0, pt(&t.note))?;
        }
        index.push((format!("Table {n}"), pt(&t.caption), name));
    }
    for (n, f) in &figs {
        let name = sheet_name("F", n, &pt(&f.caption), &mut used);
        let ws = wb.add_worksheet();
        ws.set_name(&name)?;
        ws.write_with_format(0, 0, pt(&format!("Figure {n}. {}", f.caption)), &bold)?;
        let mut col = 0u16;
        for s in &f.series {
            ws.write_with_format(2, col, pt(&format!("{} [{}]", s.name, f.x_label)), &head)?;
            ws.write_with_format(
                2,
                col + 1,
                pt(&format!("{} [{}]", s.name, f.y_label)),
                &head,
            )?;
            ws.set_column_width(col, 22.0)?;
            ws.set_column_width(col + 1, 22.0)?;
            for (i, &(x, y)) in s.pts.iter().enumerate() {
                if x.is_finite() && y.is_finite() {
                    ws.write_number(3 + i as u32, col, x)?;
                    ws.write_number(3 + i as u32, col + 1, y)?;
                }
            }
            col += 2;
        }
        index.push((format!("Figure {n}"), pt(&f.caption), name));
    }
    let ws = wb.worksheet_from_name("Contents")?;
    ws.write_with_format(0, 0, &r.title, &bold)?;
    for (i, (k, v)) in r.meta.iter().enumerate() {
        ws.write_string(1 + i as u32, 0, k)?;
        ws.write_string(1 + i as u32, 1, v)?;
    }
    let base = 3 + r.meta.len() as u32;
    for (c, h) in ["Item", "Caption", "Sheet"].iter().enumerate() {
        ws.write_with_format(base, c as u16, *h, &head)?;
    }
    for (i, (a, b, s)) in index.iter().enumerate() {
        ws.write_string(base + 1 + i as u32, 0, a)?;
        ws.write_string(base + 1 + i as u32, 1, b)?;
        ws.write_url_with_text(
            base + 1 + i as u32,
            2,
            format!("internal:'{s}'!A1").as_str(),
            s,
        )?;
    }
    ws.set_column_width(0, 14.0)?;
    ws.set_column_width(1, 70.0)?;
    ws.set_column_width(2, 34.0)?;
    r.stamp.sheets(&mut wb);
    Ok(wb.save_to_buffer()?)
}
