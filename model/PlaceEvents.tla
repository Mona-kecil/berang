---- MODULE PlaceEvents ----
\* How the Linux highlight learns where the source window is. app/src/platform/linux/hyprland.rs and layer.rs.
\*
\* Berang keeps what Hyprland last said about the window and measures the word in the app against it. Hyprland
\* announces most moves on its event socket, and the cache is refreshed when one arrives. Dragging a floating
\* window announces nothing. The app still reports the window's frame at each measurement, so a frame that
\* disagrees with the cache means the cache is out of date. Berang then asks Hyprland once and measures again.
\* It never asks on a timer.
\*
\* With CheckFrame = FALSE the highlight is drawn from the cache alone, and TLC finds it drawn on the old window
\* position. With AskWhenStale = FALSE a disagreeing frame hides the word for good after a silent move. With
\* EventsOnly = FALSE Berang also asks Hyprland on a timer, which is what froze a desktop.
\* Check: java -cp tla2tools.jar tlc2.TLC -config PlaceEvents.cfg PlaceEvents.tla
CONSTANTS CheckFrame, AskWhenStale, EventsOnly

VARIABLES win, cache, event, due, mark, why

vars == <<win, cache, event, due, mark, why>>

\* win: where the window is. cache: where Hyprland last said it was. event: an announcement is on its way.
\* due: a measurement is waiting. mark: where the highlight is drawn. why: what last made Berang ask Hyprland.
Spots == {0, 1}
None == 2

Init ==
    /\ win = 0 /\ cache = 0 /\ event = FALSE /\ due = TRUE /\ mark = None /\ why = "start"

\* The window moves. Hyprland announces it unless a floating window is being dragged.
Move(announced) ==
    /\ win' = (IF win = 0 THEN 1 ELSE 0) /\ event' = (event \/ announced) /\ due' = TRUE
    /\ UNCHANGED <<cache, mark, why>>

Announce ==
    /\ event /\ cache' = win /\ event' = FALSE /\ due' = TRUE /\ why' = "event"
    /\ UNCHANGED <<win, mark>>

Stale == CheckFrame /\ win # cache

Draw ==
    /\ due /\ ~Stale /\ mark' = cache /\ due' = FALSE
    /\ UNCHANGED <<win, cache, event, why>>

Refresh ==
    /\ due /\ Stale /\ AskWhenStale /\ cache' = win /\ mark' = None /\ why' = "stale"
    /\ UNCHANGED <<win, event, due>>

GiveUp ==
    /\ due /\ Stale /\ ~AskWhenStale /\ mark' = None /\ due' = FALSE
    /\ UNCHANGED <<win, cache, event, why>>

Poll ==
    /\ ~EventsOnly /\ cache' = win /\ due' = TRUE /\ why' = "timer"
    /\ UNCHANGED <<win, event, mark>>

Next == Move(TRUE) \/ Move(FALSE) \/ Announce \/ Draw \/ Refresh \/ GiveUp \/ Poll

Spec == Init /\ [][Next]_vars

\* A drawn highlight is on the window, unless a measurement is already due.
MarkOnWindow == (mark # None /\ ~due) => mark = win
\* When nothing is waiting, the word is shown.
NoLostMark == (~due /\ ~event) => mark # None
\* Hyprland is asked because something changed, never because time passed.
NoPolling == why # "timer"
====
