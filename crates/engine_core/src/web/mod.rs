//! Web boot phase: logging, asset prefetch, and DOM status reporting.
//!
//! On the web every asset a game starts with must be in memory before the
//! game constructs — loaders are synchronous on all targets. A game's wasm
//! entry point runs [`preload_assets`] to fetch its generated `manifest.json`
//! and the files it lists into the [`common::vfs`] map, then calls `run_game`
//! exactly like a native `main`. The music arrives after the first frame.
//!
//! # Canonical VFS keys
//! Each manifest entry is stored under `{base_url}/{entry}` — the same
//! string runtime reads produce by joining `GameConfig.asset_base_path`
//! with a relative asset name, so a game configured with
//! `asset_base_path = base_url` hits every fetched byte without any
//! path translation.

pub mod remote_input;
pub use remote_input::{
    cancel_remote_grip, clear_remote_player, set_remote_player_axes, set_remote_player_input, set_remote_seats,
};

use std::sync::atomic::{AtomicBool, Ordering};

use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;

use crate::fetch_retry::{Answer, Connection};

/// One-way latch: this page has been left (navigation away, tab close, or a
/// back/forward-cache freeze). The frame loop treats it as fatal — issue
/// Firefox's bfcache RESTORES a frozen game page and our rAF loop
/// would resume against a WebGPU queue the (in-parent on Linux) wgpu may
/// have dropped, and the first message to a dead queue id panics Firefox's
/// MAIN process. Never resume a page the browser took away.
static PAGE_EXITED: AtomicBool = AtomicBool::new(false);

/// Message shown when the page-exit latch stops the loop.
pub(crate) const PAGE_EXIT_STATUS: &str =
    "Game stopped by navigation — reload the page to play again";

/// Whether the page-exit latch has fired.
pub fn page_exited() -> bool {
    PAGE_EXITED.load(Ordering::Relaxed)
}

/// Name of the `CustomEvent` dispatched on `window` after a public frame drawn with room beside
/// the picture. Its `detail` is the picture's `[x, y, width, height]` in canvas pixels.
const PICTURE_EVENT: &str = "insiculous-picture";

/// Tell the page a frame was drawn and where in the canvas the game's picture is, so a party
/// room can film the game without this device's own on-screen controls. A WebGPU canvas can
/// be copied only within the task that drew it, which is why every frame says so.
pub(crate) fn announce_picture(pixels: [u32; 4]) {
    #[cfg(feature = "player-menu")]
    if !crate::players_menu::access::picture_allowed() {
        return;
    }
    let Some(window) = web_sys::window() else {
        return;
    };
    let detail: js_sys::Array = pixels.into_iter().map(JsValue::from).collect();
    let init = web_sys::CustomEventInit::new();
    init.set_detail(&detail);
    if let Ok(event) = web_sys::CustomEvent::new_with_event_init_dict(PICTURE_EVENT, &init) {
        let _ = window.dispatch_event(&event);
    }
}

/// Set while the loop has throttled itself to the pump's timer because
/// nothing on screen is moving. Read by the pump alongside the visibility
/// check: a visible-but-idle page still needs its frames driven, and the
/// first input after idling clears this so the ordinary animation-frame loop
/// takes over again.
static IDLE_ACTIVE: AtomicBool = AtomicBool::new(false);

/// Whether the page is out of sight — a hidden tab. The startup cards' clock
/// holds while it is, so a page opened in the background shows its first card
/// when it is first looked at.
pub fn page_hidden() -> bool {
    web_sys::window()
        .and_then(|window| window.document())
        .is_some_and(|document| document.visibility_state() == web_sys::VisibilityState::Hidden)
}

/// Whether the idle throttle is currently in force.
pub fn idle_active() -> bool {
    IDLE_ACTIVE.load(Ordering::Relaxed)
}

/// Tell the pump whether the loop has throttled itself to an idle cadence.
/// Entering idle starts the pump chain (the page is visible, so nothing else
/// would); leaving it lets the chain end.
pub fn note_idle(idle: bool) {
    IDLE_ACTIVE.store(idle, Ordering::Relaxed);
    if idle {
        start_pump_if_hidden();
    }
}

/// One-way latch: the render path is fatally broken (device lost) and the
/// loop no longer drives frames. Distinct from `PAGE_EXITED` — the page has
/// not necessarily been left, so `pagehide`/`pageshow` never fire — and
/// checked by the pump on its own: without it, a page that loses its device
/// while hidden (visibility alone already keeps the pump's other reason to
/// run true) or while idle-active would otherwise pump a `WakeUp` forever,
/// each tick re-entering the dead `drive_frame` path and re-arming before
/// anyone downstream gets a chance to say the loop is over.
static RENDER_FATAL: AtomicBool = AtomicBool::new(false);

