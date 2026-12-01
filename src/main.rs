//! LFG+ Helper: lives in the tray (the notification area on Windows, the menu bar on macOS, the tray on Linux) and
//! uploads what the LFG+ addon holds whenever the game writes it. The command line is in `cli.rs`.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::ffi::OsStr;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use lfgplus_helper::cli::{self, Options, SITE};
use lfgplus_helper::data::{self, DATA_SITE, HttpFetch};
use lfgplus_helper::engine::{self, Engine, Status};
use lfgplus_helper::icon::{TRAY_ZOOM, decode_tga, zoomed};
use lfgplus_helper::state::State;
use lfgplus_helper::upload::HttpUploader;
use lfgplus_helper::{VERSION, install, instance, notice, startup, update, user_agent, wow};
use tao::event::{Event, StartCause};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

const APP_NAME: &str = "LFG+ Helper";

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn engine_for(o: &Options) -> Engine<HttpUploader> {
    let mut engine = Engine::new(HttpUploader::new(&o.api), o.state.clone());
    if let Some(wow) = &o.wow
        && engine.state.wow.as_ref() != Some(wow)
    {
        engine.choose_wow(wow.clone());
    }
    engine
}

/// A window with one message and an OK button.
fn tell(text: &str) {
    rfd::MessageDialog::new().set_title(APP_NAME).set_description(text).set_buttons(rfd::MessageButtons::Ok).show();
}

fn main() {
    let o = match cli::parse(std::env::args().skip(1), std::env::var("LFGPLUS_API").ok()) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };
    if o.version {
        println!("{VERSION}");
        return;
    }
    if o.list {
        let engine = engine_for(&o);
        for root in engine.roots() {
            println!("searching {}", root.display());
        }
        for file in lfgplus_helper::wow::saved_files(&engine.roots()) {
            println!("found {}", file.path.display());
        }
        return;
    }
    if o.once {
        let mut engine = engine_for(&o);
        let status = engine.tick(now(), true);
        let data_ok = engine.refresh_data(DATA_SITE, &mut HttpFetch::new(), now());
        for line in &engine.journal {
            println!("{line}");
        }
        println!("{}", engine::status_line(&status, now()));
        instance::log(&o.state, &mut engine.journal, now());
        std::process::exit(if data_ok && matches!(status, Status::Ready(_)) { 0 } else { 1 });
    }
    // One helper at a time. A second one says where the first is, and whether quitting it would update it.
    let Some(mut lock) = instance::lock(&o.state) else {
        tell(&notice::already_running(instance::running_version(&o.state).as_deref(), VERSION));
        return;
    };
    if let Some(target) = install_target(&o) {
        match move_to(&target, &o, lock) {
            Some(still_here) => lock = still_here,
            None => return,
        }
    }
    instance::note_running(&o.state, VERSION);
    run_tray(o, lock);
}

/// Where a player's own start should copy itself, when it isn't running from there already.
fn install_target(o: &Options) -> Option<PathBuf> {
    if !startup::players_start(o.plain, VERSION) {
        return None;
    }
    let target = install::install_path()?;
    let exe = std::env::current_exe().ok()?;
    install::needs_install(&exe, &target).then_some(target)
}

/// Copies this program to `target` and starts it from there. None when that copy is running now and this one should
/// stop; otherwise the lock to carry on here with (the copy couldn't be made or started).
fn move_to(target: &Path, o: &Options, lock: File) -> Option<File> {
    let exe = std::env::current_exe().ok();
    let copied = exe.as_deref().map(|exe| install::install(exe, target));
    if let Some(Err(e)) = &copied {
        instance::log(&o.state, &mut vec![format!("couldn't install to {}: {e}", target.display())], now());
    }
    if !matches!(copied, Some(Ok(()))) {
        return Some(lock);
    }
    // The copy takes the lock as it starts, so let go of it first.
    drop(lock);
    if std::process::Command::new(target).spawn().is_ok() {
        return None;
    }
    instance::lock(&o.state)
}

