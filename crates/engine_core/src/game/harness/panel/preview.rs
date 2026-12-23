use super::{wrap, Harness, Rect, UIContext, Vec2, SIZE, STEP};
impl Harness {
    pub(super) fn draw_attachment(
        &mut self,
        ui: &mut UIContext,
        x: f32,
        available: f32,
        field_y: f32,
    ) -> bool {
        let Some(attachment) = self.chat.attachment.as_ref() else {
            return false;
        };
        let ink = ui.theme().text.color;
        let mut can_send = true;
        let screenshot = attachment.png_hex.is_some();
        let label = if let Some(source) = self.chat.excerpt() {
            if source.propose {
                "Edit  /  F7 remove"
            } else {
                "Source  /  F7 remove"
            }
        } else if attachment.selection.is_some() {
            "Diagnostics / F7 remove"
        } else if screenshot {
            "Window  /  F10 remove"
        } else {
            "State attached    /    F7 to remove"
        };
        let label = format!("{label}    {}", attachment.size());
        let lines = wrap(
            ui,
            &attachment.preview_text().replace('\t', "    "),
            available,
        );
        let mut shown = &lines[..];
        let heading;
        let label = if attachment.selection.is_some() {
            let count = (((field_y - 151.0) / STEP) as usize).max(1);
            self.preview.source_pages = lines.len().div_ceil(count);
            let page = self
                .preview
                .source_page
                .min(self.preview.source_pages.saturating_sub(1));
            self.preview.source_page = page;
            let start = page * count;
            shown = &lines[start..(start + count).min(lines.len())];
            heading = format!(
                "{label}  {}/{} PgUp/Dn",
                page + 1,
                self.preview.source_pages
            );
            &heading
        } else {
            &label
        };
        ui.label_styled(label, Vec2::new(x, 80.0), ink, SIZE);
        let mut top = 110.0;
        for line in shown {
            can_send &= ui.measure_text_styled(line, SIZE).x <= available;
            ui.label_styled(line, Vec2::new(x, top), ink, SIZE);
            top += STEP;
        }
        can_send &= top < field_y - 40.0;
        if let Some((texture, ratio)) = self.preview.texture.filter(|_| screenshot) {
            let height = (field_y - top - 42.0).min(available / ratio);
            can_send &= height >= 64.0;
            if height > 0.0 {
                ui.image(
                    Rect::new(x, top, height * ratio, height),
                    texture.id,
                    ui::Color::WHITE,
                );
            }
        }
        can_send &= ui.measure_text_styled(label, SIZE).x <= available
            && (!screenshot || self.preview.texture.is_some());
        if can_send {
            let page = if attachment.selection.is_some() {
                self.preview.source_page
            } else {
                0
            };
            let pages = if attachment.selection.is_some() {
                self.preview.source_pages
            } else {
                1
            };
            self.chat
                .context
                .show_range(page as f32, (page + 1) as f32, pages as f32);
        }
        can_send
    }
}
