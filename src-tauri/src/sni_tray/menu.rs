//! The `com.canonical.dbusmenu` object behind each tray item.

use std::collections::HashMap;

use zbus::zvariant::{OwnedValue, Str, Value};

use super::{LayoutItem, OpenMainCallback, TrayMsg};
use crate::native_text::{Text, text};

pub(super) struct DbusMenu {
    pub(super) tx: tauri::async_runtime::Sender<TrayMsg>,
    pub(super) on_open_main: OpenMainCallback,
}

#[zbus::interface(name = "com.canonical.dbusmenu")]
impl DbusMenu {
    #[zbus(property)]
    fn version(&self) -> u32 {
        3
    }

    #[zbus(property)]
    fn text_direction(&self) -> &str {
        "ltr"
    }

    #[zbus(property)]
    fn status(&self) -> &str {
        "normal"
    }

    #[zbus(property)]
    fn icon_theme_path(&self) -> Vec<String> {
        Vec::new()
    }

    fn get_layout(
        &self,
        parent_id: i32,
        _recursion_depth: i32,
        _property_names: Vec<String>,
    ) -> zbus::fdo::Result<(u32, LayoutItem)> {
        if parent_id != 0 {
            return Ok((
                crate::native_text::revision(),
                (parent_id, HashMap::new(), Vec::new()),
            ));
        }

        let mut root_props = HashMap::new();
        root_props.insert(
            "children-display".to_owned(),
            OwnedValue::from(Str::from("submenu")),
        );

        let mut child_props = HashMap::<String, Value<'_>>::new();
        child_props.insert("label".to_owned(), Value::from(text(Text::OpenApp)));
        child_props.insert("enabled".to_owned(), Value::from(true));
        child_props.insert("visible".to_owned(), Value::from(true));

        let child_value =
            OwnedValue::try_from(Value::from((1i32, child_props, Vec::<Value<'_>>::new())))
                .map_err(|err| zbus::fdo::Error::Failed(err.to_string()))?;

        Ok((
            crate::native_text::revision(),
            (0, root_props, vec![child_value]),
        ))
    }

    fn get_group_properties(
        &self,
        _ids: Vec<i32>,
        _property_names: Vec<String>,
    ) -> Vec<(i32, HashMap<String, OwnedValue>)> {
        Vec::new()
    }

    fn get_property(&self, _id: i32, _name: &str) -> OwnedValue {
        OwnedValue::from(Str::from(""))
    }

    #[zbus(signal)]
    pub(super) async fn layout_updated(
        emitter: &zbus::object_server::SignalEmitter<'_>,
        revision: u32,
        parent: i32,
    ) -> zbus::Result<()>;

    fn about_to_show(&self, _id: i32) -> bool {
        false
    }

    fn about_to_show_group(&self, _ids: Vec<i32>) -> (Vec<i32>, Vec<i32>) {
        (Vec::new(), Vec::new())
    }

    fn event(&self, id: i32, event_id: &str, _data: OwnedValue, _timestamp: u32) {
        if id == 0 && event_id == "opened" {
            if self.tx.try_send(TrayMsg::DismissNativeAndToggle).is_err() {
                eprintln!("dropping tray dismiss-and-toggle: channel full or closed");
            }
        } else if id == 1 && event_id == "clicked" {
            (self.on_open_main)();
        }
    }

    fn event_group(&self, events: Vec<(i32, String, OwnedValue, u32)>) -> Vec<i32> {
        for (id, event_id, _data, _timestamp) in events {
            if id == 0 && event_id == "opened" {
                if self.tx.try_send(TrayMsg::DismissNativeAndToggle).is_err() {
                    eprintln!("dropping tray dismiss-and-toggle: channel full or closed");
                }
            } else if id == 1 && event_id == "clicked" {
                (self.on_open_main)();
            }
        }
        Vec::new()
    }
}
