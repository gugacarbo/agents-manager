use std::{
    collections::HashMap,
    pin::Pin,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use zbus::export::futures_core::Stream;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue};

mod menu;
use menu::DbusMenu;

#[derive(Clone, PartialEq)]
pub struct ArgbIcon {
    pub width: i32,
    pub height: i32,
    pub data: Vec<u8>,
}

pub fn rgba_to_argb_icon(mut rgba: Vec<u8>, size: u32) -> ArgbIcon {
    for pixel in rgba.as_chunks_mut::<4>().0 {
        pixel.rotate_right(1);
    }
    let side = i32::try_from(size).unwrap_or(64);
    ArgbIcon {
        width: side,
        height: side,
        data: rgba,
    }
}

pub fn rgba_rect_to_argb_icon(mut rgba: Vec<u8>, width: u32, height: u32) -> ArgbIcon {
    for pixel in rgba.as_chunks_mut::<4>().0 {
        pixel.rotate_right(1);
    }
    ArgbIcon {
        width: i32::try_from(width).unwrap_or(64),
        height: i32::try_from(height).unwrap_or(64),
        data: rgba,
    }
}

pub fn rgba_rect_set_to_argb_icons(icons: Vec<((u32, u32), Vec<u8>)>) -> Vec<ArgbIcon> {
    icons
        .into_iter()
        .map(|((width, height), rgba)| rgba_rect_to_argb_icon(rgba, width, height))
        .collect()
}

pub fn rgba_set_to_argb_icons(icons: Vec<(u32, Vec<u8>)>) -> Vec<ArgbIcon> {
    icons
        .into_iter()
        .map(|(size, rgba)| rgba_to_argb_icon(rgba, size))
        .collect()
}

struct TrayData {
    icons: Vec<ArgbIcon>,
    tooltip: String,
    status: String,
    /// Which of the two changed since the last announcement.
    icons_changed: bool,
    tooltip_changed: bool,
}

enum TrayMsg {
    /// The shared icon data changed.
    Refresh,
    DismissNativeAndToggle,
    /// The menu texts changed.
    MenuChanged,
    /// The `StatusNotifierWatcher` name gained (`true`) or lost its owner.
    Watcher(bool),
    Shutdown,
}

pub(crate) type ToggleCallback = Arc<dyn Fn(Option<(i32, i32)>) + Send + Sync>;
pub(crate) type OpenMainCallback = Arc<dyn Fn() + Send + Sync>;
type LayoutItem = (i32, HashMap<String, OwnedValue>, Vec<OwnedValue>);
type Pixmap = (i32, i32, Vec<u8>);
type SniToolTip = (String, Vec<Pixmap>, String, String);

struct StatusNotifierItem {
    id: String,
    title: String,
    data: Arc<Mutex<TrayData>>,
    on_toggle: ToggleCallback,
}

#[zbus::interface(name = "org.kde.StatusNotifierItem")]
impl StatusNotifierItem {
    // Intentionally omit `Activate` so ubuntu-appindicators treats single left-click
    // as an instant menu toggle instead of waiting for a double-click timeout.
    async fn context_menu(&self, x: i32, y: i32) {
        (self.on_toggle)(Some((x, y)));
    }

    async fn secondary_activate(&self, x: i32, y: i32) {
        (self.on_toggle)(Some((x, y)));
    }

    async fn scroll(&self, _delta: i32, _orientation: &str) {}

    #[zbus(property)]
    fn category(&self) -> &str {
        "ApplicationStatus"
    }

    #[zbus(property)]
    fn id(&self) -> &str {
        &self.id
    }

    #[zbus(property)]
    fn title(&self) -> &str {
        &self.title
    }

    #[zbus(property)]
    fn status(&self) -> String {
        match self.data.lock() {
            Ok(guard) => guard.status.clone(),
            Err(_) => "Active".to_owned(),
        }
    }

    #[zbus(property)]
    fn window_id(&self) -> i32 {
        0
    }

