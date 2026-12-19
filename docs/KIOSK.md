# evo kiosk (eng)

Kiosk browser + boot integration + hardware acceptance surface for `v0.1.13`.

## Process shape

```text
non-headless boot
  -> Plymouth (evo-device-boot)
  -> handoff (this repo / unit)
  -> evo-kiosk-preflight
       -> DRM probe
       -> wait for /run/evo/kiosk.sock (readiness only)
  -> evo-kiosk-launch
       -> resolve /etc/evo/kiosk.toml + overlays
       -> exec labwc --session evo-kiosk-session
  -> evo-kiosk-session
       -> scale / rotation / OSK / cursor
       -> exec evo-kiosk-browser
  -> evo-kiosk-browser
       -> mint on /run/evo/kiosk.sock
       -> inject bearer into localStorage.evoBearer (Start-time user script)
       -> navigate to local UI URL
```

## Paths

| Role | Path |
| --- | --- |
| TOML defaults | `/etc/evo/kiosk.toml` |
| Runtime overlays | `/var/lib/evo/settings/kiosk/<key>` |
| labwc config | `/etc/evo/labwc/rc.xml` |
| Helpers | `/usr/local/bin/evo-kiosk-{preflight,launch,session,browser,watch-settings,screen}` |
| Mint socket | `/run/evo/kiosk.sock` (override: `EVO_KIOSK_SOCK`) |
| Unit | `evo-kiosk.service` |
| Runtime dir | `/run/evo-kiosk` (systemd `RuntimeDirectory`) |

## Mint ownership

The **browser binary** owns `mint_local_kiosk_session` and bearer inject against `/run/evo/kiosk.sock` only (never `/run/evo/evo.sock`). Inject path is `localStorage.evoBearer` (matches evo-ui `storedBearer`); the bearer never appears in systemd `Environment=` or world-readable files. Session/launch scripts may wait for socket readiness; they must not mint, carry, or log the bearer. Silent renewal and WebProcess-crash remint stay in the browser process. The browser also probes the steward about every 15 seconds with the bearer it holds; if the steward refuses it (revoked, reset, key rotated), the browser drops it, mints a new one on the local socket and reloads the page, with no unit restart. This watch runs only when `KIOSK_URL` is plain `http`.

## Environment variables

| Variable | Default | Who reads | Notes |
| --- | --- | --- | --- |
| `KIOSK_URL` | `http://127.0.0.1/` | launch → session → browser | Overridden by TOML `url` |
| `KIOSK_TOML` | `/etc/evo/kiosk.toml` | launch | |
| `KIOSK_SETTINGS_DIR` | `/var/lib/evo/settings/kiosk` | launch | Overlay files win over TOML |
| `KIOSK_OUTPUT` | empty (first) | launch | Optional wlroots output name |
| `EVO_KIOSK_SOCK` | `/run/evo/kiosk.sock` | preflight (+ browser) | Existence check only in preflight |
| `EVO_KIOSK_SOCK_WAIT_SECS` | `30` | preflight | |
| `KIOSK_ZOOM` | from overlay/TOML | session → browser | |
| `KIOSK_SCALE` | from overlay/TOML | session | `auto` skips wlr-randr scale |
| `KIOSK_ROT` | from launch | session | Applied with scale in one wlr-randr call |
| `KIOSK_CURSOR` | from overlay/TOML | session | `hide` fires F24 HideCursor |
| `OSK` / `OSK_FORCE_SHOW` / `KIOSK_OSK_LAYOUT` | from overlay/TOML | session | |

Never put bearer tokens in systemd `Environment=` or world-readable files.

## Overlay / TOML keys

Overlays are single-line files under `/var/lib/evo/settings/kiosk/`. Overlay wins over TOML; empty overlay falls through.

| Key | Values | Notes |
| --- | --- | --- |
| `url` | URL string | Default loopback UI |
| `rotation` | `0` / `90` / `180` / `270` (or `normal`) | |
| `cursor` | `auto` / `show` / `hide` | |
| `osk` | `squeekboard` / `wvkbd` / `none` | |
| `osk_layout` | XKB code (`us`, `gb`, …) | |
| `osk_force_show` | `true` / `false` | Debug only |
| `auto_rotate` | `true` / `false` | Reserved; session does not drive accel yet |
| `zoom` | float or `auto` | WebKit page zoom |
| `scale` | float or `auto` | wlroots output scale via wlr-randr |
| `xkb_layout` | XKB code | Passed as `WLR_XKB_LAYOUT` |
| `sleep_timeout_seconds` | integer, `0` or 5 and above | Idle seconds before the screen sleeps; `0` never sleeps. Default `120` |
| `sleep_inhibit_while_playing` | `true` / `false` | Keep the screen awake while something plays. Default `true` |
| `sleep_method` | `auto` / `power_off` / `blank` | How the screen sleeps; see Screen sleep. Default `auto` |

