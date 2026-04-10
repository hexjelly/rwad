/// Application state and Slint event-loop wiring.
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use slint::{Model, ModelRc, VecModel};

use rwad::wad::Wad;

// Generated from ui/wadview.slint by slint-build.
slint::include_modules!();

/// Baked-in build mode string shown in the debug bar.
const BUILD_MODE: &str = if cfg!(debug_assertions) {
    "DEBUG"
} else {
    "RELEASE"
};

// ---------------------------------------------------------------------------
// Public data passed back from imaging.rs
// ---------------------------------------------------------------------------

pub struct ThumbnailData {
    pub name: String,
    pub image: slint::Image,
    pub width: i32,
    pub height: i32,
    pub meta: String,
}

// ---------------------------------------------------------------------------
// Grid helpers
// ---------------------------------------------------------------------------

fn to_thumb_model(thumbs: Vec<ThumbnailData>) -> ModelRc<Thumbnail> {
    let items: Vec<Thumbnail> = thumbs
        .into_iter()
        .map(|t| Thumbnail {
            name: t.name.as_str().into(),
            image: t.image,
            width: t.width,
            height: t.height,
            meta: t.meta.as_str().into(),
        })
        .collect();
    ModelRc::new(VecModel::from(items))
}

// ---------------------------------------------------------------------------
// App state
// ---------------------------------------------------------------------------

struct AppState {
    wad: Option<Box<Wad>>,
    window: WadViewWindow,
}

impl AppState {
    fn new(window: WadViewWindow) -> Self {
        Self { wad: None, window }
    }

    fn load_wad(&mut self, path: &Path) {
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) => {
                eprintln!("error: cannot read '{}': {e}", path.display());
                return;
            }
        };
        let wad = match Wad::from_bytes(bytes) {
            Ok(w) => w,
            Err(e) => {
                eprintln!("error: cannot parse '{}': {e}", path.display());
                return;
            }
        };

        let file_name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let kind = format!("{} — {} lumps", wad.kind, wad.header.lump_count);

        self.window.set_wad_name(file_name.into());
        self.window.set_wad_kind(kind.into());

        self.push_lumps(&wad);

        // Clear stale thumbnail caches.
        self.window.set_textures(ModelRc::default());
        self.window.set_sprites(ModelRc::default());
        self.window.set_flats(ModelRc::default());
        self.window.set_maps(ModelRc::default());

        self.wad = Some(Box::new(wad));

        let section = self.window.get_current_section();
        self.load_section(section);
    }

    fn push_lumps(&self, wad: &Wad) {
        let rows: Vec<LumpRow> = wad
            .lumps()
            .iter()
            .enumerate()
            .map(|(i, l)| LumpRow {
                index: i as i32,
                name: l.name_str().into(),
                size: l.size as i32,
                offset: l.file_pos as i32,
            })
            .collect();
        self.window.set_lumps(ModelRc::new(VecModel::from(rows)));
    }

    fn load_section(&self, section: Section) {
        let Some(wad) = self.wad.as_deref() else {
            return;
        };
        self.window.set_loading(true);

        match section {
            Section::Lumps => { /* already pushed in load_wad */ }

            Section::Textures => {
                if self.window.get_textures().row_count() == 0 {
                    self.window
                        .set_textures(to_thumb_model(crate::imaging::build_texture_thumbnails(wad)));
                }
            }

            Section::Sprites => {
                if self.window.get_sprites().row_count() == 0 {
                    self.window
                        .set_sprites(to_thumb_model(crate::imaging::build_sprite_thumbnails(wad)));
                }
            }

            Section::Flats => {
                if self.window.get_flats().row_count() == 0 {
                    self.window
                        .set_flats(to_thumb_model(crate::imaging::build_flat_thumbnails(wad)));
                }
            }

            Section::Maps => {
                if self.window.get_maps().row_count() == 0 {
                    self.window
                        .set_maps(to_thumb_model(crate::imaging::build_map_thumbnails(wad)));
                }
            }
        }

        self.window.set_loading(false);
    }
}

// ---------------------------------------------------------------------------
// Debug instrumentation
// ---------------------------------------------------------------------------