/// Tell the pump the render path is fatally broken and must never be driven
/// again, however it got there. One-way for the lifetime of this wasm
/// instance — every current caller's recovery is "reload the page," which
/// gets a fresh instance and a fresh `false`. A host that ever resumes
/// driving frames after fatal without reloading (a hot-restart path this
/// crate does not have today) would need to clear it itself first.
pub fn note_render_fatal() {
    RENDER_FATAL.store(true, Ordering::Relaxed);
}

/// Install `pagehide`/`pageshow` listeners that stop the frame loop for
/// good once the page is left. Called by `run_game`'s web path before the
/// event loop is handed to the browser; idempotent enough (duplicate
/// listeners just re-set the same latch).
pub fn install_page_exit_guard() {
    use wasm_bindgen::closure::Closure;
    let Some(window) = web_sys::window() else { return };

    let on_pagehide = Closure::<dyn FnMut(web_sys::Event)>::new(move |_event| {
        flush_pending_pagehide_preferences();
        PAGE_EXITED.store(true, Ordering::Relaxed);
    });
    let _ = window.add_event_listener_with_callback(
        "pagehide",
        on_pagehide.as_ref().unchecked_ref(),
    );
    on_pagehide.forget();

    // A bfcache restore (`pageshow` with persisted=true) would otherwise
    // resume the frozen loop; the latch is already set from the pagehide,
    // so just make the outcome legible immediately (the fatal path repeats
    // the same message when the next rAF tick lands).
    let on_pageshow =
        Closure::<dyn FnMut(web_sys::PageTransitionEvent)>::new(move |event: web_sys::PageTransitionEvent| {
            if event.persisted() {
                PAGE_EXITED.store(true, Ordering::Relaxed);
                set_boot_status(PAGE_EXIT_STATUS);
            }
        });
    let _ = window.add_event_listener_with_callback(
        "pageshow",
        on_pageshow.as_ref().unchecked_ref(),
    );
    on_pageshow.forget();
}

thread_local! {
    /// The running loop's proxy, published by `run_game` before the browser
    /// takes the loop over. `None` until then, and on a page that never ran
    /// a game.
    static WAKE_PROXY: std::cell::RefCell<Option<winit::event_loop::EventLoopProxy<crate::game::WakeUp>>> =
        const { std::cell::RefCell::new(None) };
    /// Whether a pump timer is scheduled, so however many callers ask —
    /// the installer, a visibility change, the proxy's arrival — one chain
    /// runs, never two driving double frames.
    static PUMP_ARMED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Backoff-pending preference writes mirrored for synchronous flush on `pagehide`.
    static PAGEHIDE_PREFERENCES: std::cell::RefCell<PendingPagehidePreferences> =
        std::cell::RefCell::new(PendingPagehidePreferences::default());
}

/// Snapshot of backoff-pending input writes flushed synchronously on `pagehide`.
pub(crate) struct PendingPagehideInput {
    pub(crate) path: String,
    pub(crate) former_path: Option<String>,
    pub(crate) settings: input::InputSettings,
    pub(crate) baseline: input::InputSettings,
    pub(crate) has_local_edits: bool,
    pub(crate) was_unreadable: bool,
    pub(crate) create_if_absent: bool,
    pub(crate) force_replace: bool,
}

/// Snapshot of backoff-pending preference writes flushed synchronously on `pagehide`.
#[derive(Default)]
pub(crate) struct PendingPagehidePreferences {
    pub(crate) studio: Option<(
        String,
        crate::user_settings::StudioSettings,
        crate::user_settings::StudioDirtyFields,
    )>,
    pub(crate) game: Option<(
        String,
        crate::user_settings::GameSettingsOverride,
        crate::user_settings::GameDirtyFields,
    )>,
    pub(crate) input: Option<PendingPagehideInput>,
}

pub(crate) fn set_pending_pagehide_preferences(pending: PendingPagehidePreferences) {
    PAGEHIDE_PREFERENCES.with(|slot| *slot.borrow_mut() = pending);
}

