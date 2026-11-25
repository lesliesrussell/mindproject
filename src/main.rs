//! mind — keyboard-driven mind maps and diagrams.
//!
//! Usage: `mind [path/to/map.mind ...]`

mod app;
mod doc;
mod export;
mod keys;
mod layout;
mod search;
mod theme;
mod view;

use gpui::Application;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!(
            "mind — keyboard-driven mind maps and diagrams\n\nUsage: mind [FILE.mind ...]\n\n\
             Each file opens in its own window. With no file, starts an untitled mind map.\n\
             Press ? in the app for every key."
        );
        return;
    }
    Application::new().run(move |cx| {
        view::load_fonts(cx);
        if args.is_empty() {
            view::open_map_window(cx, None, false);
        }
        for a in &args {
            view::open_map_window(cx, Some(app::expand_path(a)), false);
        }
        cx.on_window_closed(|cx| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        cx.activate(true);
    });
}
