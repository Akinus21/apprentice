// Apprentice — a native Linux desktop app for Muse.
//
// Muse has no Linux client and no public agent API, so Apprentice takes
// the same route as Meta's own Mac app: the Muse web app inside a native
// window, with the native extras a browser tab can't have — a persistent
// signed-in session, a quick-chat window on a global hotkey, desktop
// notifications, and keyboard-first chrome.
//
// Stack: Rust + GTK4 + libadwaita + WebKitGTK 6.0.

use std::cell::RefCell;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{gdk, gio, glib};
use libadwaita as adw;
use adw::prelude::*;
use webkit6::prelude::*;
use webkit6::{
    Download, NavigationAction, NetworkSession, PermissionRequest, Settings, WebView,
};

const APP_ID: &str = "com.akinus21.Apprentice";
const HOME_URL: &str = "https://muse.ai";

thread_local! {
    /// One shared network session for every window: same cookies, same
    /// login, same cache. Data lives under the standard XDG dirs in an
    /// `apprentice` subdir, so the sign-in survives restarts.
    static SESSION: RefCell<Option<NetworkSession>> = const { RefCell::new(None) };
}

fn session() -> NetworkSession {
    SESSION.with(|slot| {
        let mut slot = slot.borrow_mut();
        if let Some(session) = slot.as_ref() {
            return session.clone();
        }
        let data_dir = glib::user_data_dir().join("apprentice");
        let cache_dir = glib::user_cache_dir().join("apprentice");
        let session = NetworkSession::new(
            data_dir.to_str(),
            cache_dir.to_str(),
        );
        // WebKitGTK quirk (verified empirically, Dec 5 2026): a
        // NetworkSession built from data/cache dirs persists web
        // storage (localStorage, IndexedDB) but NOT cookies — the
        // session's cookie manager keeps cookies in memory unless a
        // persistent store is set explicitly. Without this, the
        // muse.ai login cookie died with the process and every
        // launch demanded a fresh sign-in.
        if let Some(cm) = session.cookie_manager() {
            let cookie_db = data_dir.join("cookies.sqlite");
            if let Some(p) = cookie_db.to_str() {
                cm.set_persistent_storage(p, webkit6::CookiePersistentStorage::Sqlite);
            }
        }
        wire_downloads(&session);
        *slot = Some(session.clone());
        session
    })
}

fn wire_downloads(session: &NetworkSession) {
    session.connect_download_started(|_, download| {
        let download = download.clone();
        download.connect_decide_destination(move |dl: &Download, suggested| {
            let name = if suggested.is_empty() {
                "download"
            } else {
                suggested
            };
            let dir = glib::user_special_dir(glib::UserDirectory::Downloads)
                .unwrap_or_else(|| glib::home_dir().join("Downloads"));
            let mut dest = dir.join(name);
            // Don't clobber an existing file: file.txt -> file-1.txt, ...
            if dest.exists() {
                let stem = dest
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let ext = dest
                    .extension()
                    .map(|s| s.to_string_lossy().into_owned());
                for n in 1..1000 {
                    let candidate = match &ext {
                        Some(ext) => dir.join(format!("{stem}-{n}.{ext}")),
                        None => dir.join(format!("{stem}-{n}")),
                    };
                    if !candidate.exists() {
                        dest = candidate;
                        break;
                    }
                }
            }
            if let Some(path) = dest.to_str() {
                dl.set_destination(path);
            }
            true
        });
        download.connect_failed(|_, error| {
            eprintln!("apprentice: download failed: {error}");
        });
    });
}

fn webview_settings() -> Settings {
    let settings = Settings::new();
    // Voice: let the web app use the mic/camera and WebRTC, and don't
    // require a click before media can play (voice calls).
    settings.set_enable_media_stream(true);
    settings.set_enable_webrtc(true);
    settings.set_media_playback_requires_user_gesture(false);
    // Popups (sign-in flows) are handled by the `create` signal and loaded
    // in the same view.
    settings.set_javascript_can_open_windows_automatically(true);
    settings.set_user_agent_with_application_details(
        Some("Apprentice"),
        Some(env!("CARGO_PKG_VERSION")),
    );
    settings
}

fn is_muse_host(uri: &str) -> bool {
    // Permission grants (mic, camera, notifications) are for Muse itself.
    uri.starts_with("https://muse.ai") || uri.starts_with("https://www.muse.ai")
}