fn flush_pending_pagehide_preferences() {
    let pending = PAGEHIDE_PREFERENCES.with(|slot| std::mem::take(&mut *slot.borrow_mut()));
    if let Some((path, studio, dirty)) = pending.studio {
        let _ = crate::user_settings::io::save_studio_merged(
            std::path::Path::new(&path),
            &studio,
            &dirty,
            None,
        );
    }
    if let Some((path, game, dirty)) = pending.game {
        let _ = crate::user_settings::io::save_game_override_merged(
            std::path::Path::new(&path),
            &game,
            &dirty,
            None,
        );
    }
    if let Some(input_flush) = pending.input {
        let _ = crate::input_settings_io::flush_input_for_exit(&crate::input_settings_io::ExitInputFlush {
            path: std::path::Path::new(&input_flush.path),
            former_path: input_flush.former_path.as_deref().map(std::path::Path::new),
            local: &input_flush.settings,
            baseline: &input_flush.baseline,
            has_local_edits: input_flush.has_local_edits,
            was_unreadable: input_flush.was_unreadable,
            create_if_absent: input_flush.create_if_absent,
            force_replace: input_flush.force_replace,
        });
    }
}

/// Publish the loop's proxy so the hidden-document timer can drive frames.
/// The pump is installed before the loop exists, so a page hidden all
/// through its boot is started from here, once there is a loop to wake.
pub fn set_wake_proxy(proxy: winit::event_loop::EventLoopProxy<crate::game::WakeUp>) {
    WAKE_PROXY.with(|slot| *slot.borrow_mut() = Some(proxy));
    start_pump_if_hidden();
}

/// Ask the loop for one frame. `false` once the loop is gone.
fn send_wake_up() -> bool {
    WAKE_PROXY.with(|slot| {
        slot.borrow()
            .as_ref()
            .map(|proxy| proxy.send_event(crate::game::WakeUp).is_ok())
            .unwrap_or(false)
    })
}

/// Keep frames coming while the page needs them driven by hand.
///
/// `request_redraw` is an animation frame under winit's web backend, and
/// there are two states where none arrives: a hidden tab gets none at all,
/// and an idle one has deliberately stopped asking for them. The timer starts
/// on the transition to hidden — a frame that rAF had already scheduled and
/// will never deliver does not matter — and on entering the idle throttle
/// (`note_idle`), and stops as soon as the document is visible again AND
/// nothing is throttling, leaving the ordinary browser-paced loop in charge.
/// A page that is already hidden when this installs had its transition before
/// anyone listened, so the pump also starts right here in that case.
pub fn install_hidden_frame_pump() {
    use wasm_bindgen::closure::Closure;
    let Some(window) = web_sys::window() else { return };
    let Some(document) = window.document() else { return };

    let on_visibility_change = Closure::<dyn FnMut(web_sys::Event)>::new(move |_event| {
        let Some(window) = web_sys::window() else { return };
        let Some(document) = window.document() else { return };
        if document.visibility_state() != web_sys::VisibilityState::Hidden {
            return;
        }
        start_pump_if_hidden();
    });
    let _ = document.add_event_listener_with_callback(
        "visibilitychange",
        on_visibility_change.as_ref().unchecked_ref(),
    );
    on_visibility_change.forget();
    start_pump_if_hidden();
}

/// Start a pump chain unless one is already scheduled.
fn start_pump_if_hidden() {
    if PUMP_ARMED.with(|armed| armed.get()) {
        return;
    }
    pump_while_hidden();
}

/// Whether the pump's own reason to run still holds: the document is hidden,
/// or the loop has throttled itself to an idle cadence.
fn pump_still_wanted(document: &web_sys::Document) -> bool {
    document.visibility_state() == web_sys::VisibilityState::Hidden || idle_active()
}

/// One tick of the pump: drive a frame, then re-arm in 100 ms while the page
/// still needs driving and the loop still lives. With no proxy yet the chain
/// simply ends; `set_wake_proxy` restarts it.
fn pump_while_hidden() {
    use wasm_bindgen::closure::Closure;
    PUMP_ARMED.with(|armed| armed.set(false));
    let Some(window) = web_sys::window() else { return };
    let Some(document) = window.document() else { return };
    if !pump_still_wanted(&document) || page_exited() || RENDER_FATAL.load(Ordering::Relaxed) {
        return;
    }
    if !send_wake_up() {
        return;
    }
    let on_timeout = Closure::once_into_js(pump_while_hidden);
    if window
        .set_timeout_with_callback_and_timeout_and_arguments_0(
            on_timeout.as_ref().unchecked_ref(),
            PUMP_FRAME_INTERVAL_MILLISECONDS,
        )
        .is_ok()
    {
        PUMP_ARMED.with(|armed| armed.set(true));
    }
}

