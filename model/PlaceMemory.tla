---- MODULE PlaceMemory ----
\* Extends Place's Mac rules with a record of user drops for every display. The
\* compositor-owned PlaceLayer and PlaceManaged policies can still choose an output.
CONSTANTS SaveOnlyOnDrag, RestoreOnConnect, KeepOtherSpots

Screens == {"laptop", "external"}
Spots == {"left", "right"}
None == "none"
Default == <<"laptop", "right">>

VARIABLES connected, shown, preferred, saved, chosen, at

Position(on, wanted, spots) ==
    IF wanted \in on THEN <<wanted, spots[wanted]>> ELSE Default

Init ==
    /\ connected \in {{"laptop"}, Screens}
    /\ shown = FALSE /\ preferred = None /\ at = Default
    /\ saved = [screen \in Screens |-> None] /\ chosen = saved

Show ==
    /\ ~shown /\ shown' = TRUE /\ at' = Position(connected, preferred, saved)
    /\ UNCHANGED <<connected, preferred, saved, chosen>>

Hide ==
    /\ shown /\ shown' = FALSE
    /\ UNCHANGED <<connected, preferred, saved, chosen, at>>

Drag ==
    /\ shown
    /\ \E display \in connected, spot \in Spots :
        /\ preferred' = display /\ at' = <<display, spot>>
        /\ chosen' = [chosen EXCEPT ![display] = spot]
        /\ saved' = IF KeepOtherSpots THEN [saved EXCEPT ![display] = spot]
                     ELSE [screen \in Screens |-> IF screen = display THEN spot ELSE None]
    /\ UNCHANGED <<connected, shown>>

Unplug ==
    /\ "external" \in connected /\ connected' = {"laptop"}
    /\ at' = IF shown THEN Position(connected', preferred, saved) ELSE at
    /\ preferred' = IF SaveOnlyOnDrag \/ ~shown THEN preferred ELSE at'[1]
    /\ saved' = IF SaveOnlyOnDrag \/ ~shown THEN saved ELSE [saved EXCEPT ![at'[1]] = at'[2]]
    /\ UNCHANGED <<shown, chosen>>

Plug ==
    /\ "external" \notin connected /\ connected' = Screens
    /\ at' = IF RestoreOnConnect /\ shown THEN Position(connected', preferred, saved) ELSE at
    /\ UNCHANGED <<shown, preferred, saved, chosen>>

Next == Show \/ Hide \/ Drag \/ Unplug \/ Plug

OnAScreen == shown => at[1] \in connected
SavedIsYours == \A screen \in Screens : saved[screen] \in {None, chosen[screen]}
KeepsOtherSpots == \A screen \in Screens : chosen[screen] # None => saved[screen] # None
AtYourSpot == shown /\ preferred \in connected => at = <<preferred, chosen[preferred]>>
====
