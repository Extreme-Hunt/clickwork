# Clickwork

Clicks the mouse and presses keys for you. One small window for both, written in Rust.

<img src="docs/images/one-step.png" width="440" alt="The window with one step: click the left button every 100 ms, until F6 is pressed">

With more steps, the window becomes a list. The lines show when each step happens in a round.

<img src="docs/images/steps.png" width="864" alt="The window with a list: a click, a wait, a group that repeats and a held key, with two more steps at the same time">

During a run there is only a small panel.

<img src="docs/images/panel.png" width="480" alt="The panel during a run: step 6 holds E in round 12, with buttons to pause and stop">

- Any mouse button, also the ones at the side (single, double, triple), or any key or combination.
- Again and again, at an interval in milliseconds, or held down.
- Where the cursor is, or at a fixed spot that you click or type. The cursor goes back afterwards.
- Stops with F6, after a number of times, or after a time.
- *Add step* turns the window into a list: clicks, keys, waits and groups that repeat, one after the other, in rounds.
- Steps can also run at the same time as the others, from the start, from each round, or from a trigger: a key or mouse
  button that you or another step presses or releases, or the start or end of a step.
- A small panel shows the run and never takes the keyboard from your game. *Try one round* shows it in the list instead.
- Undo with Ctrl+Z, redo with Ctrl+Y. In the list, the × or Delete removes a step, and Alt with an arrow key moves it.
- Keep setups under a name, and share them as files. Drop such a file on the window to import it.
- Updates itself, after asking.

For Windows 10 and 11. Download `clickwork.exe` from the [newest release](https://github.com/Extreme-Hunt/clickwork/releases/latest) and start it; there is nothing to install. Windows may say that it doesn't know the publisher, because a certificate for that costs money every year.

## Good to know

- **F6** starts and stops in any app, and other apps don't receive it. It starts the setup that is open, also when the window is minimized. If that can't run, you hear a sound and the window says why. Choose another key at the bottom of the window.
- **The Pause key** pauses and continues a run, like the button in the panel.
- Clickwork releases every key and button when it stops, also when Windows locks or goes to sleep. If it is killed while it holds something, it releases that at the next start.
- It never clicks or types in its own window, and never releases a key that you are holding. If you hold the same key or button yourself, it waits until you let go. The exception is a step that is triggered by the key or button it presses, such as fast clicks while you hold the left button.
- A key that two steps hold is released when neither needs it. Clicks at a fixed spot wait for each other.
- **Programs that run as administrator** ignore input from normal programs, and F6 doesn't work while one is in front. Clickwork then pauses and offers to restart as administrator.
- **Speed:** 1 ms is the shortest interval. Windows itself needs about half a millisecond for each press and release, so expect roughly 700 to 900 per second at most. Intervals of 1 and 2 ms keep up to half a processor core busy.
- Programs can see that the input comes from software. Clickwork doesn't hide that. Many online games forbid it.
- **Setups:** Clickwork always opens with what you had, saved or not. Changes that you didn't save wait until you open that setup again. An imported setup never starts by itself.
- **Settings** and setups are in `%APPDATA%\Clickwork`. Put an empty file called `portable` (or `portable.txt`) beside the exe to keep them there instead.
- **Updates:** once a day at most, when it starts, Clickwork asks GitHub which version is the newest. That request says nothing about you or your setups. Turn it off under *More*. An update is only used if its signature is good, and the old version comes back if the new one doesn't start. Should the power fail at just the wrong moment, the old version is beside it as `clickwork.before-update.exe`. Clickwork uses no network for anything else.
- **As administrator**, Clickwork can type into programs that other programs can't reach. Its settings are an ordinary file, so a harmful program on your PC could change what F6 does there. Only run it that way while you need it.
- **Log:** `clickwork.log`, beside the settings, has errors, when runs started and stopped, and why they waited, but no keys, texts or places.

## Something wrong?

Open an [issue](https://github.com/Extreme-Hunt/clickwork/issues) and say what you did, what happened and what you expected. *More*, *Open the log* shows what Clickwork wrote down; read it before you add it. For a security problem, use [Report a vulnerability](https://github.com/Extreme-Hunt/clickwork/security/advisories/new), which only the owner can read.

## Build

Needs Rust with the GNU toolchain and MinGW-w64 in the `PATH`.

```
cargo test                                                       tests that leave your mouse alone
cargo test --test real_input -- --ignored --test-threads=1       tests that click and type for 25 seconds; keep your hands off
bash scripts/release.sh                                          makes dist/clickwork.exe
```

To run a second copy with its own settings, set `CLICKWORK_DIR` to an empty folder.

## Release

Put the version in `Cargo.toml` and what is new in `CHANGELOG.md`, and push a tag such as `v0.1.0`. GitHub builds, signs and publishes it. `scripts/make-key.sh` made the signing key, which is only in the `release` environment on GitHub and with the owner.

## License

[MIT](LICENSE). Each release has a `licenses.txt` with the licenses of everything inside. The font is [Barlow](https://github.com/jpt/barlow), under the [SIL Open Font License](assets/fonts/OFL.txt).
