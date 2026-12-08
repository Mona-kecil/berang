---- MODULE CarryOver ----
\* The first launch of the GPUI Mac app over the Swift app (docs/cross-platform-plan.md, M3). The two apps share one
\* defaults domain, and the Swift app saved a speed and when it last read a page. The GPUI app has its own settings file
\* and reading positions, which may already hold choices and newer readings from an earlier run.
\*
\* At launch the app takes what the Swift app saved, unless it did already. It writes two things: the settings
\* file, with a mark that the Swift app's settings were taken, and the reading positions. A crash can come between
\* the two writes, and the next launch takes the settings again.
\*
\* KeepGpuiChoices: a speed already saved in the GPUI app's settings file is not replaced by the Swift app's.
\* MergeByDate: a page keeps the later of the two readings.
\* MarkLast: the mark is written with the settings, after the positions, so a launch that crashed between the writes
\* takes everything again.
\* Check: java -cp tla2tools.jar tlc2.TLC -config CarryOver.cfg CarryOver.tla
EXTENDS Naturals, Sequences
CONSTANTS KeepGpuiChoices, MergeByDate, MarkLast

VARIABLES swiftSpeed, swiftReading, speed, reading, file, marker, up, phase, started, chosen
vars == <<swiftSpeed, swiftReading, speed, reading, file, marker, up, phase, started, chosen>>

\* The writes of an import, in order. `phase` counts the ones done.
Order == IF MarkLast THEN <<"positions", "settings">> ELSE <<"settings", "positions">>
Max(a, b) == IF a > b THEN a ELSE b

Init ==
    /\ swiftSpeed \in 1..2 /\ swiftReading \in 1..2
    /\ file \in BOOLEAN /\ speed \in IF file THEN 1..2 ELSE {1}
    /\ reading \in 0..3
    /\ marker = FALSE /\ up = FALSE /\ phase = 0
    /\ started = file /\ chosen = FALSE

\* A launch takes the Swift app's settings unless a launch already did.
Launch ==
    /\ ~up /\ up' = TRUE
    /\ phase' = IF marker THEN 2 ELSE 0
    /\ UNCHANGED <<swiftSpeed, swiftReading, speed, reading, file, marker, started, chosen>>

Write ==
    /\ up /\ phase < 2 /\ phase' = phase + 1
    /\ IF Order[phase + 1] = "settings"
       THEN /\ speed' = IF KeepGpuiChoices /\ file THEN speed ELSE swiftSpeed
            /\ file' = TRUE /\ marker' = TRUE /\ UNCHANGED reading
       ELSE /\ reading' = IF MergeByDate THEN Max(reading, swiftReading) ELSE swiftReading
            /\ UNCHANGED <<speed, file, marker>>
    /\ UNCHANGED <<swiftSpeed, swiftReading, up, started, chosen>>

Crash ==
    /\ up /\ up' = FALSE
    /\ UNCHANGED <<swiftSpeed, swiftReading, speed, reading, file, marker, phase, started, chosen>>

\* You choose a speed, once the app has taken what it will take.
YouChooseSpeed ==
    /\ up /\ phase = 2 /\ speed' \in 1..2 /\ file' = TRUE /\ chosen' = TRUE
    /\ UNCHANGED <<swiftSpeed, swiftReading, reading, marker, up, phase, started>>

\* You read a page, later than any reading before.
YouRead ==
    /\ up /\ phase = 2 /\ reading < 3 /\ reading' \in reading + 1..3
    /\ UNCHANGED <<swiftSpeed, swiftReading, speed, file, marker, up, phase, started, chosen>>

Next == Launch \/ Write \/ Crash \/ YouChooseSpeed \/ YouRead

\* A launch over a Swift app and no GPUI settings takes the Swift app's speed.
TakesSwiftSpeed == (marker /\ ~started /\ ~chosen) => speed = swiftSpeed
\* Once the mark is written, the positions were merged.
MarkedMeansMerged == marker => reading >= swiftReading
\* A reading is never replaced by an earlier one.
NeverLosesLaterReading == [][reading' >= reading]_vars
\* A speed changes only when you choose it, or the first time the app takes the Swift app's.
ChoicesStay == [][speed' # speed => YouChooseSpeed \/ ~file]_vars
====
