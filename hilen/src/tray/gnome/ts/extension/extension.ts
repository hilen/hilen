import Clutter from 'gi://Clutter';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import GdkPixbuf from 'gi://GdkPixbuf';
import Gio from 'gi://Gio';
import Meta from 'gi://Meta';
import St from 'gi://St';

import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as PanelMenu from 'resource:///org/gnome/shell/ui/panelMenu.js';

const BUS_NAME = 'io.github.hilen.Tray';
const OBJECT_PATH = '/io/github/hilen/Tray';
// The engine uses the extension only when this matches its own number.
const VERSION = 1;
// The title the engine gives the window of a tray panel.
const PANEL_TITLE = 'Tray panel';
// In points, the `GAP` and `MARGIN` of `place.rs` of the engine.
const GAP = 4;
const MARGIN = 8;

const INTERFACE = `<node>
  <interface name="${BUS_NAME}">
    <property name="Version" type="u" access="read"/>
    <method name="AddIcon">
      <arg name="id" type="s" direction="in"/>
      <arg name="png" type="ay" direction="in"/>
      <arg name="name" type="s" direction="in"/>
    </method>
    <method name="RemoveIcon">
      <arg name="id" type="s" direction="in"/>
    </method>
    <method name="Launch">
      <arg name="argv" type="as" direction="in"/>
      <arg name="cwd" type="s" direction="in"/>
      <arg name="env" type="as" direction="in"/>
    </method>
    <signal name="Clicked">
      <arg name="id" type="s"/>
      <arg name="x" type="i"/>
      <arg name="y" type="i"/>
      <arg name="width" type="i"/>
      <arg name="height" type="i"/>
    </signal>
  </interface>
</node>`;

interface Rect {
    x: number;
    y: number;
    width: number;
    height: number;
}

interface Icon {
    sender: string;
    id: string;
    button: TrayButton;
}

interface Sender {
    pid: number;
    lastButton: TrayButton | null;
    watch: number;
}

const TrayButton = GObject.registerClass(
class TrayButton extends PanelMenu.Button {
    declare private onClick: () => void;

    constructor(name: string, png: Uint8Array, onClick: () => void) {
        super(0.5, name, true);
        this.onClick = onClick;
        const stream = Gio.MemoryInputStream.new_from_bytes(new GLib.Bytes(png));
        this.add_child(new St.Icon({
            gicon: GdkPixbuf.Pixbuf.new_from_stream(stream, null),
            style_class: 'system-status-icon',
        }));
    }

    vfunc_event(event: Clutter.Event): boolean {
        const type = event.type();
        const press = type === Clutter.EventType.BUTTON_PRESS &&
            event.get_button() === Clutter.BUTTON_PRIMARY;
        if (press || type === Clutter.EventType.TOUCH_BEGIN) {
            this.onClick();
            return Clutter.EVENT_STOP;
        }
        return Clutter.EVENT_PROPAGATE;
    }
});
type TrayButton = InstanceType<typeof TrayButton>;

function rectOf(actor: Clutter.Actor): Rect {
    const [x, y] = actor.get_transformed_position();
    const [width, height] = actor.get_transformed_size();
    return {x: Math.round(x), y: Math.round(y), width: Math.round(width), height: Math.round(height)};
}

function contains(rect: Rect, x: number, y: number): boolean {
    return x >= rect.x && x < rect.x + rect.width && y >= rect.y && y < rect.y + rect.height;
}

function clamp(value: number, min: number, max: number): number {
    return Math.max(min, Math.min(value, max));
}

function messageOf(error: unknown): string {
    return error instanceof Error ? error.message : String(error);
}

class Host {
    // Keyed by `${sender} ${id}`.
    private icons = new Map<string, Icon>();
    private senders = new Map<string, Sender>();
    // The apps started through `Launch` with their process ids. Only their
    // windows can leave the window list, and their windows do not carry the
    // process id of the app.
    private clients = new Map<Meta.WaylandClient, number>();
    private panels = new Set<Meta.Window>();
    private dbus: Gio.DBusExportedObject;
    private nameId: number;
    private windowCreatedId: number;
    private mapId: number;
    private sessionId: number;
    private pressId: number;

