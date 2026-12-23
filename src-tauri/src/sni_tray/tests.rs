use super::*;

#[test]
fn update_keeps_the_latest_icon_and_announces_only_changes() {
    let (tx, mut rx) = tauri::async_runtime::channel::<TrayMsg>(1);
    let handle = SniTrayHandle {
        tx,
        registered: Arc::default(),
        data: Arc::new(Mutex::new(TrayData {
            icons: Vec::new(),
            tooltip: "a".to_owned(),
            status: "Active".to_owned(),
            icons_changed: false,
            tooltip_changed: false,
        })),
    };

    handle.update(Vec::new(), "a".to_owned());
    assert!(rx.try_recv().is_err(), "unchanged data is not announced");

    handle.set_tooltip("b".to_owned());
    handle.update(Vec::new(), "c".to_owned());
    assert!(rx.try_recv().is_ok());
    assert_eq!(
        handle.data.lock().map(|d| d.tooltip.clone()).ok(),
        Some("c".to_owned())
    );
    assert_eq!(
        handle
            .data
            .lock()
            .map(|d| (d.icons_changed, d.tooltip_changed))
            .ok(),
        Some((false, true)),
        "a tooltip change does not announce a new icon"
    );
}

#[test]
fn rgba_to_argb_icon_converts_pixel_order() {
    let rgba = vec![0x11, 0x22, 0x33, 0xff, 0xaa, 0xbb, 0xcc, 0x00];
    let icon = rgba_to_argb_icon(rgba, 2);
    assert_eq!(icon.width, 2);
    assert_eq!(icon.height, 2);
    assert_eq!(
        icon.data,
        vec![0xff, 0x11, 0x22, 0x33, 0x00, 0xaa, 0xbb, 0xcc]
    );
}