fn make_webview(app: &adw::Application) -> WebView {
    let webview = WebView::builder()
        .network_session(&session())
        .settings(&webview_settings())
        .build();

    // window.open / target=_blank: load in this same view instead of
    // dropping the navigation (sign-in flows rely on this).
    webview.connect_create(|webview, action: &NavigationAction| {
        if let Some(request) = action.request() {
            if let Some(uri) = request.uri() {
                webview.load_uri(&uri);
            }
        }
        None
    });

    // Mic/camera (voice) and web notifications: allowed for muse.ai only.
    let webview_weak = webview.downgrade();
    webview.connect_permission_request(move |_, request: &PermissionRequest| {
        let uri = webview_weak
            .upgrade()
            .and_then(|wv| wv.uri())
            .unwrap_or_default();
        if is_muse_host(&uri) {
            request.allow();
        } else {
            request.deny();
        }
        true
    });

    // Web notifications -> real desktop notifications.
    let app_clone = app.clone();
    webview.connect_show_notification(move |_, notification| {
        let note = gio::Notification::new(&notification.title().unwrap_or_default());
        if let Some(body) = notification.body() {
            note.set_body(Some(&body));
        }
        app_clone.send_notification(Some("web-notification"), &note);
        true
    });

    webview.load_uri(HOME_URL);
    webview
}

thread_local! {
    /// Keeps the gtk.css file monitor alive for the app's lifetime.
    static THEME_MONITOR: RefCell<Option<gio::FileMonitor>> = const { RefCell::new(None) };
}

/// Follow Noctalia's theme dynamically — no baked-in colors.
///
/// Noctalia's template engine renders the active palette into
/// ~/.config/gtk-4.0/gtk.css (libadwaita's named colors) on every theme
/// change. GTK loads that file itself at startup; what it does not do is
/// reload it when the file changes under a running app. So Apprentice
/// loads the same file through its own provider (added after GTK's, at
/// the same priority, so it wins ties) and re-loads it whenever the file
/// changes: switch the Noctalia palette and the window recolors live.
/// On systems without that file, the app is simply stock Adwaita
/// following the system dark/light preference.
fn install_theme_following() {
    // Dark/light follows the system (on Niello, Noctalia drives it).
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::Default);

    let path = glib::user_config_dir().join("gtk-4.0").join("gtk.css");
    let provider = gtk4::CssProvider::new();
    if path.exists() {
        provider.load_from_path(&path);
    }
    let Some(display) = gdk::Display::default() else {
        return;
    };
    gtk4::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk4::STYLE_PROVIDER_PRIORITY_USER,
    );

    let file = gio::File::for_path(&path);
    let monitor = file
        .monitor_file(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE)
        .ok();
    if let Some(monitor) = monitor {
        let watch_path = path.clone();
        monitor.connect_changed(move |_, _, _, _| {
            if watch_path.exists() {
                provider.load_from_path(&watch_path);
            }
        });
        THEME_MONITOR.with(|slot| *slot.borrow_mut() = Some(monitor));
    }
}

fn install_keys(window: &adw::ApplicationWindow, webview: &WebView) {
    let controller = gtk4::EventControllerKey::new();
    let webview = webview.clone();
    let window = window.clone();
    let window_in_closure = window.clone();
    controller.connect_key_pressed(move |_, keyval, _, state| {
        let ctrl = state.contains(gdk::ModifierType::CONTROL_MASK);
        let name = keyval.name().unwrap_or_default();
        match (ctrl, name.as_str()) {
            (_, "F5") => webview.reload(),
            (true, "r") => webview.reload(),
            (true, "q") => window_in_closure.close(),
            (true, "plus") | (true, "equal") | (true, "KP_Add") => {
                webview.set_zoom_level(webview.zoom_level() * 1.1);
            }
            (true, "minus") | (true, "KP_Subtract") => {
                webview.set_zoom_level(webview.zoom_level() / 1.1);
            }
            (true, "0") | (true, "KP_0") => webview.set_zoom_level(1.0),
            _ => return glib::Propagation::Proceed,
        }
        glib::Propagation::Stop
    });
    window.add_controller(controller);
}

