//! Accessibility checks: the shell chrome must expose names to a screen reader (AccessKit).

#[cfg(test)]
mod tests {
    use eframe::egui;

    /// The labels of every node AccessKit would hand to a screen reader for one frame.
    fn labels(add: impl FnMut(&mut egui::Ui)) -> Vec<String> {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut add = add;
        let out = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| add(ui));
        });
        let update = out
            .platform_output
            .accesskit_update
            .expect("accesskit enabled");
        update
            .nodes
            .iter()
            .filter_map(|(_, n)| n.label().or_else(|| n.value()).map(str::to_string))
            .collect()
    }

    #[test]
    fn icon_buttons_are_named_by_their_tip() {
        let l = labels(|ui| {
            crate::theme::icon_button(ui, "t", "Switch dark and light theme", |_, _, _, _| {});
        });
        assert!(
            l.iter().any(|s| s == "Switch dark and light theme"),
            "{l:?}"
        );
    }

    #[test]
    fn switch_exposes_a_checkbox() {
        let mut on = true;
        let l = labels(|ui| {
            crate::controls::switch(ui, &mut on);
        });
        assert!(l.iter().any(|s| s == "switch"), "{l:?}");
    }
}
