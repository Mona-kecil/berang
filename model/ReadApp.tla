---- MODULE ReadApp ----
EXTENDS Naturals
CONSTANTS SnapshotTarget, RespectCancel, CaptureBeforeMenu
VARIABLES front, menuFrom, captured, target, jobTarget, pending, cancelled, spoken, wrong
vars == <<front, menuFrom, captured, target, jobTarget, pending, cancelled, spoken, wrong>>

Init == /\ front = "article" /\ target = "none" /\ pending = FALSE
        /\ menuFrom = "none" /\ captured = "none" /\ jobTarget = "none"
        /\ cancelled = FALSE /\ spoken = FALSE /\ wrong = FALSE

Switch == /\ menuFrom = "none" /\ front' \in {"article", "editor"}
          /\ UNCHANGED <<menuFrom, captured, target, jobTarget, pending, cancelled, spoken, wrong>>

OpenMenu == /\ menuFrom = "none"
            /\ menuFrom' = front
            /\ front' = "tray"
            /\ captured' = (IF CaptureBeforeMenu THEN front ELSE front')
            /\ UNCHANGED <<target, jobTarget, pending, cancelled, spoken, wrong>>

DismissMenu == /\ menuFrom # "none"
               /\ front' = menuFrom /\ menuFrom' = "none"
               /\ UNCHANGED <<captured, target, jobTarget, pending, cancelled, spoken, wrong>>

Read == /\ ~pending /\ ~spoken
        /\ pending' = TRUE /\ cancelled' = FALSE
        /\ IF menuFrom = "none"
           THEN /\ target' = front /\ jobTarget' = front
                /\ UNCHANGED <<front, menuFrom>>
           ELSE /\ target' = menuFrom /\ jobTarget' = captured
                /\ front' = menuFrom /\ menuFrom' = "none"
        /\ UNCHANGED <<captured, spoken, wrong>>

Close == /\ pending /\ cancelled' = TRUE
         /\ UNCHANGED <<front, menuFrom, captured, target, jobTarget, pending, spoken, wrong>>

Complete == /\ pending
            /\ pending' = FALSE
            /\ spoken' = ~(RespectCancel /\ cancelled)
            /\ wrong' = (~(RespectCancel /\ cancelled)) /\
                         ((IF SnapshotTarget THEN jobTarget ELSE front) # target \/ cancelled)
            /\ UNCHANGED <<front, menuFrom, captured, target, jobTarget, cancelled>>

Next == Switch \/ OpenMenu \/ DismissMenu \/ Read \/ Close \/ Complete
SafeRead == ~wrong
====
