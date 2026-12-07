---- MODULE PlayerTips ----
EXTENDS Naturals
\* A new reading owns its own timer. Learning a control or dismissing the tip
\* retires it, and each tip is shown at most three times.
CONSTANTS OwnTimer, HonorLearned, CapShowings
Tips == {"file", "speed"}
None == "none"

VARIABLES reading, file, tip, pending, timer, expected, learned, shown

Eligible(t, isFile) ==
    /\ (isFile \/ t # "file")
    /\ (~HonorLearned \/ t \notin learned)
    /\ (~CapShowings \/ shown[t] < 3)

First(isFile) == IF Eligible("file", isFile) THEN "file"
                ELSE IF Eligible("speed", isFile) THEN "speed" ELSE None

Init ==
    /\ reading = FALSE /\ file = FALSE
    /\ tip = None /\ pending = {} /\ timer = 0 /\ expected = None /\ learned = {}
    /\ shown = [t \in Tips |-> 0]

Begin ==
    /\ ~reading /\ reading' = TRUE /\ file' \in BOOLEAN
    /\ expected' = First(file') /\ tip' = expected'
    /\ IF tip' = None
       THEN /\ timer' = 0 /\ UNCHANGED <<pending, shown>>
       ELSE /\ \E t \in {1, 2} \ pending :
                   /\ timer' = t /\ pending' = pending \cup {t}
            /\ shown[tip'] < 4
            /\ shown' = [shown EXCEPT ![tip'] = @ + 1]
    /\ UNCHANGED learned

End ==
    /\ reading /\ reading' = FALSE /\ tip' = None /\ timer' = 0
    /\ UNCHANGED <<file, pending, expected, learned, shown>>

Learn ==
    /\ reading
    /\ \E control \in Tips \ learned :
        /\ learned' = learned \cup {control}
        /\ tip' = IF tip = control THEN None ELSE tip
    /\ UNCHANGED <<reading, file, pending, timer, expected, shown>>

Expire ==
    /\ \E t \in pending :
        /\ pending' = pending \ {t}
        /\ tip' = IF ~OwnTimer \/ t = timer THEN None ELSE tip
        /\ timer' = IF t = timer THEN 0 ELSE timer
    /\ UNCHANGED <<reading, file, expected, learned, shown>>

Next == Begin \/ End \/ Learn \/ Expire

OnlyWhenRelevant == tip # None => reading /\ (file \/ tip # "file")
LearnedRetires == tip \notin learned
ThreeShowings == \A t \in Tips : shown[t] <= 3
NewTipSurvives == timer \in pending /\ expected \notin learned => tip = expected
====
