import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';

import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

const TARGET_SNI_ID = 'dev.agentsmanager.app';
const TRAY_WINDOW_TITLE = 'Agents Manager Tray';
const SNI_INTERFACE = 'org.kde.StatusNotifierItem';
const SNI_OBJECT_PATH = '/StatusNotifierItem';
const WATCHER_INTERFACE = 'org.kde.StatusNotifierWatcher';
const WATCHER_OBJECT_PATH = '/StatusNotifierWatcher';

export default class AgentsManagerTrayExtension extends Extension {
    enable() {
        this._hookedActors = new Map();
        this._pendingIndicators = new Map();
        this._trayWindowSignals = new Map();
        this._boxSignals = [];
        this._dbusSignalIds = [];
        this._syncIdleId = 0;
        this._pendingFocusTimestamp = 0;
        this._pendingFocusUntil = 0;
        this._suppressBlurUntil = 0;
        this._stageCaptureId = global.stage.connect('captured-event', (_stage, event) =>
            this._onStageCapturedEvent(event),
        );
        this._windowCreatedId = global.display.connect('window-created', (_display, win) =>
            this._watchTrayWindow(win),
        );
        this._focusWindowId = global.display.connect('notify::focus-window', () =>
            this._onFocusWindowChanged(),
        );

        for (const actor of global.get_window_actors()) {
            if (actor.meta_window)
                this._watchTrayWindow(actor.meta_window);
        }

        for (const box of this._getPanelBoxes()) {
            const addedId = box.connect('child-added', () => this._scheduleSync());
            const removedId = box.connect('child-removed', () => this._scheduleSync());
            this._boxSignals.push([box, addedId], [box, removedId]);
        }

        for (const member of [
            'StatusNotifierItemRegistered',
            'StatusNotifierItemUnregistered',
        ]) {
            const id = Gio.DBus.session.signal_subscribe(
                null,
                WATCHER_INTERFACE,
                member,
                WATCHER_OBJECT_PATH,
                null,
                Gio.DBusSignalFlags.NONE,
                () => this._scheduleSync(),
            );
            this._dbusSignalIds.push(id);
        }

        this._syncIndicators();
    }

    disable() {
        if (this._stageCaptureId) {
            global.stage.disconnect(this._stageCaptureId);
            this._stageCaptureId = 0;
        }

        if (this._windowCreatedId) {
            global.display.disconnect(this._windowCreatedId);
            this._windowCreatedId = 0;
        }

        if (this._focusWindowId) {
            global.display.disconnect(this._focusWindowId);
            this._focusWindowId = 0;
        }

        for (const [obj, signalIds] of this._trayWindowSignals) {
            for (const id of signalIds)
                obj.disconnect(id);
        }
        this._trayWindowSignals.clear();

        if (this._syncIdleId) {
            GLib.source_remove(this._syncIdleId);
            this._syncIdleId = 0;
        }

        for (const id of this._dbusSignalIds)
            Gio.DBus.session.signal_unsubscribe(id);
        this._dbusSignalIds = [];

        for (const [box, signalId] of this._boxSignals)
            box.disconnect(signalId);
        this._boxSignals = [];

        for (const [actor, signalIds] of this._hookedActors) {
            for (const id of signalIds)
                actor.disconnect(id);
        }
        this._hookedActors.clear();

        for (const [indicator, signalIds] of this._pendingIndicators) {
            for (const id of signalIds)
                indicator.disconnect(id);
        }
        this._pendingIndicators.clear();
    }

    _getPanelBoxes() {
        return [
            Main.panel?._leftBox,
            Main.panel?._centerBox,
            Main.panel?._rightBox,
        ].filter(Boolean);
    }

    _scheduleSync() {
        if (this._syncIdleId)
            return;

        this._syncIdleId = GLib.idle_add(GLib.PRIORITY_DEFAULT_IDLE, () => {
            this._syncIdleId = 0;
            this._syncIndicators();
            return GLib.SOURCE_REMOVE;
        });
    }