enum Command {
    UploadNow,
    ChooseWow(PathBuf),
    Autostart(bool),
    UpdateData(bool),
}

enum UserEvent {
    /// The status line.
    Status(String),
    /// A newer release.
    Update(String),
    Menu(MenuEvent),
}

/// The background pass: looks every `interval` seconds, or at once when the tray asks; once a day asks about a newer
/// release; about once a day, at a time that drifts, brings the installed data add-ons up to date (sooner after a
/// failure, and at once after the WoW folder changes or the player turns it back on).
fn spawn_worker(o: &Options, proxy: EventLoopProxy<UserEvent>) -> Sender<Command> {
    let (tx, rx) = mpsc::channel();
    let mut engine = engine_for(o);
    let (interval, state_file) = (Duration::from_secs(o.interval), o.state.clone());
    std::thread::spawn(move || {
        let mut force = true;
        let mut next_check = 0;
        let mut next_data = data::first_check(now(), engine.state.data_checked, data::roll());
        let mut fetch = HttpFetch::new();
        loop {
            let status = engine.tick(now(), force);
            instance::log(&state_file, &mut engine.journal, now());
            if proxy.send_event(UserEvent::Status(engine::status_line(&status, now()))).is_err() {
                return;
            }
            if now() >= next_data {
                let ok = engine.refresh_data(DATA_SITE, &mut fetch, now());
                instance::log(&state_file, &mut engine.journal, now());
                next_data = data::next_check(now(), ok, data::roll());
            }
            if update::parse(VERSION).is_some() && now() >= next_check {
                next_check = now() + update::CHECK_EVERY;
                if let Some(latest) = update::latest(update::RELEASES, &user_agent())
                    && update::is_newer(&latest, VERSION)
                {
                    let _ = proxy.send_event(UserEvent::Update(latest));
                }
            }
            force = match rx.recv_timeout(interval) {
                Ok(Command::UploadNow) => true,
                Ok(Command::ChooseWow(dir)) => {
                    engine.choose_wow(dir);
                    next_data = 0;
                    true
                }
                Ok(Command::Autostart(on)) => {
                    engine.set_autostart(on);
                    false
                }
                Ok(Command::UpdateData(on)) => {
                    engine.set_update_data(on);
                    if on {
                        next_data = 0;
                    }
                    false
                }
                Err(RecvTimeoutError::Timeout) => false,
                Err(RecvTimeoutError::Disconnected) => return,
            };
        }
    });
    tx
}

fn autostart() -> Option<auto_launch::AutoLaunch> {
    let exe = std::env::current_exe().ok()?;
    auto_launch::AutoLaunchBuilder::new()
        .set_app_name(APP_NAME)
        .set_app_path(&startup::entry(exe.to_str()?))
        .set_macos_launch_mode(auto_launch::MacOSLaunchMode::LaunchAgent)
        .build()
        .ok()
}

/// Turns starting with the computer on or off, for this copy of the program. Returns what it is now.
fn apply_autostart(on: bool) -> bool {
    let Some(launch) = autostart() else { return false };
    let _ = if on { launch.enable() } else { launch.disable() };
    launch.is_enabled().unwrap_or(false)
}

/// Whether the helper starts with the computer, whichever copy of it that is.
fn autostart_is_on() -> bool {
    autostart().and_then(|launch| launch.is_enabled().ok()).unwrap_or(false)
}

/// Opens an address in the browser, or a file in the program the system uses for it.
fn open(target: &OsStr) {
    let mut command;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command = std::process::Command::new("cmd");
        command.arg("/C").arg("start").arg("").arg(target).creation_flags(0x0800_0000); // no console window
    }
    #[cfg(target_os = "macos")]
    {
        command = std::process::Command::new("open");
        command.arg(target);
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        command = std::process::Command::new("xdg-open");
        command.arg(target);
    }
    let _ = command.spawn();
}

