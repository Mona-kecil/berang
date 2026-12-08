---- MODULE Highlight ----
\* The reading highlight on Windows, where a worker thread asks the app where the spoken word is.
\* app/src/highlight/mod.rs and app/src/platform/windows/geometry.rs.
\*
\* Asking UI Automation can take longer than a word lasts, so it isn't done on the thread that draws. The session
\* tells the worker which word is heard, the worker measures it against the page it holds, and the answer comes back
\* to the drawing thread some time later. By then the session may have moved on, hidden the highlight, or begun
\* another page, and the user may have switched to another app.
\*
\* The worker holds the page the grabber last gave it, which can be newer than the page the session is reading: the
\* grabber hands over a page before the session says its first word. A word of the old page can still be waiting, so
\* the worker answers only for the page it holds. The drawing thread draws an answer only if it is for the word
\* heard now. The worker marks nothing while the page's app isn't in front.
\*
\* With MatchPage = FALSE, the worker measures a waiting word against the page it holds, and TLC finds the highlight
\* on a word of another page. With DropStale = FALSE, the drawing thread draws every answer, and TLC finds a
\* highlight after it was hidden. With InFront = FALSE, the worker marks the page while another app is in front, and
\* TLC finds marks over that app.
\* Check: java -cp tla2tools.jar tlc2.TLC -config Highlight.cfg Highlight.tla
EXTENDS Naturals, FiniteSets
CONSTANTS MatchPage, DropStale, InFront, Pages, Words, MaxAnswers

None == [page |-> 0, word |-> 0]

VARIABLES held, current, heard, ask, answers, drawn, front

vars == <<held, current, heard, ask, answers, drawn, front>>

\* held: the page the worker holds. current: the page the session reads. heard: the word the session says is heard,
\* or None. ask: the word the worker was last told to follow, or None. answers: what the worker has measured and
\* the drawing thread hasn't taken yet. drawn: what is on screen: a spot, the page it was measured against, and
\* whether the page's app was in front. front: whether the page's app is in front now.
Init ==
    /\ held = 0 /\ current = 0 /\ heard = None /\ ask = None /\ answers = {} /\ drawn = None /\ front = TRUE

\* The grabber hands the worker the page it read.
Grab ==
    /\ held < Pages /\ held' = held + 1
    /\ UNCHANGED <<current, heard, ask, answers, drawn, front>>

\* The session starts reading the page the worker holds, which hides the highlight.
SessionStarts ==
    /\ current < held /\ current' = held
    /\ heard' = None /\ ask' = None /\ drawn' = None
    /\ UNCHANGED <<held, answers, front>>

\* The session says a word is heard, and the worker is told to follow it.
Hear ==
    /\ current > 0
    /\ \E w \in Words :
        /\ heard' = [page |-> current, word |-> w] /\ ask' = [page |-> current, word |-> w]
    /\ UNCHANGED <<held, current, answers, drawn, front>>

\* The reading stops or ends: the drawing thread hides the highlight and the worker stops following.
Hide ==
    /\ heard # None
    /\ heard' = None /\ ask' = None /\ drawn' = None
    /\ UNCHANGED <<held, current, answers, front>>

SwitchApp ==
    /\ front' = ~front
    /\ UNCHANGED <<held, current, heard, ask, answers, drawn>>

\* The worker measures the word it follows. An answer with no marks means the page can't be seen.
Measure ==
    /\ ask # None /\ Cardinality(answers) < MaxAnswers
    /\ IF MatchPage /\ ask.page # held
       THEN UNCHANGED answers
       ELSE answers' = answers \cup {[spot |-> ask, on |-> held, front |-> front,
                                      marked |-> ~(InFront /\ ~front)]}
    /\ UNCHANGED <<held, current, heard, ask, drawn, front>>

\* The drawing thread takes an answer.
Take ==
    /\ \E a \in answers :
        /\ answers' = answers \ {a}
        /\ IF ~DropStale \/ a.spot = heard
           THEN drawn' = (IF a.marked THEN a ELSE None)
           ELSE UNCHANGED drawn
    /\ UNCHANGED <<held, current, heard, ask, front>>

Next == Grab \/ SessionStarts \/ Hear \/ Hide \/ SwitchApp \/ Measure \/ Take

Spec == Init /\ [][Next]_vars

\* What is drawn was measured against the page its word is in.
NeverAnotherPage == drawn # None => drawn.on = drawn.spot.page
\* Nothing is drawn once the highlight is hidden or the session has started another page.
NothingAfterHide == drawn # None => heard # None
\* Marks are made only while the page's app was in front.
NeverOverAnotherApp == drawn # None => drawn.front
====