    constructor() {
        this.dbus = Gio.DBusExportedObject.wrapJSObject(INTERFACE, this);
        this.dbus.export(Gio.DBus.session, OBJECT_PATH);
        this.nameId = Gio.bus_own_name_on_connection(Gio.DBus.session, BUS_NAME,
            Gio.BusNameOwnerFlags.NONE, null, null);
        this.windowCreatedId = global.display.connect('window-created',
            (_display, window) => this.hide(window));
        this.mapId = global.window_manager.connect('map',
            (_wm, actor) => this.place(actor.meta_window));
        this.sessionId = Main.sessionMode.connect('updated', () => this.showIcons());
        this.pressId = global.stage.connect('captured-event',
            (_stage, event: Clutter.Event) => this.pressed(event));
    }

    destroy() {
        global.stage.disconnect(this.pressId);
        Main.sessionMode.disconnect(this.sessionId);
        global.window_manager.disconnect(this.mapId);
        global.display.disconnect(this.windowCreatedId);
        Gio.bus_unown_name(this.nameId);
        this.dbus.unexport();
        for (const icon of this.icons.values())
            icon.button.destroy();
        for (const sender of this.senders.values())
            Gio.bus_unwatch_name(sender.watch);
        this.icons.clear();
        this.senders.clear();
        this.clients.clear();
        this.panels.clear();
    }

    get Version(): number {
        return VERSION;
    }

    AddIconAsync([id, png, name]: [string, Uint8Array, string], invocation: Gio.DBusMethodInvocation) {
        const sender = invocation.get_sender();
        if (!sender) {
            invocation.return_dbus_error('org.freedesktop.DBus.Error.Failed', 'The call has no sender');
            return;
        }
        const key = `${sender} ${id}`;
        this.removeIcon(key);
        const button: TrayButton = new TrayButton(name, png, () => this.clicked(sender, id, button));
        this.icons.set(key, {sender, id, button});
        Main.panel.addToStatusArea(`hilen-tray ${key}`, button);
        button.visible = !Main.sessionMode.isLocked;
        this.watch(sender);
        invocation.return_value(null);
    }

    RemoveIconAsync([id]: [string], invocation: Gio.DBusMethodInvocation) {
        this.removeIcon(`${invocation.get_sender()} ${id}`);
        invocation.return_value(null);
    }

    LaunchAsync([argv, cwd, env]: [string[], string, string[]], invocation: Gio.DBusMethodInvocation) {
        try {
            const launcher = new Gio.SubprocessLauncher({flags: Gio.SubprocessFlags.NONE});
            launcher.set_environ(env);
            launcher.set_cwd(cwd);
            const client = Meta.WaylandClient.new(global.context, launcher);
            const process = client.spawnv(global.display, argv);
            launcher.close();
            this.clients.set(client, Number(process.get_identifier()));
            process.wait_async(null, (_process, result) => {
                try {
                    process.wait_finish(result);
                } catch (error) {
                    console.warn(`hilen-tray: ${argv[0]} ended with ${messageOf(error)}`);
                }
                this.clients.delete(client);
            });
            console.log(`hilen-tray: started ${argv[0]}, process ${process.get_identifier()}`);
            invocation.return_value(null);
        } catch (error) {
            invocation.return_dbus_error('org.freedesktop.DBus.Error.Failed', messageOf(error));
        }
    }

    private removeIcon(key: string) {
        const icon = this.icons.get(key);
        if (!icon)
            return;
        this.icons.delete(key);
        const sender = this.senders.get(icon.sender);
        if (sender?.lastButton === icon.button)
            sender.lastButton = null;
        icon.button.destroy();
    }

    private watch(sender: string) {
        if (this.senders.has(sender))
            return;
        const record: Sender = {pid: 0, lastButton: null, watch: 0};
        this.senders.set(sender, record);
        record.watch = Gio.bus_watch_name_on_connection(Gio.DBus.session, sender,
            Gio.BusNameWatcherFlags.NONE, null, () => this.forget(sender));
        Gio.DBus.session.call('org.freedesktop.DBus', '/org/freedesktop/DBus',
            'org.freedesktop.DBus', 'GetConnectionUnixProcessID',
            new GLib.Variant('(s)', [sender]), new GLib.VariantType('(u)'),
            Gio.DBusCallFlags.NONE, -1, null, (connection, result) => {
                try {
                    [record.pid] = connection!.call_finish(result).deepUnpack() as [number];
                } catch (error) {
                    console.warn(`hilen-tray: no process id of ${sender}: ${messageOf(error)}`);
                }
            });
    }

