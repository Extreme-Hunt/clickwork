# Lessons

- A normal program gets no hotkey while an administrator window is in front: not from a hook, not from `RegisterHotKey`.
- Windows' answer to "is this key down?" leaves out keys that our own hook kept from it.
- Simulated input can't test administrator windows, because Windows blocks it there. Ask for a real key press.
- Someone is usually working on the PC during the tests. Announce tests that use the mouse, and suspect a moved mouse
  before a bug when a position is a few pixels off.
