# Camera

Camera app for Larks phones, written with GPUI. The cameras are braun's,
LarksPhone's camera service (larks-phone/services/camera/braun): it finds
them, streams them, runs exposure, white balance and focus, renders the
preview and develops the photos. The app opens the camera picked (the
main back camera first), shows braun's previews, and names and keeps the
photos.

It is laid out as the Pixel's camera (`src/place.rs`), always dark, on black,
whatever the appearance: a camera is judged on its picture. The picture is as
wide as the phone. Over it are the flash (off, automatic, on), on a camera
that has one, and the timer while it is on. On it are the lenses facing that
way, by the main camera's zoom each shows: the way's own camera at 1x and 2x,
where 2x crops the middle of the frame in the preview, its metering and the
photo, and each other camera the device places against the main one in braun's
calibration, such as an ultrawide at .6. Under it are the last photo, with a
turning arc while photos develop, the shutter and the camera switch, which
opens the other way's own camera, and at the bottom the settings (flash,
timer, rule-of-thirds grid), photo or video, and the brightness.

The screen stays upright however the phone is held. steinerd says how
(`src/tilt.rs`), and the icons, numbers, settings and last photo turn to be
read, as on a Pixel. braun hears it too, so that photos come out upright.

A tap on the preview focuses there, on a camera that can focus.

Beside where it was tapped, a line with a sun on it offers the brightness:
a finger moved up or down anywhere on the preview changes it by up to two
stops, until the next tap or camera; the button at the bottom has a slider
for it. Two fingers zoom (`src/zoom.rs`), up to
8x, and change between the back cameras on the way.

The last photo opens in the app for photos, Gallery, which also deletes and
shares it. Its thumbnail is made on a thread of its own and cached in
`~/.cache/larks-camera/thumbnails` (`src/library.rs`).

While Larks suspends the window (minimized, or not in front), the camera is
closed, and it opens again when the window is shown.

## Photos

Photos are JPEGs at the sensor's full output in
`~/Pictures/Camera/IMG_<date>_<time>.jpg`. braun writes each into
`<name>.jpg.partial`, which the app renames once braun says it is whole.
The arc on the last photo turns while photos develop. Each has its date and
time, the phone and the exposure in it as EXIF, and never a place.

## Videos

Videos are MP4s in `~/Pictures/Camera/VID_<date>_<time>.mp4`: 16:9, 30 frames
a second, H.264 from the phone's encoder, 1080p, or 720p from a sensor
without the pixels for more. Going back, hiding the window or closing it ends
one, and a video keeps to the camera it began with. The flash is on or off for
as long as it lasts.

braun renders and encodes the picture into a pipe, and ffmpeg, run as a
program, puts it into the file with the sound of the microphone as AAC
(`src/film.rs`), levelled so that voices are heard and loud sounds do not
clip. A video's picture is as wide as the phone, so the shutter and what is
over the picture go on it. Both carry the clock's times, so a frame left out moves
nothing. A phone without a microphone records without sound. The file can be
played even if Camera is killed: ffmpeg ends it once braun closes the pipe.

## Raw frames for tuning

While `~/Pictures/Camera/raw` exists, every photo also keeps the raw frame
the preview showed when the shutter was pressed, as braun keeps it:
`<photo name>.raw`, packed RAW10 as the sensor sends it, and
`<photo name>.txt` with the sensor, size, stride, Bayer order, black level,
exposure, white balance gains, colour temperature and matrix. Remove the
folder to stop.

## Build

On the host, `cargo run --release` builds it; it opens a camera where braun
runs. For the Ace 3, cross-built against its sysroot in
`/mnt/development/larks-os/cross/sysroot`:

```sh
./build-aston.sh
```

Both write to `target/` at the larks-apps root. On the phone it runs as
`~/.local/bin/camera`, with `org.larks.Camera.desktop` in
`~/.local/share/applications` and its icon as the root README says, next
to braun.
