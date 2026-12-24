# Status

Stage 1, the simple window, is built and waits for a try-out: [plan](plans/2026-12-25-stage-1.md) on branch `stage-1`.
Design: [Clickwork](plans/2026-12-24-design.md).

- [x] 1. Project and model
- [x] 2. Engine
- [x] 3. Sending input
- [x] 4. Hotkey and listening
- [x] 5. Runner and safe stopping
- [x] 6. Saved state
- [x] 7. The window
- [x] 8. Administrator apps and finish

## Review of stage 1

An independent review found seven serious problems. They are fixed, and most have a test that failed first.
The hotkey turned out not to work while an administrator window is in front, so runs pause there.

Known and left for later:

- If a run is cut off by an administrator window while it holds Ctrl or another key, that key stays down in Windows
  until another window is in front. Windows offers no way around it.
- Starting Clickwork again while the open copy runs as administrator does nothing visible.
- A crash between the two last steps of a save loads the settings from one save earlier.
- A settings file that is locked by another program at the start counts as damaged.
- A countdown above 60 s counts as 60, and text in that field as no countdown, without a message.
- Pressing a mouse button yourself during Clickwork's own short press of it ends your press.
- Disconnecting Remote Desktop doesn't stop a run, but pauses it.
- AltGr combinations are sent as Alt.
- Screen readers don't hear the line under Start, nor which key is being pressed during a run.
- The rate beside "Every 1 ms" says 1,000 per second. About 750 is what Windows manages.
- No log file yet.
- Not tried: several screens, locking and sleep on a real PC, a run of more than a minute.
