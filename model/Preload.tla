---- MODULE Preload ----
\* Background voice preloading and parallel window capture during voice load, core/session/src/machine.rs.
\*
\* At launch, the frontend can ask the session to preload the chosen engine in the background while the player stays
\* hidden (ui = "idle"). If a read starts while that preload is still running for the same engine, the read adopts the
\* in-flight load instead of restarting it. Whenever a window read has to load the voice, Accessibility capture runs in
\* parallel with the load: whichever finishes first waits for the other, and switching engines or starting a new read
\* invalidates earlier loads and captures.
\*
\* A request made while the voice is loading (typed text or a dropped file) waits in `pend` and plays when the load
\* finishes. A capture that finds nothing or fails ends the read it belongs to. It must not end a newer read, so the
\* waiting request takes a new id and the capture of the replaced read goes stale.
\*
\* reqKey is the request the user made last. It is never reused. reqId is the id the session matches captures against.
\* staleActed records a capture of a replaced request changing the session.
\*
\* Safeguard constants (all TRUE in Preload.cfg):
\* - PreloadKeepsIdle = FALSE: starting a background preload shows loading UI and breaks PreloadStaysHidden.
\* - CheckLoadEngine = FALSE: a load finishing after an engine switch publishes the old engine and breaks LoadedMatchesChosen.
\* - CheckCaptureId = FALSE: an earlier capture arriving during a later read buffers or plays stale text and breaks PlaysRequestedPage.
\* - DiscardStaleCapture = FALSE: a buffered capture survives into a later read and breaks PlaysRequestedPage.
\* - QueuedGetsNewId = FALSE: a request that waits for the load keeps the id of the read it replaced, so that read's
\*   capture still counts and, coming back empty, cancels the newer request. This breaks StaleCaptureIgnored.
\* Check: java -cp tla2tools.jar tlc2.TLC -config Preload.cfg -workers auto Preload.tla
EXTENDS Naturals, FiniteSets
CONSTANTS MaxSerial, PreloadKeepsIdle, CheckLoadEngine, CheckCaptureId, DiscardStaleCapture, QueuedGetsNewId

Engines == {"A", "B"}
Pages == {"P1", "P2"}

VARIABLES serial, chosen, loaded, ui, reqId, reqKey, reqPage, pend, loads, caps, bufId, bufPage, shown, playEng, staleActed
vars == <<serial, chosen, loaded, ui, reqId, reqKey, reqPage, pend, loads, caps, bufId, bufPage, shown, playEng, staleActed>>

Init ==
    /\ serial = 0 /\ chosen = "A" /\ loaded = "none" /\ ui = "idle"
    /\ reqId = 0 /\ reqKey = 0 /\ reqPage = "none" /\ pend = "none"
    /\ loads = {} /\ caps = {}
    /\ bufId = 0 /\ bufPage = "none"
    /\ shown = "none" /\ playEng = "none"
    /\ staleActed = FALSE

HasMatchingLoad == \E l \in loads : l.eng = chosen

