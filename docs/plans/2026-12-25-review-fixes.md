# Fixes after the full review

A review of all of `main` found nothing critical, six important points and a list of smaller ones. The owner asked for
the full round. Branch: `review-fixes`. Nothing is published.

## Decisions

1. **Runs without Windows.** `platform::System` is everything a run needs from an operating system: sending raw input,
   what is down, what is in the way, and waiting. `Sender` moves to `src/sender.rs` and knows nothing about Windows. Tests
   use a system of their own with a clock that jumps, so that they need neither time nor the mouse.
2. **A hold is only "lost" after it was seen down.** Then a key whose state Windows reports differently (another
   keyboard layout, a tool that remaps keys) is held quietly instead of being pressed again and again. The state is asked
   for in the layout of the window in front.
3. **Refused presses** are taken back from the count, and tried again after a short wait.
4. **What a crash left down** goes into the sender as if this run had pressed it, so it is released as soon as Windows
   allows it.
5. **The window** stays inside the part of the screen that the taskbar leaves free (`src/place.rs`, tested without a screen).
6. **Saving** is tried again for about a second, and once more on closing.
7. **Choosing a key** ends by itself after 10 seconds. Esc can't cancel it, because Esc is a key to choose too.
8. **The Pause key** pauses and continues a run, because the panel never takes the keyboard.
9. **Side buttons** become choices for clicks too, which makes "any mouse button" true.
10. **Names in other scripts** use the fonts of Windows, read only when such a name is there.

## Order

- [x] System, sender, runner and engine, with tests
- [x] Listener, log, layouts, integrity levels, restart as administrator
- [x] Settings: saving, `portable.txt`, settings of a newer version
- [x] Window: place, messages, choices, spot fields, undo, names, fonts
- [x] Tests for what the review could break unnoticed
- [x] README, CHANGELOG, real-input tests, pictures
- [ ] An independent review