## Screen sleep

`evo-kiosk-watch-settings` keeps one `swayidle` process armed with the effective timeout. `swayidle` calls `evo-kiosk-screen sleep` when the timeout passes without input and `evo-kiosk-screen wake` on the next touch, key or pointer event. Applied live; no kiosk restart.

The effective timeout is `sleep_timeout_seconds`, or disabled while `sleep_inhibit_while_playing` is `true` and playback is active (`sleep_inhibit_active`, written by the audio side). When playback starts while the screen is asleep, the screen wakes. A settings write that changes neither the effective timeout nor `sleep_method` leaves the running timer alone: the idle countdown is not reset and a sleeping screen is not woken.

The screen sleeps in one of two ways:

| Method | What happens | Wake |
| --- | --- | --- |
| `power_off` | The output is switched off (`wlopm`), a full modeset; the panel loses its signal and goes to standby | The output is switched back on, a full modeset |
| `blank` | The output stays driven; `evo-kiosk-browser` covers the page with a black surface. The panel stays lit | The cover is removed; no modeset |

With `blank`, the touch that wakes the screen is taken by the cover and does not reach the page. With `power_off`, input is delivered to the page while the output is off, so the waking touch also lands on the page.

With `sleep_method` set to `auto` the method is chosen each time the screen goes to sleep:

1. `blank` if a connected display is one that does not survive a power-off / power-on cycle: on the list built into `evo-kiosk-screen`, or recorded on this device by the power guard.
2. `blank` if the power guard cannot be written.
3. `power_off` otherwise.

`power_off` or `blank` in the overlay overrides the choice.

**Power guard.** While it uses `power_off`, `evo-kiosk-screen` keeps two markers on disk and reads them at session start.

- **At a switch.** Immediately before an output is switched off, and again before it is switched back on, a marker is written; it is removed once the device has stayed up for two seconds after the call. A marker that was written during an earlier boot means the device went down while the display was switching. The connected displays are recorded at once.
- **While the output is off.** A second marker is on disk from the switch-off until the wake. A marker that was written during an earlier boot means the device stopped, by a hang or a power cut, while the display was off. The stop is counted against each display that was connected. Two stops in a row record the display. A sleep of thirty minutes or more that ends in a normal wake starts the count again.

From the session after a display is recorded, the screen blanks instead of powering off. Each counted stop and each record is logged as a warning (`evo-kiosk-screen` in the journal). A display is identified by board name, connector and EDID manufacturer and product code. A wake that arrives while a sleep is still inside its two seconds is carried out as soon as they have passed.

An orderly stop of the kiosk session, a shutdown or restart of the device included, wakes the screen first and is not counted. Power that is cut twice in a row while the screen is off is counted like any other stop and records the display; `sleep_method` set to `power_off`, or deleting the record, brings the power-off back.

| File | Role |
| --- | --- |
| `/var/lib/evo/settings/kiosk/screen-state/power_change_pending` | Power guard marker; present only while an output is switching off or on |
| `/var/lib/evo/settings/kiosk/screen-state/output_off` | Power guard marker; present while an output is switched off |
| `/var/lib/evo/settings/kiosk/screen-state/off_period_stops` | Stops counted while an output was off. Delete the file to start the count again |
| `/var/lib/evo/settings/kiosk/screen-state/power_off_unsafe` | Displays recorded by the power guard. Delete the file to forget them |
| `$XDG_RUNTIME_DIR/evo-kiosk-screen.asleep` | Present while the screen is asleep; holds the method in use |
| `$XDG_RUNTIME_DIR/evo-kiosk-blank` | Blank request; present while the screen is asleep with `blank` |
| `$XDG_RUNTIME_DIR/evo-kiosk-blank.shown` | Written by `evo-kiosk-browser`; present exactly while its black cover is on screen |

`evo-kiosk-screen status`, run as the kiosk user, prints the configured and resolved method, the reason, the connected display keys, whether the screen is asleep, whether the browser's cover is up and the number of stops counted against a connected display (`off_period_stops`). If a blank request is not confirmed by the browser within two seconds, `evo-kiosk-screen` logs a warning and leaves the request in place.