/// A window with a message and two buttons, Choose folder… and Not now. True for Choose folder….
fn offer_choice(text: &str) -> bool {
    let buttons = rfd::MessageButtons::OkCancelCustom(notice::CHOOSE_FOLDER.into(), notice::NOT_NOW.into());
    let answer = rfd::MessageDialog::new().set_title(APP_NAME).set_description(text).set_buttons(buttons).show();
    match answer {
        rfd::MessageDialogResult::Custom(button) => button == notice::CHOOSE_FOLDER,
        // Where a system can't name its buttons, OK stands for Choose folder….
        answer => answer == rfd::MessageDialogResult::Ok,
    }
}

/// Gets the player's World of Warcraft folder: says why it's needed first when `ask` holds the reason, then opens the
/// folder picker where the folder was or where the game usually is. A folder with no game in it is explained, with
/// the choice to pick again. None once the player says Not now or cancels.
fn choose_wow(current: Option<&Path>, mut ask: Option<String>) -> Option<PathBuf> {
    let mut start = current.map(Path::to_path_buf).or_else(|| wow::usual_roots().into_iter().next());
    loop {
        if let Some(text) = &ask
            && !offer_choice(text)
        {
            return None;
        }
        let mut dialog = rfd::FileDialog::new().set_title(notice::CHOOSE_WOW);
        if let Some(dir) = &start {
            dialog = dialog.set_directory(dir);
        }
        let dir = dialog.pick_folder()?;
        if !wow::game_dirs(&dir).is_empty() {
            return Some(dir);
        }
        ask = Some(notice::no_wow_in(&dir.display().to_string()));
        start = Some(dir);
    }
}

struct Tray {
    icon: TrayIcon,
    status: MenuItem,
    upload: MenuItem,
    choose: MenuItem,
    start: CheckMenuItem,
    data: CheckMenuItem,
    site: MenuItem,
    version: MenuItem,
    quit: MenuItem,
}

/// Whether the app must be moved before it can start with the computer: on macOS, while it still runs from a temporary
/// copy or a disk image.
fn must_move() -> bool {
    cfg!(target_os = "macos") && std::env::current_exe().is_ok_and(|exe| startup::must_move(&exe))
}

fn build_tray(autostart_on: bool, may_register: bool, move_first: bool, update_data: bool) -> Option<Tray> {
    let (rgba, w, h) = decode_tga(include_bytes!("../assets/icon.tga"))?;
    let icon = Icon::from_rgba(zoomed(&rgba, w, h, TRAY_ZOOM), w, h).ok()?;
    let status = MenuItem::new("Starting…", false, None);
    let upload = MenuItem::new("Upload now", true, None);
    let choose = MenuItem::new("Choose WoW folder…", true, None);
    let start = if move_first {
        CheckMenuItem::new("Move to Applications to start with your Mac", false, false, None)
    } else {
        CheckMenuItem::new("Start with my computer", may_register, autostart_on, None)
    };
    let data = CheckMenuItem::new("Keep LFG+ data up to date", true, update_data, None);
    let site = MenuItem::new("Open lfg.plus", true, None);
    let version_text = match update::parse(VERSION) {
        Some(_) => format!("Version {VERSION}"),
        None => "Development build".to_string(),
    };
    let version = MenuItem::new(version_text, false, None);
    let quit = MenuItem::new("Quit", true, None);
    let menu = Menu::new();
    menu.append_items(&[
        &status,
        &PredefinedMenuItem::separator(),
        &upload,
        &choose,
        &start,
        &data,
        &site,
        &PredefinedMenuItem::separator(),
        &version,
        &quit,
    ])
    .ok()?;
    let builder = TrayIconBuilder::new().with_menu(Box::new(menu)).with_tooltip(APP_NAME);
    // The macOS menu bar draws icons from their shape alone, in its own colour, light or dark.
    #[cfg(target_os = "macos")]
    let builder = builder.with_icon_templated(icon);
    #[cfg(not(target_os = "macos"))]
    let builder = builder.with_icon(icon);
    let icon = builder.build().ok()?;
    Some(Tray { icon, status, upload, choose, start, data, site, version, quit })
}