StartPreload ==
    /\ ui = "idle" /\ reqId = 0 /\ loaded = "none" /\ loads = {} /\ serial < MaxSerial
    /\ serial' = serial + 1
    /\ loads' = loads \cup {[id |-> serial + 1, eng |-> chosen]}
    /\ (ui' = IF PreloadKeepsIdle THEN "idle" ELSE "loading")
    /\ UNCHANGED <<chosen, loaded, reqId, reqKey, reqPage, pend, caps, bufId, bufPage, shown, playEng, staleActed>>

PressRead(p) ==
    /\ serial < MaxSerial
    /\ LET id == serial + 1 IN
       /\ serial' = id /\ reqId' = id /\ reqKey' = id /\ reqPage' = p /\ pend' = "none"
       /\ caps' = caps \cup {[id |-> id, key |-> id, page |-> p]}
       /\ (bufId' = IF DiscardStaleCapture THEN 0 ELSE bufId)
       /\ (bufPage' = IF DiscardStaleCapture THEN "none" ELSE bufPage)
       /\ shown' = "none" /\ playEng' = "none"
       /\ IF loaded = chosen
          THEN /\ ui' = "capturing"
               /\ UNCHANGED <<chosen, loaded, loads>>
          ELSE IF HasMatchingLoad
          THEN /\ ui' = "loading"
               /\ UNCHANGED <<chosen, loaded, loads>>
          ELSE /\ ui' = "loading" /\ loaded' = "none"
               /\ loads' = loads \cup {[id |-> id, eng |-> chosen]}
               /\ UNCHANGED chosen
    /\ UNCHANGED staleActed

\* Typed text or a dropped file arrives while the voice loads. It waits and plays when the load finishes.
PressWaiting(p) ==
    /\ ui = "loading" /\ reqId # 0 /\ serial < MaxSerial
    /\ LET id == serial + 1 IN
       /\ serial' = id /\ reqKey' = id /\ reqPage' = p /\ pend' = p
       /\ reqId' = IF QueuedGetsNewId THEN id ELSE reqId
       /\ (bufId' = IF QueuedGetsNewId THEN 0 ELSE bufId)
       /\ (bufPage' = IF QueuedGetsNewId THEN "none" ELSE bufPage)
    /\ UNCHANGED <<chosen, loaded, ui, loads, caps, shown, playEng, staleActed>>

SwitchEngine ==
    \E e \in Engines :
        /\ e # chosen
        /\ chosen' = e /\ loaded' = "none"
        /\ ui' = "idle" /\ reqId' = 0 /\ reqKey' = 0 /\ reqPage' = "none" /\ pend' = "none"
        /\ bufId' = 0 /\ bufPage' = "none"
        /\ shown' = "none" /\ playEng' = "none"
        /\ UNCHANGED <<serial, loads, caps, staleActed>>

PressStop ==
    /\ ui # "idle"
    /\ ui' = "idle" /\ reqId' = 0 /\ reqKey' = 0 /\ reqPage' = "none" /\ pend' = "none"
    /\ (bufId' = IF DiscardStaleCapture THEN 0 ELSE bufId)
    /\ (bufPage' = IF DiscardStaleCapture THEN "none" ELSE bufPage)
    /\ shown' = "none" /\ playEng' = "none"
    /\ UNCHANGED <<serial, chosen, loaded, loads, caps, staleActed>>

\* A capture returns a page, or returns nothing or fails. Either of the last two ends the read it belongs to.
CaptureFinishes ==
    \E c \in caps, outcome \in {"page", "nothing"} :
        LET acts == ui \in {"capturing", "loading"} /\ (~CheckCaptureId \/ c.id = reqId) IN
        /\ caps' = caps \ {c}
        /\ staleActed' = (staleActed \/ (acts /\ c.key # reqKey))
        /\ IF acts /\ outcome = "nothing"
           THEN /\ ui' = "idle" /\ reqId' = 0 /\ reqKey' = 0 /\ reqPage' = "none" /\ pend' = "none"
                /\ bufId' = 0 /\ bufPage' = "none"
                /\ shown' = "none" /\ playEng' = "none"
                /\ loads' = IF ui = "loading" THEN {} ELSE loads
                /\ UNCHANGED <<serial, chosen, loaded>>
           ELSE IF acts /\ ui = "capturing"
           THEN /\ ui' = "playing" /\ shown' = c.page /\ playEng' = loaded
                /\ UNCHANGED <<serial, chosen, loaded, reqId, reqKey, reqPage, pend, loads, bufId, bufPage>>
           ELSE IF acts /\ ui = "loading"
           THEN /\ bufId' = c.id /\ bufPage' = c.page
                /\ UNCHANGED <<serial, chosen, loaded, ui, reqId, reqKey, reqPage, pend, loads, shown, playEng>>
           ELSE UNCHANGED <<serial, chosen, loaded, ui, reqId, reqKey, reqPage, pend, loads, bufId, bufPage, shown, playEng>>

LoadFinishes ==
    \E l \in loads :
        /\ loads' = loads \ {l}
        /\ IF CheckLoadEngine /\ l.eng # chosen
           THEN UNCHANGED <<serial, chosen, loaded, ui, reqId, reqKey, reqPage, pend, caps, bufId, bufPage, shown, playEng, staleActed>>
           ELSE /\ loaded' = l.eng
                /\ IF ui = "loading" /\ reqId # 0
                   THEN IF pend # "none"
                        THEN /\ ui' = "playing" /\ shown' = pend /\ playEng' = l.eng
                             /\ pend' = "none" /\ bufId' = 0 /\ bufPage' = "none"
                        ELSE IF bufId # 0 /\ (~DiscardStaleCapture \/ bufId = reqId)
                        THEN /\ ui' = "playing" /\ shown' = bufPage /\ playEng' = l.eng
                             /\ bufId' = 0 /\ bufPage' = "none" /\ UNCHANGED pend
                        ELSE /\ ui' = "capturing" /\ bufId' = 0 /\ bufPage' = "none"
                             /\ UNCHANGED <<shown, playEng, pend>>
                   ELSE UNCHANGED <<ui, reqId, reqPage, pend, bufId, bufPage, shown, playEng>>
                /\ UNCHANGED <<serial, chosen, reqId, reqKey, reqPage, caps, staleActed>>

Next ==
    \/ StartPreload
    \/ (\E p \in Pages : PressRead(p))
    \/ (\E p \in Pages : PressWaiting(p))
    \/ SwitchEngine
    \/ PressStop
    \/ CaptureFinishes
    \/ LoadFinishes

Spec == Init /\ [][Next]_vars

PreloadStaysHidden == (reqId = 0) => ui = "idle"
LoadedMatchesChosen == loaded \in {"none", chosen}
VoiceLoadedWhenPlaying == ui = "playing" => (loaded = chosen /\ playEng = chosen)
PlaysRequestedPage == ui = "playing" => shown = reqPage
StaleCaptureIgnored == ~staleActed
====
