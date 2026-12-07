---- MODULE ReadShortcut ----
EXTENDS FiniteSets, Naturals
CONSTANTS Exclusive, ReclaimStale, FilterPortal, StopOnSecondPress
Instances == {1, 2}
VARIABLES owners, socket, reading, wrong
vars == <<owners, socket, reading, wrong>>

Init == /\ owners = {} /\ socket = "absent" /\ reading = FALSE /\ wrong = FALSE

Launch(i) == /\ i \notin owners
             /\ (~Exclusive \/ owners = {})
             /\ (ReclaimStale \/ socket # "stale")
             /\ owners' = owners \cup {i}
             /\ socket' = "live"
             /\ UNCHANGED <<reading, wrong>>

Exit(kind) == /\ owners # {}
              /\ owners' = {} /\ reading' = FALSE
              /\ socket' = kind
              /\ UNCHANGED wrong

Press(source) == /\ owners # {}
                 /\ (source # "socket" \/ socket = "live")
                 /\ (source # "other portal action" \/ ~FilterPortal)
                 /\ reading' = (~reading \/ ~StopOnSecondPress)
                 /\ wrong' = (source = "other portal action" \/ (reading /\ reading'))
                 /\ UNCHANGED <<owners, socket>>

Finish == /\ reading /\ reading' = FALSE
          /\ UNCHANGED <<owners, socket, wrong>>

Next == (\E i \in Instances : Launch(i))
        \/ Exit("stale") \/ Exit("absent") \/ Finish
        \/ (\E source \in {"socket", "read portal action", "other portal action"} : Press(source))

OneInstance == Cardinality(owners) <= 1
CanRestart == owners = {} => ENABLED (\E i \in Instances : Launch(i))
OnlyReadToggles == ~wrong
====
