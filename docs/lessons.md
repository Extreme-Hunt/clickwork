# Lessons

- A normal program gets no hotkey while an administrator window is in front: not from a hook, not from `RegisterHotKey`.
- Windows' answer to "is this key down?" leaves out keys that our own hook kept from it.
- Simulated input can't test administrator windows, because Windows blocks it there. Ask for a real key press.
- Someone is usually working on the PC during the tests. Announce tests that use the mouse, and suspect a moved mouse
  before a bug when a position is a few pixels off.
- winit resets extra window styles whenever it changes something about the window. Set them again every frame.
- A test setup that clicks "at the cursor" clicks on whatever the person at the PC is doing. Use a spot in the test window
  or keys such as F13.
- `rustup show` may not install the toolchain of `rust-toolchain.toml`. `rustup toolchain install` does,
  but on a PC without it only with the name after it, if that name has the system in it.
- The newest minisign makes post-quantum keys. Check that the library that verifies them knows them.
- Windows keeps "is this key down?" under the keyboard layout of the app in front. A thread keeps the layout it began with, so
  a test needs a thread that is older than the switch.
- Code that catches panics also catches the assertions of a test inside it. Check afterwards that nothing crashed.
- After writing a test, take the fix out and see it fail. Two new tests here passed without the fix.
- A longer message can make the window wider than it is. The width tests have to show every message.
- Windows skips a program's own keyboard and mouse hooks while its window is in front and it has asked for raw input, which
  winit does. Test keys with our own window in front as well.
- A check for "it grows" says nothing about a window that opens at the right size in the wrong place.
- Tests with real input fail when someone types. Wait until the PC has been quiet for a while (`GetLastInputInfo`).
- Look at the window at the height of a laptop, with many steps, and with the longest messages. A window that fits its content
  hides that the content doesn't fit the screen.
- In a chain of commands, `a && b; c` runs c even if the check a says no. Scripts that send input wait for a quiet PC themselves.
- High-resolution timers of Windows go off every half a millisecond, and always late: a wait of 1 ms takes 1.5. Measure the
  intervals between the shortest and the usual one as well, because the shortest was fine and 2 ms wasn't.
