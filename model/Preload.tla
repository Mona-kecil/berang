---- MODULE Preload ----
\* Background voice preloading and parallel window capture during voice load, core/session/src/machine.rs.
\*
\* At launch, the frontend can ask the session to preload the chosen engine in the background while the player stays
\* hidden (ui = "idle"). If a read starts while that preload is still running for the same engine, the read adopts the
\* in-flight load instead of restarting it. Whenever a window read has to load the voice, Accessibility capture runs in
\* parallel with the load: whichever finishes first waits for the other, and switching engines or starting a new read
\* invalidates earlier loads and captures.
\*
\* Safeguard constants (all TRUE in Preload.cfg):
\* - PreloadKeepsIdle = FALSE: starting a background preload shows loading UI and breaks PreloadStaysHidden.
\* - CheckLoadEngine = FALSE: a load finishing after an engine switch publishes the old engine and breaks LoadedMatchesChosen.
\* - CheckCaptureId = FALSE: an earlier capture arriving during a later read buffers or plays stale text and breaks PlaysRequestedPage.
\* - DiscardStaleCapture = FALSE: a buffered capture survives into a later read and breaks PlaysRequestedPage.
\* Check: java -cp tla2tools.jar tlc2.TLC -config Preload.cfg -workers auto Preload.tla
EXTENDS Naturals, FiniteSets
CONSTANTS MaxSerial, PreloadKeepsIdle, CheckLoadEngine, CheckCaptureId, DiscardStaleCapture

Engines == {"A", "B"}
Pages == {"P1", "P2"}

VARIABLES serial, chosen, loaded, ui, reqId, reqPage, loads, caps, bufId, bufPage, shown, playEng
vars == <<serial, chosen, loaded, ui, reqId, reqPage, loads, caps, bufId, bufPage, shown, playEng>>

Init ==
    /\ serial = 0 /\ chosen = "A" /\ loaded = "none" /\ ui = "idle"
    /\ reqId = 0 /\ reqPage = "none"
    /\ loads = {} /\ caps = {}
    /\ bufId = 0 /\ bufPage = "none"
    /\ shown = "none" /\ playEng = "none"

HasMatchingLoad == \E l \in loads : l.eng = chosen

StartPreload ==
    /\ ui = "idle" /\ reqId = 0 /\ loaded = "none" /\ loads = {} /\ serial < MaxSerial
    /\ serial' = serial + 1
    /\ loads' = loads \cup {[id |-> serial + 1, eng |-> chosen]}
    /\ (ui' = IF PreloadKeepsIdle THEN "idle" ELSE "loading")
    /\ UNCHANGED <<chosen, loaded, reqId, reqPage, caps, bufId, bufPage, shown, playEng>>

PressRead(p) ==
    /\ serial < MaxSerial
    /\ LET id == serial + 1 IN
       /\ serial' = id /\ reqId' = id /\ reqPage' = p
       /\ caps' = caps \cup {[id |-> id, page |-> p]}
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

SwitchEngine ==
    \E e \in Engines :
        /\ e # chosen
        /\ chosen' = e /\ loaded' = "none"
        /\ ui' = "idle" /\ reqId' = 0 /\ reqPage' = "none"
        /\ bufId' = 0 /\ bufPage' = "none"
        /\ shown' = "none" /\ playEng' = "none"
        /\ UNCHANGED <<serial, loads, caps>>

PressStop ==
    /\ ui # "idle"
    /\ ui' = "idle" /\ reqId' = 0 /\ reqPage' = "none"
    /\ (bufId' = IF DiscardStaleCapture THEN 0 ELSE bufId)
    /\ (bufPage' = IF DiscardStaleCapture THEN "none" ELSE bufPage)
    /\ shown' = "none" /\ playEng' = "none"
    /\ UNCHANGED <<serial, chosen, loaded, loads, caps>>

CaptureFinishes ==
    \E c \in caps :
        /\ caps' = caps \ {c}
        /\ IF ui = "capturing" /\ (~CheckCaptureId \/ c.id = reqId)
           THEN /\ ui' = "playing" /\ shown' = c.page /\ playEng' = loaded
                /\ UNCHANGED <<serial, chosen, loaded, reqId, reqPage, loads, bufId, bufPage>>
           ELSE IF ui = "loading" /\ (~CheckCaptureId \/ c.id = reqId)
           THEN /\ bufId' = c.id /\ bufPage' = c.page
                /\ UNCHANGED <<serial, chosen, loaded, ui, reqId, reqPage, loads, shown, playEng>>
           ELSE UNCHANGED <<serial, chosen, loaded, ui, reqId, reqPage, loads, bufId, bufPage, shown, playEng>>

LoadFinishes ==
    \E l \in loads :
        /\ loads' = loads \ {l}
        /\ IF CheckLoadEngine /\ l.eng # chosen
           THEN UNCHANGED <<serial, chosen, loaded, ui, reqId, reqPage, caps, bufId, bufPage, shown, playEng>>
           ELSE /\ loaded' = l.eng
                /\ IF ui = "loading" /\ reqId # 0
                   THEN IF bufId # 0 /\ (~DiscardStaleCapture \/ bufId = reqId)
                        THEN /\ ui' = "playing" /\ shown' = bufPage /\ playEng' = l.eng
                             /\ bufId' = 0 /\ bufPage' = "none"
                        ELSE /\ ui' = "capturing" /\ bufId' = 0 /\ bufPage' = "none"
                             /\ UNCHANGED <<shown, playEng>>
                   ELSE UNCHANGED <<ui, reqId, reqPage, bufId, bufPage, shown, playEng>>
                /\ UNCHANGED <<serial, chosen, reqId, reqPage, caps>>

Next ==
    \/ StartPreload
    \/ (\E p \in Pages : PressRead(p))
    \/ SwitchEngine
    \/ PressStop
    \/ CaptureFinishes
    \/ LoadFinishes

Spec == Init /\ [][Next]_vars

PreloadStaysHidden == (reqId = 0) => ui = "idle"
LoadedMatchesChosen == loaded \in {"none", chosen}
VoiceLoadedWhenPlaying == ui = "playing" => (loaded = chosen /\ playEng = chosen)
PlaysRequestedPage == ui = "playing" => shown = reqPage
====