struct Windows {
    main: RefCell<Option<adw::ApplicationWindow>>,
    quick: RefCell<Option<adw::ApplicationWindow>>,
    /// True once `apprentice --background` has held the application so it
    /// stays resident (notifications, instant quick chat) with no window.
    held: std::cell::Cell<bool>,
}

fn build_window(
    app: &adw::Application,
    windows: &Rc<Windows>,
    quick: bool,
) -> adw::ApplicationWindow {
    let webview = make_webview(app);

    let title = adw::WindowTitle::new(
        if quick { "Apprentice — Quick Chat" } else { "Apprentice" },
        "",
    );
    webview.connect_notify_local(
        Some("title"),
        glib::clone!(#[weak] title, move |wv: &WebView, _| {
            if let Some(page_title) = wv.title() {
                title.set_subtitle(&page_title);
            }
        }),
    );

    let back = gtk4::Button::from_icon_name("go-previous-symbolic");
    back.set_tooltip_text(Some("Back"));
    let forward = gtk4::Button::from_icon_name("go-next-symbolic");
    forward.set_tooltip_text(Some("Forward"));
    let reload = gtk4::Button::from_icon_name("view-refresh-symbolic");
    reload.set_tooltip_text(Some("Reload (Ctrl+R)"));

    back.connect_clicked(glib::clone!(#[weak] webview, move |_| webview.go_back()));
    forward.connect_clicked(glib::clone!(#[weak] webview, move |_| webview.go_forward()));
    reload.connect_clicked(glib::clone!(#[weak] webview, move |_| webview.reload()));

    let back_c = back.clone();
    let forward_c = forward.clone();
    webview.connect_load_changed(move |wv, _| {
        back_c.set_sensitive(wv.can_go_back());
        forward_c.set_sensitive(wv.can_go_forward());
    });
    back.set_sensitive(false);
    forward.set_sensitive(false);

    let header = adw::HeaderBar::new();
    header.pack_start(&back);
    header.pack_start(&forward);
    header.pack_start(&reload);
    header.set_title_widget(Some(&title));

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title(if quick { "Apprentice — Quick Chat" } else { "Apprentice" })
        .default_width(if quick { 520 } else { 1100 })
        .default_height(if quick { 680 } else { 760 })
        .build();

    let layout = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    layout.append(&header);
    webview.set_vexpand(true);
    webview.set_hexpand(true);
    layout.append(&webview);
    window.set_content(Some(&layout));

    install_keys(&window, &webview);

    // Forget the window when it closes so the next launch rebuilds it.
    let slot_windows = windows.clone();
    window.connect_destroy(move |win| {
        let mut main = slot_windows.main.borrow_mut();
        if main.as_ref() == Some(win) {
            *main = None;
            return;
        }
        drop(main);
        let mut quick_slot = slot_windows.quick.borrow_mut();
        if quick_slot.as_ref() == Some(win) {
            *quick_slot = None;
        }
    });

    window
}

fn present_window(app: &adw::Application, windows: &Rc<Windows>, quick: bool) {
    let slot = if quick { &windows.quick } else { &windows.main };
    let mut slot = slot.borrow_mut();
    if let Some(window) = slot.as_ref() {
        window.present();
        return;
    }
    let window = build_window(app, windows, quick);
    *slot = Some(window.clone());
    drop(slot);
    window.present();
}

fn main() -> glib::ExitCode {
    let app = adw::Application::builder()
        .application_id(APP_ID)
        .flags(gio::ApplicationFlags::HANDLES_COMMAND_LINE)
        .build();

    let windows = Rc::new(Windows {
        main: RefCell::new(None),
        quick: RefCell::new(None),
        held: std::cell::Cell::new(false),
    });

    app.connect_startup(|_| install_theme_following());

    let w = windows.clone();
    app.connect_activate(move |app| present_window(app, &w, false));

    let w = windows.clone();
    app.connect_command_line(move |app, cmdline| {
        let args = cmdline.arguments();
        if args.iter().any(|arg| arg == "--background") {
            // Resident mode (the systemd user service uses this): hold
            // the app open with no window, so notifications arrive and
            // quick chat is instant. Later launches present windows on
            // this same instance.
            if !w.held.get() {
                app.hold();
                w.held.set(true);
            }
            return glib::ExitCode::SUCCESS;
        }
        let quick = args.iter().any(|arg| arg == "--quick-chat");
        present_window(app, &w, quick);
        glib::ExitCode::SUCCESS
    });

    app.run()
}