## Autostart

Default enabled when DRM/display is present (`ConditionPathExistsGlob=/dev/dri/card*` + `systemctl enable` from install). Headless installs files but does not enable. Operator Settings toggle can disable/enable. `User=` is a distribution drop-in, not hardcoded in the unit.

## Install

```bash
sudo ./scripts/install/install.sh
# optional runtime apt packages:
sudo KIOSK_INSTALL_PACKAGES=1 ./scripts/install/install.sh
# install files but do not enable:
sudo KIOSK_FORCE_ENABLE=0 ./scripts/install/install.sh
```

## OSK theming

Stock squeekboard chrome follows the UI-committed `ui.theme`. The UI workspace ships derived GTK-CSS packs with each UI release; the kiosk consumes them. There is no theme-id space owned by the framework — the five ids below come from the UI's approved theme set and change only when the UI workspace ships new packs.

**UI contract.** Both sides agree on exactly this surface; changes require a joint update to this section and the matching UI handoff.

| Surface | Value |
| --- | --- |
| Allowed theme ids | `evo-default`, `night-sky`, `sunrise`, `air`, `liquid` |
| Pack location | `/opt/evo/ui/current/osk/gtk/<id>.css` (owned by UI release) |
| Active CSS target | `$HOME/.config/gtk-3.0/gtk.css` (kiosk service user) |
| Authoritative trigger | `/opt/evo/ui/data/settings.json` → `.settings["ui.theme"]` (runtime rewrites this atomically on every committed Apply) |
| Publish record (optional override, persistent) | `/var/lib/evo/ui/osk_theme` — one line, theme id |
| Publish record (optional override, ephemeral) | `/run/evo/ui-osk-theme` — one line, theme id |
| Fallback id | `evo-default` |
| `GTK_THEME` base — dark | `Adwaita:dark` for `evo-default`, `night-sky`, `sunrise`, `liquid` |
| `GTK_THEME` base — light | `Adwaita` for `air` |

**Resolution priority** (kiosk-side, in [layer/bin/evo-kiosk-osk-theme](layer/bin/evo-kiosk-osk-theme)): persistent record → ephemeral record → `settings.json` `ui.theme` → `evo-default`. First hit wins; unknown ids are rejected and collapsed to the fallback. Publish records are optional operator overrides — the runtime does not write them today; they exist so an operator or a follow-on tool can force a specific id without touching `settings.json`.

**Boot apply.** `evo-kiosk-session`'s `start_squeekboard` delegates to `/usr/local/bin/evo-kiosk-osk-theme`. The helper resolves the id, copies the matching pack to `~/.config/gtk-3.0/gtk.css`, computes the `GTK_THEME` base, and spawns squeekboard with that env. Pidfile at `$XDG_RUNTIME_DIR/evo-kiosk-squeekboard.pid` tracks the child so live refresh can restart it cleanly.

**Live refresh.** `evo-kiosk-watch-settings` watches `/opt/evo/ui/data` (the runtime-owned settings dir), plus both publish-record dirs, via inotify (polling fallback covers the same paths). The trigger event is `moved_to` — the runtime rewrites `settings.json` via tempfile + `rename(2)`, so a watch on the file inode alone would silently miss subsequent Applys (the same class of miss as the earlier `udevadm --action=change` touch-calibration bug). On any qualifying event the watcher re-invokes the helper. The helper short-circuits to a no-op when the resolved theme is unchanged AND the tracked squeekboard is still alive — an unrelated Apply (volume step, network mode, timezone) that rewrites `settings.json` does not cycle the OSK. When the theme actually changes, the helper kills the tracked squeekboard and spawns a fresh one with the new pack and `GTK_THEME`. labwc, the browser, and the `evo-kiosk` unit are not touched.

**Degraded behaviour.** Missing pack for the selected id → fall back to `evo-default` pack; if that too is missing → leave `gtk.css` unchanged and start stock squeekboard. Each fallback step emits one `WARN` line in the kiosk journal. The session never fails to start over a theme problem.

**Not in scope.** The kiosk does not generate CSS from the UI's `styles.css`, does not maintain a parallel dark/light catalog, does not compile custom wvkbd themes for branding, and does not start `gnome-session` to silence the benign `Could not register to session manager … org.gnome.SessionManager` line seen under labwc.

## Stack locks

- labwc + GTK4 + webkit2gtk 6
- maximize (not fullscreen) for OSK / layer-shell
- browser owns mint + cookie inject on `/run/evo/kiosk.sock` only
- default-on when non-headless
