# Lessons

- A normal program gets no hotkey while an administrator window is in front: not from a hook, not from `RegisterHotKey`.
- Windows' answer to "is this key down?" leaves out keys that our own hook kept from it.
- Simulated input can't test administrator windows, because Windows blocks it there. Ask for a real key press.
- Someone is usually working on the PC during the tests. Announce tests that use the mouse, and suspect a moved mouse
  before a bug when a position is a few pixels off.
- winit resets extra window styles whenever it changes something about the window. Set them again every frame.
- A test setup that clicks "at the cursor" clicks on whatever the person at the PC is doing. Use a spot in the test window
  or keys such as F13.
- `rustup show` may not install the toolchain of `rust-toolchain.toml`. `rustup toolchain install` does.
- The newest minisign makes post-quantum keys. Check that the library that verifies them knows them.
