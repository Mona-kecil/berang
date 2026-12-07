---- MODULE ReadApp ----
EXTENDS Naturals
CONSTANTS SnapshotTarget, RespectCancel
VARIABLES front, target, pending, cancelled, spoken, wrong
vars == <<front, target, pending, cancelled, spoken, wrong>>

Init == /\ front = "article" /\ target = "none" /\ pending = FALSE
        /\ cancelled = FALSE /\ spoken = FALSE /\ wrong = FALSE

Switch == /\ front' \in {"article", "editor"}
          /\ UNCHANGED <<target, pending, cancelled, spoken, wrong>>

Read == /\ ~pending /\ ~spoken
        /\ target' = front /\ pending' = TRUE /\ cancelled' = FALSE
        /\ UNCHANGED <<front, spoken, wrong>>

Close == /\ pending /\ cancelled' = TRUE
         /\ UNCHANGED <<front, target, pending, spoken, wrong>>

Complete == /\ pending
            /\ pending' = FALSE
            /\ spoken' = ~(RespectCancel /\ cancelled)
            /\ wrong' = (~(RespectCancel /\ cancelled)) /\
                         ((IF SnapshotTarget THEN target ELSE front) # target \/ cancelled)
            /\ UNCHANGED <<front, target, cancelled>>

Next == Switch \/ Read \/ Close \/ Complete
SafeRead == ~wrong
====