/// Hooks into Slint's rendering pipeline to count frames per second.
/// Returns a `Timer` that updates `dbg-fps` every 500 ms — the caller must
/// hold it for as long as the debug bar is needed.
fn setup_fps_tracker(window: &WadViewWindow) -> slint::Timer {
    use slint::RenderingState;

    // Only the frame count is shared with the rendering notifier.
    // The Instant lives solely in the timer closure to avoid locking on every frame.
    let count = Rc::new(RefCell::new(0u32));
    let count_ref = count.clone();

    // Errors are silently ignored — some backends don't support this.
    let _ = window.window().set_rendering_notifier(move |event, _| {
        if matches!(event, RenderingState::AfterRendering) {
            *count_ref.borrow_mut() += 1;
        }
    });

    let weak = window.as_weak();
    let mut last = std::time::Instant::now();
    let t = slint::Timer::default();
    t.start(
        slint::TimerMode::Repeated,
        std::time::Duration::from_millis(500),
        move || {
            let elapsed = last.elapsed();
            let frames = std::mem::replace(&mut *count.borrow_mut(), 0);
            last = std::time::Instant::now();
            let fps = (frames as f32 / elapsed.as_secs_f32()).round() as u32;
            let label = if frames == 0 {
                "idle".into()
            } else {
                format!("{fps} fps")
            };
            if let Some(w) = weak.upgrade() {
                w.set_dbg_fps(label.into());
            }
        },
    );
    t
}

/// Returns the process resident set size in MiB, or `None` if unavailable.
fn rss_mib() -> Option<f64> {
    rss_mib_impl()
}

#[cfg(target_os = "macos")]
fn rss_mib_impl() -> Option<f64> {
    let pid = std::process::id();
    let out = std::process::Command::new("ps")
        .args(["-o", "rss=", "-p", &pid.to_string()])
        .output()
        .ok()?;
    let kb: f64 = String::from_utf8_lossy(&out.stdout).trim().parse().ok()?;
    Some(kb / 1024.0)
}

#[cfg(target_os = "linux")]
fn rss_mib_impl() -> Option<f64> {
    let text = std::fs::read_to_string("/proc/self/status").ok()?;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            let kb: f64 = rest.split_whitespace().next()?.parse().ok()?;
            return Some(kb / 1024.0);
        }
    }
    None
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn rss_mib_impl() -> Option<f64> {
    None
}

/// Starts a repeating 1-second timer that polls memory and updates `dbg-mem`.
/// The caller must hold onto the returned `Timer` for as long as polling is needed.
fn start_mem_timer(weak: slint::Weak<WadViewWindow>) -> slint::Timer {
    let t = slint::Timer::default();
    t.start(
        slint::TimerMode::Repeated,
        std::time::Duration::from_secs(1),
        move || {
            let s = rss_mib()
                .map(|mb| format!("{mb:.0} MB RSS"))
                .unwrap_or_else(|| "-- MB".into());
            if let Some(w) = weak.upgrade() {
                w.set_dbg_mem(s.into());
            }
        },
    );
    t
}

// ---------------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------------

pub fn run(initial_file: Option<PathBuf>) {
    let window = WadViewWindow::new().expect("failed to create window");
    let state = Rc::new(RefCell::new(AppState::new(window.clone_strong())));

    // ── Debug setup ───────────────────────────────────────────────────────
    window.set_dbg_mode(BUILD_MODE.into());
    let _fps_timer = setup_fps_tracker(&window);
    let _mem_timer = start_mem_timer(window.as_weak());
    {
        let weak = window.as_weak();
        window.on_toggle_debug(move || {
            if let Some(w) = weak.upgrade() {
                w.set_dbg_visible(!w.get_dbg_visible());
            }
        });
    }

    {
        let state = state.clone();
        window.on_open_wad(move || {
            if let Some(path) = pick_file() {
                state.borrow_mut().load_wad(&path);
            }
        });
    }

    {
        let state = state.clone();
        window.on_section_changed(move |section| {
            state.borrow().load_section(section);
        });
    }

    if let Some(path) = initial_file {
        state.borrow_mut().load_wad(&path);
    }

    window.show().expect("failed to show window");
    slint::run_event_loop().expect("event loop error");
}

// ---------------------------------------------------------------------------
// Native file picker
// ---------------------------------------------------------------------------

fn pick_file() -> Option<PathBuf> {
    use std::process::Command;

    #[cfg(target_os = "macos")]
    {
        let script = r#"POSIX path of (choose file with prompt "Open WAD file")"#;
        let output = Command::new("osascript")
            .arg("-e")
            .arg(script)
            .output()
            .ok()?;
        if output.status.success() {
            let path = String::from_utf8(output.stdout).ok()?;
            return Some(PathBuf::from(path.trim()));
        }
        return None;
    }

    #[cfg(target_os = "linux")]
    {
        for tool in &["zenity", "kdialog"] {
            let result = if *tool == "zenity" {
                Command::new("zenity")
                    .args([
                        "--file-selection",
                        "--title=Open WAD file",
                        "--file-filter=WAD files | *.wad *.WAD",
                    ])
                    .output()
            } else {
                Command::new("kdialog")
                    .args(["--getopenfilename", ".", "*.wad *.WAD|WAD files"])
                    .output()
            };
            if let Ok(out) = result {
                if out.status.success() {
                    let path = String::from_utf8(out.stdout).ok()?;
                    return Some(PathBuf::from(path.trim()));
                }
            }
        }
        return None;
    }

    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    None
}