    _collectCandidateActors() {
        const actors = new Set();

        for (const item of Object.values(Main.panel?.statusArea ?? {})) {
            if (item?._indicator)
                actors.add(item);
        }

        for (const box of this._getPanelBoxes()) {
            for (const container of box.get_children()) {
                const candidate = container?._indicator
                    ? container
                    : container?.get_child?.();
                if (candidate?._indicator)
                    actors.add(candidate);
            }
        }

        return actors;
    }

    _syncIndicators() {
        const activeActors = this._collectCandidateActors();

        for (const [actor, signalIds] of this._hookedActors) {
            if (!activeActors.has(actor)) {
                for (const id of signalIds)
                    actor.disconnect(id);
                this._hookedActors.delete(actor);
            }
        }

        for (const actor of activeActors) {
            const indicator = actor._indicator;
            if (!indicator)
                continue;

            // Only ubuntu-appindicators AppIndicator objects expose busName;
            // other panel items (dateMenu, etc.) also have `_indicator`.
            if (!('busName' in indicator))
                continue;

            if (!indicator.id) {
                try {
                    this._watchPendingIndicator(indicator);
                } catch (e) {
                    logError(e, 'agents-manager-tray: cannot watch indicator');
                }
                continue;
            }

            if (!this._isTargetIndicator(indicator))
                continue;

            if (this._hookedActors.has(actor))
                continue;

            const capturedId = actor.connect('captured-event', (target, event) =>
                this._onCapturedEvent(target, event),
            );
            const destroyId = actor.connect('destroy', () => {
                this._hookedActors.delete(actor);
            });
            this._hookedActors.set(actor, [capturedId, destroyId]);
        }
    }

    _watchPendingIndicator(indicator) {
        if (this._pendingIndicators.has(indicator))
            return;

        const clearPending = () => {
            const ids = this._pendingIndicators.get(indicator);
            if (!ids)
                return;
            for (const id of ids)
                indicator.disconnect(id);
            this._pendingIndicators.delete(indicator);
        };

        const readyId = indicator.connect('ready', () => {
            clearPending();
            this._scheduleSync();
        });
        const destroyId = indicator.connect('destroy', () => {
            clearPending();
        });
        this._pendingIndicators.set(indicator, [readyId, destroyId]);
    }

    _onCapturedEvent(actor, event) {
        if (event.type() !== Clutter.EventType.BUTTON_PRESS)
            return Clutter.EVENT_PROPAGATE;

        const button = event.get_button();
        if (
            button !== Clutter.BUTTON_PRIMARY &&
            button !== Clutter.BUTTON_SECONDARY
        )
            return Clutter.EVENT_PROPAGATE;

        const indicator = actor._indicator;
        if (!this._isTargetIndicator(indicator))
            return Clutter.EVENT_PROPAGATE;

        const [actorX, actorY] = actor.get_transformed_position();
        const [actorW, actorH] = actor.get_transformed_size();
        const x = Math.round(actorX + actorW / 2);

        let y;
        if (Main.panel) {
            const [, panelY] = Main.panel.get_transformed_position();
            const [, panelH] = Main.panel.get_transformed_size();
            y =
                panelH > 0
                    ? Math.round(panelY + panelH)
                    : Math.round(actorY + actorH);
        } else {
            y = Math.round(actorY + actorH);
        }

        if (!this._findVisibleTrayWindow()) {
            const time = event.get_time() || global.get_current_time();
            const now = GLib.get_monotonic_time();
            this._pendingFocusTimestamp = time;
            this._pendingFocusUntil = now + 1_500_000;
            this._suppressBlurUntil = now + 400_000;
        }

        this._invokeContextMenu(indicator, x, y);
        return Clutter.EVENT_STOP;
    }

