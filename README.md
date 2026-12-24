# Clickwork

Clicks the mouse and presses keys for you. One small window for both, written in Rust.

- Any mouse button (single, double, triple), or any key or combination.
- Again and again, at an interval in milliseconds, or held down.
- Where the cursor is, or at a fixed spot. The cursor goes back afterwards.
- Stops with F6, after a number of times, or after a time.

Work in progress: for Windows 10 and 11 for now, and there is no download yet.

## Good to know

- **F6** starts and stops in any app, and other apps don't receive it. Choose another key at the bottom of the window.
- Clickwork releases every key and button when it stops, also when Windows locks or goes to sleep. If it is killed while it holds something, it releases that at the next start.
- It never clicks or types in its own window, and never releases a key that you are holding. If you hold the same key or button yourself, it waits until you let go.
- **Programs that run as administrator** ignore input from normal programs, and F6 doesn't work while one is in front. Clickwork then pauses and offers to restart as administrator.
- **Speed:** 1 ms is the shortest interval. Windows itself needs about half a millisecond for each press and release, so expect roughly 700 to 900 per second at most.
- Programs can see that the input comes from software. Clickwork doesn't hide that. Many online games forbid it.
- **Settings** are in `%APPDATA%\Clickwork`. Put an empty file called `portable` beside the exe to keep them there instead.
- It uses no network and keeps no log.

## Build

Needs Rust with the GNU toolchain and MinGW-w64 in the `PATH`.

```
cargo test                                                       tests that leave your mouse alone
cargo test --test real_input -- --ignored --test-threads=1       tests that click and type for 15 seconds
bash scripts/release.sh                                          makes dist/clickwork.exe
```

To run a second copy with its own settings, set `CLICKWORK_DIR` to an empty folder.

The font is [Barlow](https://github.com/jpt/barlow), under the [SIL Open Font License](assets/fonts/OFL.txt).
