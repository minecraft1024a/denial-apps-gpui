//! GPUI application lifecycle for Denial Panel.

use gpui::{
    App, Bounds, Focusable, KeyBinding, TitlebarOptions, WindowBackgroundAppearance, WindowBounds,
    WindowOptions, prelude::*, px, size,
};
use gpui_platform::application;

use crate::Cli;
use crate::features::panel::{Back, Panel};

pub const APP_ID: &str = "org.denialwm.Panel";

/// Opens the Panel window and runs until it closes.
pub fn run(cli: &Cli) -> Result<(), String> {
    denial_look::words::register_chinese(crate::words::CHINESE);
    denial_look::words::load();
    let loaded = crate::config::load_current(&cli.set);
    for warning in &loaded.warnings {
        log::warn!("panel: config {}: {}", warning.path, warning.message);
    }
    let page = cli.page.clone();
    application()
        .with_assets(denial_look_gpui::Assets)
        .run(move |cx: &mut App| {
            denial_look_gpui::zoom_app(denial_look::Surface::Window);
            denial_look_gpui::input::bind_keys(cx);
            cx.bind_keys([
                KeyBinding::new("back", Back, None),
                KeyBinding::new("escape", Back, None),
            ]);
            let bounds = Bounds::centered(None, size(px(1000.), px(720.)), cx);
            let open = cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_background: WindowBackgroundAppearance::Transparent,
                    titlebar: Some(TitlebarOptions {
                        title: Some(denial_look::words::tr("Panel").into()),
                        ..Default::default()
                    }),
                    app_id: Some(APP_ID.into()),
                    ..Default::default()
                },
                move |window, cx| cx.new(|cx| Panel::new(loaded, page.clone(), window, cx)),
            );
            cx.spawn(async move |cx| {
                let window = open.await.unwrap();
                let _ = window.update(cx, |view, window, cx| {
                    window.focus(&view.focus_handle(cx), cx);
                });
            })
            .detach();
        });
    Ok(())
}
