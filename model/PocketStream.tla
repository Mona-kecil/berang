---- MODULE PocketStream ----
EXTENDS Naturals, Sequences

CONSTANTS BoundQueue, DropOnCancel
VARIABLES utterance, next, pending, heard, stopped

Init ==
    /\ utterance = 1
    /\ next = 1
    /\ pending = <<>>
    /\ heard = <<>>
    /\ stopped = FALSE

Generate ==
    /\ ~stopped /\ next <= 3
    /\ ~BoundQueue \/ Len(pending) = 0
    /\ pending' = Append(pending, <<utterance, next>>)
    /\ next' = next + 1
    /\ UNCHANGED <<utterance, heard, stopped>>

Decode ==
    /\ ~stopped /\ Len(pending) > 0
    /\ heard' = Append(heard, Head(pending))
    /\ pending' = Tail(pending)
    /\ UNCHANGED <<utterance, next, stopped>>

Cancel ==
    /\ ~stopped
    /\ stopped' = TRUE
    /\ pending' = (IF DropOnCancel THEN <<>> ELSE pending)
    /\ UNCHANGED <<utterance, next, heard>>

Restart ==
    /\ stopped /\ utterance = 1
    /\ stopped' = FALSE
    /\ utterance' = 2
    /\ next' = 1 /\ heard' = <<>>
    /\ UNCHANGED pending

Next == Generate \/ Decode \/ Cancel \/ Restart
OneBatchWaiting == Len(pending) <= 1
CurrentAudio == \A i \in 1..Len(heard) : heard[i] = <<utterance, i>>
====