    _watchTrayWindow(metaWindow) {
        if (!metaWindow || metaWindow.title !== TRAY_WINDOW_TITLE)
            return;

        const actor = metaWindow.get_compositor_private?.();
        if (!actor || this._trayWindowSignals.has(actor))
            return;

        const visibleId = actor.connect('notify::visible', () => {
            if (actor.visible)
                this._activatePendingTrayWindow(metaWindow);
        });
        const destroyId = actor.connect('destroy', () => {
            this._trayWindowSignals.delete(actor);
        });
        this._trayWindowSignals.set(actor, [visibleId, destroyId]);

        if (actor.visible)
            this._activatePendingTrayWindow(metaWindow);
    }

    _activatePendingTrayWindow(metaWindow) {
        const now = GLib.get_monotonic_time();
        const timestamp =
            now <= this._pendingFocusUntil && this._pendingFocusTimestamp
                ? this._pendingFocusTimestamp
                : global.get_current_time();

        this._pendingFocusUntil = 0;
        this._pendingFocusTimestamp = 0;
        this._suppressBlurUntil = now + 400_000;
        metaWindow.activate(timestamp);
    }

    _onFocusWindowChanged() {
        const trayWindow = this._findVisibleTrayWindow();
        if (!trayWindow)
            return;

        const focusWindow = global.display.focus_window;
        if (focusWindow === trayWindow)
            return;

        if (GLib.get_monotonic_time() < this._suppressBlurUntil)
            return;

        trayWindow.delete(global.get_current_time());
    }

    _onStageCapturedEvent(event) {
        if (event.type() !== Clutter.EventType.BUTTON_PRESS)
            return Clutter.EVENT_PROPAGATE;

        const trayWindow = this._findVisibleTrayWindow();
        if (!trayWindow)
            return Clutter.EVENT_PROPAGATE;

        const target = event.get_source();
        if (target && this._isHookedActorTarget(target))
            return Clutter.EVENT_PROPAGATE;

        const [ex, ey] = event.get_coords();
        const rect = trayWindow.get_frame_rect?.();
        if (!rect)
            return Clutter.EVENT_PROPAGATE;

        const inside =
            ex >= rect.x &&
            ex < rect.x + rect.width &&
            ey >= rect.y &&
            ey < rect.y + rect.height;
        if (!inside) {
            trayWindow.delete(event.get_time() || global.get_current_time());
        }

        return Clutter.EVENT_PROPAGATE;
    }

    _findVisibleTrayWindow() {
        for (const actor of global.get_window_actors()) {
            if (!actor.visible)
                continue;
            const metaWindow = actor.meta_window;
            if (metaWindow && !metaWindow.minimized && metaWindow.title === TRAY_WINDOW_TITLE)
                return metaWindow;
        }
        return null;
    }

    _isTargetIndicator(indicator) {
        const id = indicator?.id;
        return Boolean(
            id &&
                indicator?.busName &&
                (id === TARGET_SNI_ID || id.startsWith(`${TARGET_SNI_ID}.`)),
        );
    }

    _isHookedActorTarget(target) {
        for (const actor of this._hookedActors.keys()) {
            if (actor === target || actor.contains?.(target))
                return true;
        }
        return false;
    }

    _invokeContextMenu(indicator, x, y) {
        const objectPath = indicator._proxy?.gObjectPath || SNI_OBJECT_PATH;
        Gio.DBus.session.call(
            indicator.busName,
            objectPath,
            SNI_INTERFACE,
            'ContextMenu',
            new GLib.Variant('(ii)', [x, y]),
            null,
            Gio.DBusCallFlags.NONE,
            -1,
            null,
            (conn, res) => {
                try {
                    conn.call_finish(res);
                } catch (err) {
                    if (!err.matches(Gio.IOErrorEnum, Gio.IOErrorEnum.CANCELLED)) {
                        console.error(
                            `agents-manager-tray: ContextMenu failed: ${err.message}`,
                        );
                    }
                }
            },
        );
    }
}