/// How often the pump drives a frame. Browsers clamp background timers, so a
/// shorter interval buys nothing for a hidden tab — and an idle visible one
/// wants exactly this: the frame rate a still screen needs, not the rate a
/// moving one does.
const PUMP_FRAME_INTERVAL_MILLISECONDS: i32 = 100;

/// A failure during the web boot phase (fetch, HTTP, or manifest parse).
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct WebBootError(pub String);

/// Install the panic hook and console logger. Idempotent — safe to call
/// from every entry point.
pub fn init_web_logging() {
    console_error_panic_hook::set_once();
    // A second init returns Err; ignoring it keeps this idempotent.
    let _ = console_log::init_with_level(log::Level::Info);
}

/// Write `text` to the page's `#game-loading` status element, if present.
/// Missing element is a silent no-op so bare test pages still work.
pub fn set_boot_status(text: &str) {
    if let Some(el) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id("game-loading"))
    {
        el.set_text_content(Some(text));
    }
}

/// Read the page's `#game-loading` status text, if the element is there.
/// The boot status is where the renderer writes its own failure, so it is
/// also where a page reads whether the runtime came up.
pub fn boot_status() -> Option<String> {
    web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.get_element_by_id("game-loading"))
        .and_then(|element| element.text_content())
}

/// Read a URL search query parameter value by key.
pub fn query_param(name: &str) -> Option<String> {
    let window = web_sys::window()?;
    let search = window.location().search().ok()?;
    let search_params = web_sys::UrlSearchParams::new_with_str(&search).ok()?;
    search_params.get(name)
}

thread_local! {
    /// The bundle's files a game can start without, as `(fetch_url, vfs_key)` pairs,
    /// from the boot until they are fetched.
    static DEFERRED_URLS: std::cell::RefCell<Vec<(String, String)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Optional fetch-URL override set by `<meta name="insiculous-asset-base" content="...">`
/// so a single compiled bundle (whose VFS keys stay at `base_url`) can be hosted under a
/// subpath such as an itch.io HTML5 embed.
fn resolve_fetch_base(base_url: &str) -> String {
    let override_base = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.query_selector("meta[name='insiculous-asset-base']").ok().flatten())
        .and_then(|element| element.get_attribute("content"))
        .map(|content| content.trim().trim_end_matches('/').to_string())
        .filter(|content| !content.is_empty());
    override_base.unwrap_or_else(|| base_url.trim_end_matches('/').to_string())
}

/// Fetch every file `{base_url}/manifest.json` lists into the VFS under `{base_url}/{entry}`,
/// but for those `{base_url}/manifest.deferred.json` lists too: a game starts without its music,
/// so its SoundFont is fetched once the first frame is up. Both are JSON arrays of relative
/// paths, written by `scripts/build_wasm.sh`.
///
/// `base_url` MUST be the same string the game passes to
/// `GameConfig::with_asset_base_path` — keep both behind ONE constant (see
/// pong's `web_entry.rs::ASSET_BASE`). A divergence means every runtime
/// read misses the map and each loader reports "not in vfs".
pub async fn preload_assets(base_url: &str) -> Result<(), WebBootError> {
    preload_assets_with_optional(base_url, |_| false).await
}

/// Load all required assets, letting the game disable optional outfit variants on failure.
/// The default appearance must remain required.
pub async fn preload_assets_with_optional(base_url: &str, optional: impl Fn(&str) -> bool) -> Result<(), WebBootError> {
    set_boot_status("Loading assets…");
    let fetch_base = resolve_fetch_base(base_url);
    let entries = fetch_path_list(&format!("{fetch_base}/manifest.json")).await?;
    let deferred = fetch_path_list(&format!("{fetch_base}/manifest.deferred.json")).await?;
    let (deferred, entries): (Vec<String>, Vec<String>) =
        entries.into_iter().partition(|entry| deferred.contains(entry));

    let total = entries.len();
    for (index, entry) in entries.iter().enumerate() {
        set_boot_status(&format!("Loading assets… {}/{}", index + 1, total));
        let fetch_url = format!("{fetch_base}/{entry}");
        let vfs_key = format!("{base_url}/{entry}");
        let bytes = match fetch_bytes(&fetch_url).await {
            Ok(bytes) => bytes,
            Err(error) if optional(entry) => {
                log::warn!("Optional art unavailable: {error}");
                continue;
            }
            Err(error) => return Err(error),
        };
        common::vfs::insert(vfs_key, bytes);
    }
    crate::deferred_assets::set_arriving(!deferred.is_empty());
    let urls = deferred
        .into_iter()
        .map(|entry| (format!("{fetch_base}/{entry}"), format!("{base_url}/{entry}")))
        .collect();
    DEFERRED_URLS.with(|slot| *slot.borrow_mut() = urls);
    set_boot_status("Starting…");
    Ok(())
}

