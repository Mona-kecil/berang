---- MODULE Audio ----
EXTENDS Naturals, Sequences
CONSTANTS Limit, KeepPaused, CancelSend, ReplayUnheard, KeepVoiceTime
VARIABLES sent, rendered, heard, paused, generation, sender, waiting, pending, rate, bad
vars == <<sent, rendered, heard, paused, generation, sender, waiting, pending, rate, bad>>

Init ==
    /\ sent = 0 /\ rendered = 0 /\ heard = 0
    /\ paused = FALSE /\ generation = 0 /\ sender = 0 /\ waiting = FALSE
    /\ pending = <<>> /\ rate = 1 /\ bad = FALSE

BeginSend ==
    /\ ~waiting /\ waiting' = TRUE /\ sender' = generation
    /\ UNCHANGED <<sent, rendered, heard, paused, generation, pending, rate, bad>>

Send ==
    /\ waiting /\ sent < Limit /\ sent - heard < 2
    /\ (sender = generation \/ ~CancelSend)
    /\ sent' = sent + 1 /\ waiting' = FALSE /\ bad' = (bad \/ sender # generation)
    /\ UNCHANGED <<rendered, heard, paused, generation, sender, pending, rate>>

Cancel ==
    /\ waiting /\ sender # generation /\ waiting' = FALSE
    /\ UNCHANGED <<sent, rendered, heard, paused, generation, sender, pending, rate, bad>>

Toggle ==
    /\ paused' = ~paused
    /\ UNCHANGED <<sent, rendered, heard, generation, sender, waiting, pending, rate, bad>>

Speed ==
    /\ rate' = 3 - rate
    /\ UNCHANGED <<sent, rendered, heard, paused, generation, sender, waiting, pending, bad>>

Min(a, b) == IF a < b THEN a ELSE b

Render ==
    /\ (~paused \/ ~KeepPaused) /\ rendered < sent
    /\ rendered' = Min(sent, rendered + rate)
    /\ pending' = Append(pending, rendered' - rendered)
    /\ bad' = (bad \/ paused)
    /\ UNCHANGED <<sent, heard, paused, generation, sender, waiting, rate>>

Speaker ==
    /\ Len(pending) > 0
    /\ heard' = heard + (IF KeepVoiceTime THEN Head(pending) ELSE rate)
    /\ pending' = Tail(pending)
    /\ UNCHANGED <<sent, rendered, paused, generation, sender, waiting, rate, bad>>

ReplaceDevice ==
    /\ rendered' = (IF ReplayUnheard THEN heard ELSE rendered) /\ pending' = <<>>
    /\ UNCHANGED <<sent, heard, paused, generation, sender, waiting, rate, bad>>

Stop ==
    /\ generation = 0 /\ generation' = 1
    /\ sent' = 0 /\ rendered' = 0 /\ heard' = 0 /\ pending' = <<>> /\ paused' = FALSE
    /\ UNCHANGED <<sender, waiting, rate, bad>>

Next == BeginSend \/ Send \/ Cancel \/ Toggle \/ Speed \/ Render \/ Speaker \/ ReplaceDevice \/ Stop
Spec == Init /\ [][Next]_vars

RECURSIVE VoiceSamples(_)
VoiceSamples(s) == IF Len(s) = 0 THEN 0 ELSE Head(s) + VoiceSamples(Tail(s))
AudioMatchesClock == heard + VoiceSamples(pending) = rendered /\ rendered <= sent
CurrentUnpausedPlayback == ~bad
====
