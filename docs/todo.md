# Status

The interface is reviewed, changed and merged: [plan](plans/2026-12-25-ui-review.md).
The tests with real input after it found that an interval of 2 ms gave 375 presses per second. Now it gives 498.
Fixes after a review of everything are done and merged: [plan](plans/2026-12-25-review-fixes.md).
Stage 3, setups, updates and the first release, is built and merged, but not published: [plan](plans/2026-12-25-stage-3.md). Publishing waits for the owner.
Stage 2, steps, is done: [plan](plans/2026-12-25-stage-2.md).
Stage 1, the simple window, is done: [plan](plans/2026-12-25-stage-1.md).
Design: [Clickwork](plans/2026-12-24-design.md).

## Review of stage 1

An independent review found seven serious problems. They are fixed, and most have a test that failed first.
The hotkey turned out not to work while an administrator window is in front, so runs pause there.

Known and left for later:

- If a run is cut off by an administrator window while it holds Ctrl or another key, that key stays down in Windows
  until another window is in front. Windows offers no way around it.
- Starting Clickwork again while the open copy runs as administrator does nothing visible.
- A crash between the two last steps of a save loads the settings from one save earlier.
- A settings file that is locked by another program at the start counts as damaged.
- Text in the field for the countdown counts as no countdown, without a message.
- Pressing a mouse button yourself during Clickwork's own short press of it ends your press.
- Disconnecting Remote Desktop doesn't stop a run, but pauses it.
- AltGr combinations are sent as Alt.
- Screen readers don't hear the line under Start, nor which key is being pressed during a run.
- The rate beside "Every 1 ms" says 1,000 per second. About 850 is what Windows manages.
- Not tried: several screens, locking and sleep on a real PC, a run of more than a minute.

## Review of stage 2

An independent review found six important problems and nine smaller ones. All important ones and most others are fixed.
Six of the fixes have a test that failed first. Two are only partly tested, because they need an administrator window:
sending a refused release again, and noticing that the user let go of a trigger key there.

Known and left for later:

- With screens of different scaling, the window or panel can come back in another place.
- A trigger key that is released in an administrator window is only noticed when that window made the run pause.
- A step in order that is added to a hold: the hold then lasts 1 s, which has to be changed by hand.
- Not tried: the panel over full-screen games, mouse triggers with swapped buttons, a screen reader.

## Review of stage 3

An independent review found four important problems and eight smaller ones, and no way to install an update without the
signing key. They are fixed, except for what is listed here. Five updates with real copies of Clickwork were tried on this
PC: a good one, a wrong signature, an old version passed off as new, a download that was cut off, and a version that
doesn't start.

Known and left for later:

- If the power fails exactly between two steps of an update, there is no `clickwork.exe`, but `clickwork.before-update.exe`.
- On a connection that stalls, cancelling a download takes up to 30 s.
- Not tried: a really full disk, a virus scanner that holds on to the new exe, the GitHub workflows.

## Review of everything

Two independent reviews of all of `main` found nothing critical, six important points and a list of smaller ones. Fixed, except
for what is listed here. The suspicion about keyboard layouts was right: Windows keeps the state of a key under the layout
of the app in front, and a hold was pressed again and again there.

A third review, of these fixes, found two more important points, both fixed. Trying the real app then showed that Windows
skipped our keyboard hook while Clickwork itself was in front, and that a window could still open behind the taskbar.

Known and left for later:

- `main.rs` still does a lot: starting, following the updater, the panel and importing.
- Text is spread over the modules, which only matters for a translation.
- Names in Arabic and Hebrew have their letters, but egui may not join and order them as it should.
- A protected program that says nothing about its rights counts as an administrator program, so a run pauses there. Not if
  Clickwork is administrator itself: then a press may be ignored without a message.
- As administrator, Clickwork trusts a settings file that other programs can change. The README says so.
- Not tried: a PC without OpenGL 2, the password of another administrator, a hook that Windows really dropped.