/// Fetch what the boot left for later, saying so on the status line. A file that never arrives
/// costs the game its music and nothing else.
pub(crate) fn fetch_deferred_assets() {
    let urls = DEFERRED_URLS.with(|slot| std::mem::take(&mut *slot.borrow_mut()));
    if urls.is_empty() {
        return;
    }
    set_boot_status(LOADING_MUSIC_STATUS);
    wasm_bindgen_futures::spawn_local(async move {
        let mut missing = false;
        for (fetch_url, vfs_key) in urls {
            match fetch_bytes(&fetch_url).await {
                Ok(bytes) => common::vfs::insert(vfs_key, bytes),
                Err(error) => {
                    log::error!("{error}");
                    missing = true;
                }
            }
        }
        crate::deferred_assets::set_arriving(false);
        // Another message may have taken the line since, and a lost device's must stay.
        if boot_status().as_deref() == Some(LOADING_MUSIC_STATUS) {
            set_boot_status(if missing { "The music did not load." } else { "" });
        }
    });
}

const LOADING_MUSIC_STATUS: &str = "Loading music…";

async fn fetch_path_list(url: &str) -> Result<Vec<String>, WebBootError> {
    serde_json::from_slice(&fetch_bytes(url).await?)
        .map_err(|error| WebBootError(format!("bad {url}: {error}")))
}

/// Fetch one URL to bytes, under [`crate::fetch_retry`]'s deadlines and retries. A failure is an
/// ordinary `WebBootError` naming the URL — never a panic.
async fn fetch_bytes(url: &str) -> Result<Vec<u8>, WebBootError> {
    let window = web_sys::window().ok_or_else(|| WebBootError("no browser window".to_string()))?;
    let browser = Browser { window, controller: std::cell::RefCell::new(None) };
    crate::fetch_retry::fetch_with_retries(&browser, url)
        .await
        .map_err(|failure| WebBootError(format!("fetch {url}: {failure}")))
}

/// The browser's own fetch, timer and abort, for [`crate::fetch_retry`].
struct Browser {
    window: web_sys::Window,
    /// The latest attempt's. An aborted controller stays aborted, so each attempt has its own.
    controller: std::cell::RefCell<Option<web_sys::AbortController>>,
}

impl Connection for Browser {
    type Body = web_sys::Response;

    async fn request(&self, url: &str) -> Result<Answer<web_sys::Response>, String> {
        let controller = web_sys::AbortController::new().map_err(|error| js_to_string(&error))?;
        let options = web_sys::RequestInit::new();
        options.set_signal(Some(&controller.signal()));
        self.controller.replace(Some(controller));
        let response: web_sys::Response =
            JsFuture::from(self.window.fetch_with_str_and_init(url, &options))
                .await
                .map_err(|error| js_to_string(&error))?
                .dyn_into()
                .map_err(|_| "not a Response".to_string())?;
        let number = |name| {
            let value = response.headers().get(name).ok().flatten()?;
            value.trim().parse().ok()
        };
        Ok(Answer {
            status: response.status(),
            content_length: number("Content-Length"),
            retry_after_seconds: number("Retry-After"),
            body: response,
        })
    }

    async fn read(&self, response: web_sys::Response) -> Result<Vec<u8>, String> {
        let buffer = response.array_buffer().map_err(|error| js_to_string(&error))?;
        let buffer = JsFuture::from(buffer).await.map_err(|error| js_to_string(&error))?;
        Ok(js_sys::Uint8Array::new(&buffer).to_vec())
    }

    async fn sleep(&self, duration: std::time::Duration) {
        let timer = js_sys::Promise::new(&mut |resolve, _reject| {
            let milliseconds = i32::try_from(duration.as_millis()).unwrap_or(i32::MAX);
            let _ = self
                .window
                .set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, milliseconds);
        });
        let _ = JsFuture::from(timer).await;
    }

    fn abort(&self) {
        if let Some(controller) = self.controller.take() {
            controller.abort();
        }
    }
}

fn js_to_string(value: &JsValue) -> String {
    value.as_string().unwrap_or_else(|| format!("{value:?}"))
}
