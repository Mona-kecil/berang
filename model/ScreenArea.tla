---- MODULE ScreenArea ----
EXTENDS Naturals

CONSTANTS RequireSelection, RequireCurrent
VARIABLES request, live, pending, selected, speaking
vars == <<request, live, pending, selected, speaking>>

Init == /\ request = 0 /\ live = FALSE
        /\ pending = {} /\ selected = {} /\ speaking = 0

Open == /\ request < 2
        /\ request' = request + 1 /\ live' = TRUE
        /\ pending' = pending \cup {request'} /\ speaking' = 0
        /\ UNCHANGED selected

Stop == /\ live /\ live' = FALSE /\ speaking' = 0
        /\ UNCHANGED <<request, pending, selected>>

Select(id) == /\ id \in pending \ selected
              /\ selected' = selected \cup {id}
              /\ UNCHANGED <<request, live, pending, speaking>>

Reply(id) == /\ id \in pending
             /\ pending' = pending \ {id}
             /\ speaking' = (IF (id \in selected \/ ~RequireSelection)
                                 /\ ((live /\ id = request) \/ ~RequireCurrent)
                              THEN id ELSE speaking)
             /\ UNCHANGED <<request, live, selected>>

Next == Open \/ Stop \/ \E id \in 1..2: Select(id) \/ Reply(id)

PickedBeforeSpeaking == speaking # 0 => speaking \in selected
OnlyCurrentSpeaks == speaking # 0 => live /\ speaking = request
====