    #[zbus(property)]
    fn icon_theme_path(&self) -> &str {
        ""
    }

    #[zbus(property)]
    fn menu(&self) -> zbus::fdo::Result<OwnedObjectPath> {
        ObjectPath::try_from("/MenuBar")
            .map(OwnedObjectPath::from)
            .map_err(|err| zbus::fdo::Error::Failed(err.to_string()))
    }

    #[zbus(property)]
    fn item_is_menu(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn icon_name(&self) -> &str {
        ""
    }

    #[zbus(property)]
    fn icon_pixmap(&self) -> Vec<(i32, i32, Vec<u8>)> {
        match self.data.lock() {
            Ok(guard) => guard
                .icons
                .iter()
                .map(|icon| (icon.width, icon.height, icon.data.clone()))
                .collect(),
            Err(_) => Vec::new(),
        }
    }

    #[zbus(property)]
    fn overlay_icon_name(&self) -> &str {
        ""
    }

    #[zbus(property)]
    fn overlay_icon_pixmap(&self) -> Vec<(i32, i32, Vec<u8>)> {
        Vec::new()
    }

    #[zbus(property)]
    fn attention_icon_name(&self) -> &str {
        ""
    }

    #[zbus(property)]
    fn attention_icon_pixmap(&self) -> Vec<(i32, i32, Vec<u8>)> {
        Vec::new()
    }

    #[zbus(property)]
    fn attention_movie_name(&self) -> &str {
        ""
    }

    #[zbus(property)]
    fn tool_tip(&self) -> SniToolTip {
        let title = match self.data.lock() {
            Ok(guard) => guard.tooltip.clone(),
            Err(_) => "Agents Manager".to_owned(),
        };
        (String::new(), Vec::new(), title, String::new())
    }

    #[zbus(signal)]
    async fn new_icon(emitter: &zbus::object_server::SignalEmitter<'_>) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn new_tool_tip(emitter: &zbus::object_server::SignalEmitter<'_>) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn new_status(
        emitter: &zbus::object_server::SignalEmitter<'_>,
        status: &str,
    ) -> zbus::Result<()>;
}

#[derive(Clone)]
pub struct SniTrayHandle {
    tx: tauri::async_runtime::Sender<TrayMsg>,
    registered: Arc<AtomicBool>,
    data: Arc<Mutex<TrayData>>,
}

const WATCHER_NAME: &str = "org.kde.StatusNotifierWatcher";

async fn register(conn: &zbus::Connection, bus_name: &str) -> bool {
    let result = conn
        .call_method(
            Some(WATCHER_NAME),
            "/StatusNotifierWatcher",
            Some(WATCHER_NAME),
            "RegisterStatusNotifierItem",
            &(bus_name,),
        )
        .await;
    if let Err(err) = &result {
        eprintln!("failed to register StatusNotifierItem: {err}");
    }
    result.is_ok()
}

/// Reports every time the watcher appears or disappears (late autostart, panel restart).
async fn follow_watcher(
    conn: &zbus::Connection,
    tx: tauri::async_runtime::Sender<TrayMsg>,
) -> zbus::Result<()> {
    let mut changes = zbus::fdo::DBusProxy::new(conn)
        .await?
        .receive_name_owner_changed_with_args(&[(0, WATCHER_NAME)])
        .await?;
    tauri::async_runtime::spawn(async move {
        while let Some(change) =
            std::future::poll_fn(|cx| Pin::new(&mut changes).poll_next(cx)).await
        {
            let Ok(args) = change.args() else { continue };
            let present = args.new_owner().is_some();
            if tx.send(TrayMsg::Watcher(present)).await.is_err() {
                break;
            }
        }
    });
    Ok(())
}

impl SniTrayHandle {
    pub fn spawn(
        initial_icons: Vec<ArgbIcon>,
        initial_tooltip: String,
        on_toggle: ToggleCallback,
        on_open_main: OpenMainCallback,
    ) -> Self {
        Self::spawn_named(
            "dev.agentsmanager.app".to_owned(),
            "Agents Manager".to_owned(),
            "1".to_owned(),
            initial_icons,
            initial_tooltip,
            on_toggle,
            on_open_main,
        )
    }

