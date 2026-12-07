---- MODULE MainWindow ----
EXTENDS Naturals

CONSTANTS OneWindow, StopOnLeave, TagCapture
VARIABLES opening, windows, page, preview, requested, captured, wrongTarget
vars == <<opening, windows, page, preview, requested, captured, wrongTarget>>

Init == /\ opening = 0 /\ windows = 0 /\ page = "Home"
        /\ preview = FALSE /\ requested = 0 /\ captured = 0 /\ wrongTarget = FALSE

Show == /\ opening < 2 /\ windows < 2
        /\ (~OneWindow \/ (opening = 0 /\ windows = 0))
        /\ opening' = opening + 1
        /\ UNCHANGED <<windows, page, preview, requested, captured, wrongTarget>>

Opened == /\ opening > 0 /\ windows < 2
          /\ opening' = opening - 1 /\ windows' = windows + 1
          /\ UNCHANGED <<page, preview, requested, captured, wrongTarget>>

Close == /\ windows > 0 /\ windows' = windows - 1
         /\ page' = "Home" /\ preview' = (~StopOnLeave /\ preview)
         /\ UNCHANGED <<opening, requested, captured, wrongTarget>>

Navigate == /\ windows > 0 /\ page' \in {"Home", "Voices", "Settings"}
            /\ page' # page
            /\ preview' = (~StopOnLeave /\ preview)
            /\ UNCHANGED <<opening, windows, requested, captured, wrongTarget>>

Hear == /\ windows > 0 /\ page = "Voices" /\ preview' = TRUE
        /\ UNCHANGED <<opening, windows, page, requested, captured, wrongTarget>>

Read == /\ requested < 2 /\ requested' = requested + 1
        /\ UNCHANGED <<opening, windows, page, preview, captured, wrongTarget>>

Capture == /\ captured < requested
           /\ captured' = captured + 1
           /\ wrongTarget' = (wrongTarget \/ (~TagCapture /\ captured' # requested))
           /\ UNCHANGED <<opening, windows, page, preview, requested>>

Next == Show \/ Opened \/ Close \/ Navigate \/ Hear \/ Read \/ Capture

SingleWindow == opening + windows <= 1
PreviewInVoices == preview => (windows > 0 /\ page = "Voices")
ReadOriginalTarget == ~wrongTarget
====