    private forget(sender: string) {
        const record = this.senders.get(sender);
        if (!record)
            return;
        Gio.bus_unwatch_name(record.watch);
        this.senders.delete(sender);
        for (const [key, icon] of this.icons) {
            if (icon.sender === sender)
                this.removeIcon(key);
        }
    }

    private clicked(sender: string, id: string, button: TrayButton) {
        const record = this.senders.get(sender);
        if (record)
            record.lastButton = button;
        const rect = rectOf(button);
        Gio.DBus.session.emit_signal(sender, OBJECT_PATH, BUS_NAME, 'Clicked',
            new GLib.Variant('(siiii)', [id, rect.x, rect.y, rect.width, rect.height]));
    }

    private showIcons() {
        for (const icon of this.icons.values())
            icon.button.visible = !Main.sessionMode.isLocked;
    }

    private hide(window: Meta.Window) {
        for (const client of this.clients.keys()) {
            if (client.owns_window(window))
                client.hide_from_window_list(window);
        }
    }

    private pidOf(window: Meta.Window): number {
        for (const [client, pid] of this.clients) {
            if (client.owns_window(window))
                return pid;
        }
        return window.get_pid();
    }

    private buttonOf(pid: number): TrayButton | null {
        for (const [sender, record] of this.senders) {
            if (record.pid !== pid)
                continue;
            if (record.lastButton)
                return record.lastButton;
            for (const icon of this.icons.values()) {
                if (icon.sender === sender)
                    return icon.button;
            }
        }
        return null;
    }

    // Wayland gives an app no say in where its window goes, so the panel
    // moves next to its icon here, before its first frame shows.
    private place(window: Meta.Window | null) {
        if (!window || window.get_title() !== PANEL_TITLE)
            return;
        const button = this.buttonOf(this.pidOf(window));
        if (!button)
            return;
        const icon = rectOf(button);
        const monitor = Main.layoutManager.findIndexForActor(button);
        const screen = Main.layoutManager.monitors[monitor];
        const area = Main.layoutManager.getWorkAreaForMonitor(monitor);
        const frame = window.get_frame_rect();
        const scale = St.ThemeContext.get_for_stage(global.stage as Clutter.Stage).scale_factor;
        const gap = GAP * scale;
        const margin = MARGIN * scale;
        const over = icon.y + icon.height / 2 > screen.y + screen.height / 2;
        const top = over ? icon.y - gap - frame.height : icon.y + icon.height + gap;
        const x = clamp(icon.x, area.x + margin, area.x + area.width - margin - frame.width);
        const y = clamp(top, area.y, area.y + area.height - frame.height);
        window.move_frame(true, x, y);
        window.make_above();
        window.activate(global.get_current_time());
        this.panels.add(window);
        window.connect('unmanaged', () => this.panels.delete(window));
    }

    // A press on the bar or on a bare desktop leaves the focus on the panel,
    // so the engine, which closes a panel when it loses the focus, would
    // leave it open. A press on an icon is for its app, which toggles its
    // panel itself.
    private pressed(event: Clutter.Event): boolean {
        const type = event.type();
        if (type !== Clutter.EventType.BUTTON_PRESS && type !== Clutter.EventType.TOUCH_BEGIN)
            return Clutter.EVENT_PROPAGATE;
        const [x, y] = event.get_coords();
        for (const icon of this.icons.values()) {
            if (contains(rectOf(icon.button), x, y))
                return Clutter.EVENT_PROPAGATE;
        }
        for (const panel of this.panels) {
            if (!contains(panel.get_frame_rect(), x, y))
                panel.delete(event.get_time());
        }
        return Clutter.EVENT_PROPAGATE;
    }
}

export default class HilenTrayExtension extends Extension {
    private host: Host | null = null;

    enable() {
        this.host = new Host();
    }

    disable() {
        this.host?.destroy();
        this.host = null;
    }
}