    pub fn spawn_named(
        sni_id: String,
        title: String,
        bus_suffix: String,
        initial_icons: Vec<ArgbIcon>,
        initial_tooltip: String,
        on_toggle: ToggleCallback,
        on_open_main: OpenMainCallback,
    ) -> Self {
        let (tx, mut rx) = tauri::async_runtime::channel::<TrayMsg>(16);
        let menu_tx = tx.clone();
        let watcher_tx = tx.clone();
        let registered = Arc::new(AtomicBool::new(false));
        let is_registered = Arc::clone(&registered);
        let data = Arc::new(Mutex::new(TrayData {
            icons: initial_icons,
            tooltip: initial_tooltip,
            status: "Active".to_owned(),
            icons_changed: false,
            tooltip_changed: false,
        }));
        let shared_data = Arc::clone(&data);

        tauri::async_runtime::spawn(async move {
            let bus_name = format!(
                "org.kde.StatusNotifierItem-{}-{bus_suffix}",
                std::process::id()
            );
            let sni = StatusNotifierItem {
                id: sni_id,
                title,
                data: Arc::clone(&data),
                on_toggle: Arc::clone(&on_toggle),
            };
            let menu = DbusMenu {
                tx: menu_tx,
                on_open_main,
            };

            let conn = match zbus::connection::Builder::session()
                .and_then(|b| b.name(bus_name.as_str()))
                .and_then(|b| b.serve_at("/StatusNotifierItem", sni))
                .and_then(|b| b.serve_at("/MenuBar", menu))
            {
                Ok(builder) => match builder.build().await {
                    Ok(conn) => conn,
                    Err(err) => {
                        eprintln!("failed to connect session D-Bus for tray: {err}");
                        return;
                    }
                },
                Err(err) => {
                    eprintln!("failed to configure session D-Bus tray service: {err}");
                    return;
                }
            };

            // Subscribe first so a watcher appearing during registration is not missed.
            if let Err(err) = follow_watcher(&conn, watcher_tx).await {
                eprintln!("failed to follow the tray watcher: {err}");
            }
            is_registered.store(register(&conn, &bus_name).await, Ordering::SeqCst);

            while let Some(msg) = rx.recv().await {
                match msg {
                    TrayMsg::Refresh => {
                        let (icons, tooltip) = data
                            .lock()
                            .map(|mut data| {
                                (
                                    std::mem::take(&mut data.icons_changed),
                                    std::mem::take(&mut data.tooltip_changed),
                                )
                            })
                            .unwrap_or((true, true));
                        if let Ok(iface) = conn
                            .object_server()
                            .interface::<_, StatusNotifierItem>("/StatusNotifierItem")
                            .await
                        {
                            let emitter = iface.signal_emitter();
                            if icons {
                                let _ = StatusNotifierItem::new_icon(emitter).await;
                            }
                            if tooltip {
                                let _ = StatusNotifierItem::new_tool_tip(emitter).await;
                            }
                        }
                    }
                    TrayMsg::DismissNativeAndToggle => {
                        if let Ok(mut guard) = data.lock() {
                            guard.status = "Passive".to_owned();
                        }
                        if let Ok(iface) = conn
                            .object_server()
                            .interface::<_, StatusNotifierItem>("/StatusNotifierItem")
                            .await
                        {
                            let emitter = iface.signal_emitter();
                            let _ = iface.get().await.status_changed(emitter).await;
                            let _ = StatusNotifierItem::new_status(emitter, "Passive").await;
                        }

                        let _ = tauri::async_runtime::spawn_blocking(|| {
                            std::thread::sleep(Duration::from_millis(80));
                        })
                        .await;

                        if let Ok(mut guard) = data.lock() {
                            guard.status = "Active".to_owned();
                        }
                        if let Ok(iface) = conn
                            .object_server()
                            .interface::<_, StatusNotifierItem>("/StatusNotifierItem")
                            .await
                        {
                            let emitter = iface.signal_emitter();
                            let _ = iface.get().await.status_changed(emitter).await;
                            let _ = StatusNotifierItem::new_status(emitter, "Active").await;
                        }

                        (on_toggle)(None);
                    }
                    TrayMsg::MenuChanged => {
                        if let Ok(iface) = conn
                            .object_server()
                            .interface::<_, DbusMenu>("/MenuBar")
                            .await
                        {
                            let revision = crate::native_text::revision();
                            let _ =
                                DbusMenu::layout_updated(iface.signal_emitter(), revision, 0).await;
                        }
                    }
                    TrayMsg::Watcher(present) => {
                        let ok = present && register(&conn, &bus_name).await;
                        is_registered.store(ok, Ordering::SeqCst);
                    }
                    TrayMsg::Shutdown => {
                        if let Ok(mut guard) = data.lock() {
                            guard.status = "Passive".to_owned();
                        }
                        if let Ok(iface) = conn
                            .object_server()
                            .interface::<_, StatusNotifierItem>("/StatusNotifierItem")
                            .await
                        {
                            let emitter = iface.signal_emitter();
                            let _ = iface.get().await.status_changed(emitter).await;
                            let _ = StatusNotifierItem::new_status(emitter, "Passive").await;
                        }
                        break;
                    }
                }
            }

            let _ = conn.close().await;
        });

        Self {
            tx,
            registered,
            data: shared_data,
        }
    }

