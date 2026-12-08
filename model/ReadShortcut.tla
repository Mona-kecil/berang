---- MODULE ReadShortcut ----
EXTENDS FiniteSets, Naturals
CONSTANTS Exclusive, ReclaimStale, FilterPortal, StopOnSecondPress, KeepReadingOnOpen
Instances == {1, 2}
VARIABLES owners, socket, reading, window, wrong
vars == <<owners, socket, reading, window, wrong>>

Init == /\ owners = {} /\ socket = "absent" /\ reading = FALSE /\ window = FALSE /\ wrong = FALSE

Launch(i) == /\ i \notin owners
             /\ (~Exclusive \/ owners = {})
             /\ (ReclaimStale \/ socket # "stale")
             /\ owners' = owners \cup {i}
             /\ socket' = "live"
             /\ UNCHANGED <<reading, window, wrong>>

Exit(kind) == /\ owners # {}
              /\ owners' = {} /\ reading' = FALSE /\ window' = FALSE
              /\ socket' = kind
              /\ UNCHANGED wrong

Press(source) == /\ owners # {}
                 /\ (source # "socket" \/ socket = "live")
                 /\ (source # "other portal action" \/ ~FilterPortal)
                 /\ reading' = (~reading \/ ~StopOnSecondPress)
                 /\ wrong' = (source = "other portal action" \/ (reading /\ reading'))
                 /\ UNCHANGED <<owners, socket, window>>

\* A second launch with no other flags sends the open request to the socket and exits.
Open == /\ owners # {} /\ socket = "live"
        /\ window' = TRUE
        /\ reading' = (IF KeepReadingOnOpen THEN reading ELSE ~reading)
        /\ wrong' = (wrong \/ reading' # reading)
        /\ UNCHANGED <<owners, socket>>

Finish == /\ reading /\ reading' = FALSE
          /\ UNCHANGED <<owners, socket, window, wrong>>

Next == (\E i \in Instances : Launch(i))
        \/ Exit("stale") \/ Exit("absent") \/ Finish \/ Open
        \/ (\E source \in {"socket", "read portal action", "other portal action"} : Press(source))

OneInstance == Cardinality(owners) <= 1
CanRestart == owners = {} => ENABLED (\E i \in Instances : Launch(i))
OnlyReadToggles == ~wrong
WindowNeedsApp == window => owners # {}
====
