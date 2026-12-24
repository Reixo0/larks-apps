# larks-apps

Native apps for Larks devices, and the libraries they share. Written in Rust
with GPUI.

Device services and per-device configuration are in
[LarksPhone](https://github.com/Reixo0/larks-phone).

## Layout

| Path | Contents |
|---|---|
| `apps/<name>/` | One app per directory, with its own README and device build scripts. |
| `libraries/<name>/` | Our crates shared by the apps. |

Everything is one Cargo workspace. The root `Cargo.toml` carries the release
profile and the `[patch.crates-io]` entries GPUI needs (zed's `async-process`,
`async-task` and `calloop`); a member's own patches are ignored.

## Apps

| Name | Purpose |
|---|---|
| [`messages`](apps/messages) | SMS app, on LarksPhone's dmail, and its notifier |
| [`calls`](apps/calls) | Phone and contacts app; calls are mocked until dmail's Voice1 works |
| [`camera`](apps/camera) | Camera app: our own raw pipeline, burst photos, front and back cameras |
| [`settings`](apps/settings) | Phone settings: pages in groups, search, Islands controls; the settings are made up for now |
| [`sensors`](apps/sensors) | What the phone's sensors read, from LarksPhone's steinerd: orientation, compass, level, gyroscope, ambient light, proximity |
| [`files`](apps/files) | File manager: folders, search, bin, archives, photos and texts; copies go on without its window |
| [`gallery`](apps/gallery) | Photos and videos by day and by album, with the viewer Files has |

## Libraries

| Name | Purpose |
|---|---|
| [`larks-viewer`](libraries/larks-viewer) | The full-screen viewer of photos, videos and songs, and what it and the file lists read with |
| [`larks-contacts`](libraries/larks-contacts) | The contacts folder of vCard files, number matching as dmail does, inotify following |
| [`larks-look`](libraries/larks-look) | Larks's application look: dark and light palettes, floors, radii, motion, mobile layout tokens, live settings |
| [`larks-look-gpui`](libraries/larks-look-gpui) | The mobile materials as GPUI elements: island, glass group, chip, the text field, shared icons |

## Build

From an app's directory, `cargo run --release` on the host; the app's README
covers device builds. Output goes to `target/` here.

## Icons

Each app's launcher icon is drawn for Larks: `apps/<name>/org.larks.<Name>.svg`
is the source, on a white circle that fills the 512-unit square as Android's
masked icons do. The PNG beside it is what gets installed. After changing the
drawing, render it again:

```
rsvg-convert -w 512 -h 512 org.larks.<Name>.svg -o org.larks.<Name>.png
```

The handset in Calls is the Material icon `call` (Apache 2.0).

Inside the apps, the icons are Google's [Material Symbols](https://github.com/google/material-design-icons)
(Rounded, filled), under the Apache License 2.0, kept in
`libraries/larks-look-gpui/LICENSE-material-symbols`.
The ones in `libraries/larks-look-gpui/icons` come from the Settings app of the
Android Open Source Project and Evolution X, under the same license; those of
`a11y-reader`, `a11y-speak`, `a11y-menu`, `a11y-voice`, `a11y-switch`,
`at-a-glance`, `buttons`, `dock`, `home-screen`, `profiles`, `quick-share`,
`rules` and `wellbeing` are drawn for Larks.

The apps are set in Google Sans Flex, installed as a system font from
`fonts/google-sans-flex`, unmodified, under the SIL Open Font License 1.1 kept
beside it.

On the phone, an app's `.desktop` file goes in `~/.local/share/applications`
and its icon in `~/.local/share/icons/hicolor/512x512/apps`; the `Icon=` key
names it.

## License

larks-apps is source-available, not open source. It uses the
[Sustainable Use License](LICENSE.md), the license n8n uses:

- Anyone may use and change it, including inside a company.
- Non-commercial projects may ship it, free of charge.
- Shipping it for a commercial purpose, such as on phones, in OS images or in
  paid apps and services, needs a separate license:
  doctor.logix@gmail.com.

[Larks](https://github.com/Reixo0/larks),
[linux-perpetua](https://github.com/denialwm/linux-perpetua) and
[LarksPhone](https://github.com/Reixo0/larks-phone) are open source.

## Origin

Larks's apps started as a fork of [denial-apps](https://github.com/denialwm/denial-apps) by Doctor Logix; see LICENSE.
