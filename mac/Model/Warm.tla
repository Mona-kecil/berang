---- MODULE Warm ----
\* How long the player keeps its voice loaded, Sources/Berang/Player.swift (`keepReady`). When the player goes idle
\* with a voice loaded, a timer starts for the time chosen in Settings; when it fires, the player lets the voice go,
\* and the next request loads it again. "Always" keeps the voice until Berang quits.
\*
\* The timer is a task that sleeps, so leaving idle cancels it too late if it has already woken and waits for the
\* main actor. When it runs, it checks that nothing has happened since it was armed.
\*
\* Safeguard constant (TRUE in Warm.cfg):
\* - Recheck = FALSE: the timer lets the voice go without checking, and breaks VoiceStaysWhileUsed or AlwaysKeeps.
\* Check: java -cp tla2tools.jar tlc2.TLC -config Warm.cfg -workers auto Warm.tla
EXTENDS Naturals
CONSTANTS Recheck, MaxGen

VARIABLES ui, loaded, keep, sampling, gen, timer, unloadedWhileAlways
vars == <<ui, loaded, keep, sampling, gen, timer, unloadedWhileAlways>>

\* `timer` is the request count it was armed at, or 0 when none is armed.
Init ==
    /\ ui = "idle" /\ loaded = FALSE /\ keep \in {"timed", "always"} /\ sampling = FALSE
    /\ gen = 1 /\ timer = 0 /\ unloadedWhileAlways = FALSE

Arm == IF loaded /\ keep = "timed" THEN gen ELSE 0

\* A request (read, read an area, a sample on choosing a voice) replaces what runs and loads the voice if needed.
YouRequest ==
    /\ gen' = gen + 1
    /\ ui' = IF loaded THEN "playing" ELSE "loading"
    /\ sampling' = FALSE
    /\ UNCHANGED <<loaded, keep, timer, unloadedWhileAlways>>

LoadFinishes ==
    /\ ui = "loading" /\ ui' = "playing" /\ loaded' = TRUE
    /\ UNCHANGED <<keep, sampling, gen, timer, unloadedWhileAlways>>

\* Choosing a voice with no recorded clip loads it, then speaks a sample while the player stays idle.
YouHearSample ==
    /\ ui = "idle" /\ loaded
    /\ gen' = gen + 1 /\ sampling' = TRUE
    /\ UNCHANGED <<ui, loaded, keep, timer, unloadedWhileAlways>>

SampleEnds ==
    /\ sampling /\ sampling' = FALSE /\ timer' = Arm
    /\ UNCHANGED <<ui, loaded, keep, gen, unloadedWhileAlways>>

\* The reading ends or you stop it: the player goes idle and arms the timer.
GoesIdle ==
    /\ ui \in {"loading", "playing"} /\ ui' = "idle"
    /\ timer' = IF loaded /\ keep = "timed" THEN gen ELSE 0
    /\ UNCHANGED <<loaded, keep, sampling, gen, unloadedWhileAlways>>

\* Settings: a new time restarts the timer from now; "Always" stops it.
YouChangeKeep ==
    /\ keep' \in {"timed", "always"} /\ keep' # keep /\ gen' = gen + 1
    /\ timer' = IF ui = "idle" /\ ~sampling /\ loaded /\ keep' = "timed" THEN gen + 1 ELSE timer
    /\ UNCHANGED <<ui, loaded, sampling, unloadedWhileAlways>>

TimerFires ==
    /\ timer # 0 /\ timer' = 0
    /\ IF ~Recheck \/ (timer = gen /\ ui = "idle" /\ ~sampling /\ keep = "timed")
       THEN /\ loaded' = FALSE
            /\ unloadedWhileAlways' = (unloadedWhileAlways \/ keep = "always")
       ELSE UNCHANGED <<loaded, unloadedWhileAlways>>
    /\ UNCHANGED <<ui, keep, sampling, gen>>

Next == YouRequest \/ LoadFinishes \/ YouHearSample \/ SampleEnds \/ GoesIdle \/ YouChangeKeep \/ TimerFires

Spec == Init /\ [][Next]_vars

Bound == gen <= MaxGen

\* What reads or speaks has its voice loaded.
VoiceStaysWhileUsed == (ui = "playing" \/ sampling) => loaded
\* "Always" never lets the voice go.
AlwaysKeeps == ~unloadedWhileAlways
====