fn run_tray(o: Options, _lock: File) {
    #[allow(unused_mut)]
    let mut event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    // A menu-bar app on macOS: no Dock icon and no app menu.
    #[cfg(target_os = "macos")]
    {
        use tao::platform::macos::{ActivationPolicy, EventLoopExtMacOS};
        event_loop.set_activation_policy(ActivationPolicy::Accessory);
    }
    let proxy = event_loop.create_proxy();
    let menu_proxy = event_loop.create_proxy();
    MenuEvent::set_event_handler(Some(move |e| {
        let _ = menu_proxy.send_event(UserEvent::Menu(e));
    }));

    // The first run starts with the computer; after that the player's choice stands. Starting it again points it at
    // this copy. An app that must be moved first, a build someone is working on and a run with options register
    // nothing and decide nothing.
    let saved = State::load(&o.state);
    let wanted = saved.autostart.unwrap_or(true);
    let move_first = must_move();
    let may_register = !move_first && startup::players_start(o.plain, VERSION);
    let autostart_on = if may_register { apply_autostart(wanted) } else { !move_first && autostart_is_on() };
    let worker = spawn_worker(&o, proxy);
    if saved.autostart.is_none() && may_register {
        let _ = worker.send(Command::Autostart(wanted));
    }

    let mut tray: Option<Tray> = None;
    let mut newer: Option<String> = None;
    let mut chosen = saved.wow.clone();
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            // The tray is made once the loop runs, as macOS requires.
            Event::NewEvents(StartCause::Init) => {
                tray = build_tray(autostart_on, may_register, move_first, saved.update_data);
                if tray.is_none() {
                    *control_flow = ControlFlow::Exit;
                    return;
                }
                // A Mac app still in the disk image is told to move it, every time. Otherwise, until the player has
                // chosen their WoW folder (on this or an earlier install), each start asks for it.
                if move_first {
                    tell(notice::MOVE_IT);
                } else if chosen.is_none()
                    && let Some(dir) = choose_wow(None, Some(notice::NEED_WOW.into()))
                {
                    chosen = Some(dir.clone());
                    let _ = worker.send(Command::ChooseWow(dir));
                }
            }
            // A Mac app opened again while it runs: macOS doesn't start a second one, it tells this one.
            Event::Reopen { .. } => tell(&notice::already_running(None, VERSION)),
            Event::UserEvent(UserEvent::Status(text)) => {
                if let Some(t) = &tray {
                    t.status.set_text(&text);
                    let _ = t.icon.set_tooltip(Some(format!("{APP_NAME}\n{text}")));
                }
            }
            Event::UserEvent(UserEvent::Update(latest)) => {
                if let Some(t) = &tray {
                    t.version.set_text(format!("Get the new version ({latest})…"));
                    t.version.set_enabled(true);
                }
                newer = Some(latest);
            }
            Event::UserEvent(UserEvent::Menu(e)) => {
                let Some(t) = &tray else { return };
                if e.id == t.upload.id() {
                    t.status.set_text("Uploading…");
                    let _ = worker.send(Command::UploadNow);
                } else if e.id == t.choose.id() {
                    if let Some(dir) = choose_wow(chosen.as_deref(), None) {
                        chosen = Some(dir.clone());
                        let _ = worker.send(Command::ChooseWow(dir));
                    }
                } else if e.id == t.start.id() {
                    let on = apply_autostart(t.start.is_checked());
                    t.start.set_checked(on);
                    let _ = worker.send(Command::Autostart(on));
                } else if e.id == t.data.id() {
                    let _ = worker.send(Command::UpdateData(t.data.is_checked()));
                } else if e.id == t.site.id() {
                    open(OsStr::new(SITE));
                } else if e.id == t.version.id() && newer.is_some() {
                    open(OsStr::new(&format!("{}/latest", update::RELEASES)));
                } else if e.id == t.quit.id() {
                    tray = None;
                    *control_flow = ControlFlow::Exit;
                }
            }
            _ => {}
        }
    });
}