    /// Whether a tray host currently shows this item.
    pub fn is_registered(&self) -> bool {
        self.registered.load(Ordering::SeqCst)
    }

    /// Publishes new icons and tooltip, announcing only what differs. The data is stored
    /// here, so a full channel cannot leave the icon stale: a queued message reads it.
    pub fn update(&self, icons: Vec<ArgbIcon>, tooltip: String) {
        if let Ok(mut data) = self.data.lock() {
            let icons_changed = data.icons != icons;
            let tooltip_changed = data.tooltip != tooltip;
            if !icons_changed && !tooltip_changed {
                return;
            }
            data.icons_changed |= icons_changed;
            data.tooltip_changed |= tooltip_changed;
            data.icons = icons;
            data.tooltip = tooltip;
        }
        self.announce();
    }

    /// Publishes a new tooltip and leaves the icon as it is.
    pub fn set_tooltip(&self, tooltip: String) {
        if let Ok(mut data) = self.data.lock() {
            if data.tooltip == tooltip {
                return;
            }
            data.tooltip_changed = true;
            data.tooltip = tooltip;
        }
        self.announce();
    }

    pub fn menu_changed(&self) {
        if self.tx.try_send(TrayMsg::MenuChanged).is_err() {
            eprintln!("tray menu refresh not queued: channel full or closed");
        }
    }

    fn announce(&self) {
        if self.tx.try_send(TrayMsg::Refresh).is_err() {
            eprintln!("tray icon refresh not queued: channel full or closed");
        }
    }

    /// Guaranteed delivery: `Shutdown` must never be dropped by a full
    /// bounded channel (a burst of `Update` messages would otherwise leave a
    /// ghost tray icon whose D-Bus task never exits). A detached thread
    /// performs a blocking send, which waits for capacity instead of
    /// discarding, and works from any calling context.
    pub fn shutdown(&self) {
        let tx = self.tx.clone();
        let _ = std::thread::Builder::new()
            .name("sni-tray-shutdown".to_owned())
            .spawn(move || {
                if tx.blocking_send(TrayMsg::Shutdown).is_err() {
                    eprintln!("tray shutdown: receiver already closed");
                }
            });
    }

    pub fn is_closed(&self) -> bool {
        self.tx.is_closed()
    }
}

#[cfg(test)]
mod tests;
