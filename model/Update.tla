---- MODULE Update ----
\* Berang updating itself through Sparkle while you read and download voice engines.
\*
\* Sparkle checks the feed on its own or when you ask. It offers only a newer build, and downloads it once you choose
\* to install, or on its own if you ticked "Automatically download and install updates". It keeps the download only
\* if its EdDSA signature and code signature check out. The new build replaces the app when you choose Install and
\* Relaunch, or when you quit.
\*
\* A check Berang makes on its own never opens a window over your work. When Berang isn't the app in front, the
\* menu bar icon shows a dot and its menu offers the update, and Sparkle's window opens when you choose it.
\* GentleReminders holds the window back. ClearBadge takes the dot away once you look at the update or the offer
\* ends.
\*
\* The feed is shared: the Mac's item and the Windows item sit in one appcast.xml. Each item says which system it is
\* for (`sparkle:os`), and Sparkle and WinSparkle both skip the other system's. WinSparkle takes an item with no
\* `sparkle:os` for its own, so the feed marks the Mac's item. SkipOtherOs holds the skipping back. Windows has no
\* gentle reminders: WinSparkle opens its window for a check it made on its own, so UpdateWindows.cfg sets
\* GentleReminders to FALSE and leaves out OpensOnlyForYou. Windows also installs only when you choose Install,
\* never on quit, which is a subset of what YouQuit allows.
\*
\* Quitting or relaunching cuts any engine download short. An engine that appears installed must be whole, so
\* it can read and the Voices window can still offer the download after an interruption.
\*
\* With KittenPublishWhole or PocketPublishWhole off, a staged file can look installed.
\* Phonon's CPU checkpoint is staged beside its install directory. PublishPhononAtomically hides
\* partial bytes. VerifyPhononDownload requires the pinned size and digest before publication.
\* SerializePhononInstall holds the staging lock from the first write through publication.
\* An update from the Swift app (docs/cross-platform-plan.md, M3) starts over what that app installed: its Core ML
\* bundle in PhononTTS/models, which the GPUI app reads as it is. The Swift app publishes it whole by one rename, but a
\* build from before that copied it file by file, so one may be left cut short. CheckLegacyBundle holds back a bundle
\* with a missing or short file (`legacy_phonon::voices` compares each file's size), so the Voices window offers the
\* download again instead of a voice that can't load.
\* Check: java -cp tla2tools.jar tlc2.TLC -config Update.cfg Update.tla
\*        java -cp tla2tools.jar tlc2.TLC -config UpdateWindows.cfg Update.tla
EXTENDS Naturals, Sequences
CONSTANTS KittenPublishWhole, PocketPublishWhole, PublishPhononAtomically, VerifyPhononDownload, SerializePhononInstall,
          GentleReminders, ClearBadge, SkipOtherOs, CheckLegacyBundle

Engines == {"kitten", "pocket", "phonon"}
\* What an engine's install writes, in order.
Steps(e) ==
    CASE e = "pocket" -> <<"models staged", "embeddings staged", "verified directory published">>
      [] e = "kitten" -> <<"model staged", "phonemizer staged", "verified directory published">>
\* The step whose file Berang takes as proof the engine is installed.
Proof(e) ==
    CASE e = "kitten" -> IF KittenPublishWhole THEN Len(Steps(e)) ELSE 1
      [] e = "pocket" -> IF PocketPublishWhole THEN Len(Steps(e)) ELSE 1

\* What shows of an update that waits: Sparkle's window, the dot and menu item, whether you asked for it by choosing
\* a check or the menu item, and whether Berang is the app in front.
VARIABLES running, reading, written, fetching, version, feed, updater, archive, installedFrom, automatic, staged, published, reminder
vars == <<running, reading, written, fetching, version, feed, updater, archive, installedFrom, automatic, staged, published, reminder>>

\* "legacy" is a Core ML bundle the Swift app left, which the GPUI app hasn't looked at yet.
Installed(e) == IF e = "phonon" THEN published \notin {"none", "legacy"} ELSE written[e] >= Proof(e)
Whole(e) == IF e = "phonon" THEN published = "verified" ELSE written[e] = Len(Steps(e))

Init ==
    /\ running = TRUE /\ reading = FALSE /\ fetching = "none"
    /\ written \in [Engines \ {"phonon"} -> {0}]
    /\ staged = "none"
    /\ published \in {"none", "verified", "legacy"}
    /\ version = 1 /\ feed \in 1..2
    /\ updater = "idle" /\ archive = "none" /\ installedFrom = "release" /\ automatic = FALSE
    /\ reminder \in [window : {FALSE}, badge : {FALSE}, asked : {FALSE}, front : BOOLEAN]

\* Reading needs a whole engine. An engine that only looks installed fails to load and reads nothing.
YouRead ==
    /\ running /\ ~reading /\ \E e \in Engines : Whole(e)
    /\ reading' = TRUE
    /\ UNCHANGED <<running, written, fetching, version, feed, updater, archive, installedFrom, automatic, staged, published, reminder>>

YouStop ==
    /\ reading /\ reading' = FALSE
    /\ UNCHANGED <<running, written, fetching, version, feed, updater, archive, installedFrom, automatic, staged, published, reminder>>

\* The Voices window offers Download for an engine that isn't installed, one download at a time.
YouDownload ==
    \E e \in Engines :
        /\ running /\ fetching = "none" /\ ~Installed(e)
        /\ fetching' = e
        /\ written' = IF e = "phonon" THEN written ELSE [written EXCEPT ![e] = 0]
        /\ staged' = IF e = "phonon" THEN "none" ELSE staged
        /\ UNCHANGED <<running, reading, version, feed, updater, archive, installedFrom, automatic, published, reminder>>

FileArrives ==
    /\ fetching \in Engines \ {"phonon"}
    /\ written' = [written EXCEPT ![fetching] = @ + 1]
    /\ fetching' = IF written[fetching] + 1 = Len(Steps(fetching)) THEN "none" ELSE fetching
    /\ UNCHANGED <<running, reading, version, feed, updater, archive, installedFrom, automatic, staged, published, reminder>>

PhononStartsWriting ==
    /\ fetching = "phonon" /\ staged = "none" /\ staged' = "partial"
    /\ published' = IF PublishPhononAtomically THEN published ELSE "partial"
    /\ UNCHANGED <<running, reading, written, fetching, version, feed, updater, archive, installedFrom, automatic, reminder>>

PhononFinishesWriting ==
    /\ fetching = "phonon" /\ staged = "partial" /\ staged' \in {"verified", "corrupt"}
    /\ UNCHANGED <<running, reading, written, fetching, version, feed, updater, archive, installedFrom, automatic, published, reminder>>

\* A second installer can overwrite files in the shared staging directory after verification.
AnotherPhononWriter ==
    /\ ~SerializePhononInstall /\ fetching = "phonon" /\ staged = "verified" /\ staged' = "overwritten"
    /\ UNCHANGED <<running, reading, written, fetching, version, feed, updater, archive, installedFrom, automatic, published, reminder>>

PhononPublishes ==
    /\ fetching = "phonon" /\ staged \in {"verified", "corrupt", "overwritten"}
    /\ published' = IF VerifyPhononDownload /\ staged = "corrupt" THEN published ELSE staged
    /\ fetching' = "none" /\ staged' = "none"
    /\ UNCHANGED <<running, reading, written, version, feed, updater, archive, installedFrom, automatic, reminder>>

\* A newer build may be published at any time.
NewRelease ==
    /\ feed < 3 /\ feed' = feed + 1
    /\ UNCHANGED <<running, reading, written, fetching, version, updater, archive, installedFrom, automatic, staged, published, reminder>>

\* Berang comes to the front or goes behind another app.
YouSwitchApps ==
    /\ running /\ reminder' = [reminder EXCEPT !.front = ~@]
    /\ UNCHANGED <<running, reading, written, fetching, version, feed, updater, archive, installedFrom, automatic, staged, published>>

\* Sparkle checks once a day on its own, so nothing was asked for.
Check ==
    /\ running /\ updater = "idle" /\ updater' = "checking"
    /\ reminder' = [reminder EXCEPT !.asked = FALSE]
    /\ UNCHANGED <<running, reading, written, fetching, version, feed, archive, installedFrom, automatic, staged, published>>

\* Check for Updates brings Berang to the front.
YouCheck ==
    /\ running /\ updater = "idle" /\ updater' = "checking"
    /\ reminder' = [reminder EXCEPT !.asked = TRUE, !.front = TRUE]
    /\ UNCHANGED <<running, reading, written, fetching, version, feed, archive, installedFrom, automatic, staged, published>>

\* A newer build opens Sparkle's window when you asked or Berang is in front. Otherwise the dot and menu item wait for you.
FeedAnswers ==
    /\ updater = "checking"
    /\ updater' = IF feed <= version THEN "idle" ELSE IF automatic THEN "downloading" ELSE "offered"
    /\ reminder' = IF updater' # "offered" THEN reminder
                   ELSE IF ~GentleReminders \/ reminder.asked \/ reminder.front
                   THEN [reminder EXCEPT !.window = TRUE]
                   ELSE [reminder EXCEPT !.badge = TRUE]
    /\ UNCHANGED <<running, reading, written, fetching, version, feed, archive, installedFrom, automatic, staged, published>>

\* Choosing the menu item brings Berang to the front and opens Sparkle's window. Looking at the update takes the dot away.
YouOpenUpdate ==
    /\ running /\ updater = "offered" /\ reminder.badge
    /\ reminder' = [reminder EXCEPT !.window = TRUE, !.asked = TRUE, !.front = TRUE,
                                    !.badge = IF ClearBadge THEN FALSE ELSE @]
    /\ UNCHANGED <<running, reading, written, fetching, version, feed, updater, archive, installedFrom, automatic, staged, published>>

\* Remind Me Later, or closing the window, ends the offer and takes the dot away.
YouSayLater ==
    /\ updater = "offered" /\ reminder.window /\ updater' = "idle"
    /\ reminder' = [reminder EXCEPT !.window = FALSE, !.badge = IF ClearBadge THEN FALSE ELSE @]
    /\ UNCHANGED <<running, reading, written, fetching, version, feed, archive, installedFrom, automatic, staged, published>>

\* Install Update, optionally ticking "Automatically download and install updates in the future".
YouInstall ==
    /\ updater = "offered" /\ reminder.window /\ updater' = "downloading" /\ automatic' \in BOOLEAN
    /\ UNCHANGED <<running, reading, written, fetching, version, feed, archive, installedFrom, staged, published, reminder>>

\* Whoever serves the download may serve a changed one. Without SkipOtherOs, the feed can also offer the other system's
\* build, which is genuinely signed.
ArchiveArrives ==
    /\ updater = "downloading" /\ updater' = "verifying"
    /\ archive' \in {"signed", "tampered"} \cup (IF SkipOtherOs THEN {} ELSE {"otherOs"})
    /\ UNCHANGED <<running, reading, written, fetching, version, feed, installedFrom, automatic, staged, published, reminder>>

\* Sparkle keeps an update only if both signatures check out, and otherwise shows an error. The other system's build
\* passes: its signature is genuine.
Verify ==
    /\ updater = "verifying"
    /\ updater' = IF archive \in {"signed", "otherOs"} THEN "ready" ELSE "idle"
    /\ archive' = IF archive \in {"signed", "otherOs"} THEN archive ELSE "none"
    /\ reminder' = IF archive \in {"signed", "otherOs"} THEN reminder ELSE [reminder EXCEPT !.window = FALSE]
    /\ UNCHANGED <<running, reading, written, fetching, version, feed, installedFrom, automatic, staged, published>>

Install ==
    /\ version' = feed /\ installedFrom' = archive
    /\ updater' = "idle" /\ archive' = "none"
    /\ reminder' = [reminder EXCEPT !.window = FALSE, !.badge = FALSE, !.asked = FALSE]

\* Install and Relaunch: Berang quits, the new build replaces it, and it opens again.
YouRelaunch ==
    /\ running /\ updater = "ready" /\ Install
    /\ reading' = FALSE /\ fetching' = "none"
    /\ UNCHANGED <<running, written, feed, automatic, staged, published>>

\* Quitting installs an update that is ready, and ends what was showing.
YouQuit ==
    /\ running /\ running' = FALSE /\ reading' = FALSE /\ fetching' = "none"
    /\ IF updater = "ready" THEN Install
       ELSE updater' = "idle" /\ archive' = "none" /\ UNCHANGED <<version, installedFrom>>
            /\ reminder' = [reminder EXCEPT !.window = FALSE, !.badge = FALSE, !.asked = FALSE]
    /\ UNCHANGED <<written, feed, automatic, staged, published>>

\* The first look at the Swift app's bundle. Each file's size is checked, so a short one is held back and its download
\* is offered again.
FindLegacyBundle ==
    /\ published = "legacy"
    /\ published' = IF CheckLegacyBundle THEN "none" ELSE "partial"
    /\ UNCHANGED <<running, reading, written, fetching, version, feed, updater, archive, installedFrom, automatic, staged, reminder>>

YouOpen ==
    /\ ~running /\ running' = TRUE
    /\ UNCHANGED <<reading, written, fetching, version, feed, updater, archive, installedFrom, automatic, staged, published, reminder>>

Next ==
    \/ YouRead \/ YouStop \/ YouDownload \/ FileArrives \/ NewRelease \/ Check \/ YouCheck \/ FeedAnswers \/ YouSayLater
    \/ YouSwitchApps \/ YouOpenUpdate
    \/ PhononStartsWriting \/ PhononFinishesWriting \/ AnotherPhononWriter \/ PhononPublishes
    \/ YouInstall \/ ArchiveArrives \/ Verify \/ YouRelaunch \/ YouQuit \/ YouOpen \/ FindLegacyBundle

\* Once its download stops, an engine that looks installed is whole, so it reads. One that isn't whole offers its
\* download again.
InstalledMeansWhole == \A e \in Engines : Installed(e) /\ fetching # e => Whole(e)
KittenVisibleMeansWhole == Installed("kitten") => Whole("kitten")
PocketVisibleMeansWhole == Installed("pocket") => Whole("pocket")
\* Only a build with both signatures intact replaces the app.
OnlySignedBuilds == installedFrom \in {"release", "signed"}
\* An update is always a build for the system it runs on.
OnlyThisOs == installedFrom # "otherOs"
\* An update never goes back to an older build.
NeverOlder == [][version' >= version]_version
\* The dot and menu item show only while an update waits for you to look at it.
BadgeMeansWaiting == reminder.badge => updater = "offered" /\ ~reminder.window
\* A window opens over what you're doing only when you asked for it or Berang is already in front.
OpensOnlyForYou == [][~reminder.window /\ reminder.window' => reminder.asked' \/ reminder.front']_vars
\* Only you stop the reading: by pressing stop, quitting, or choosing to relaunch.
OnlyYouStopReading == [][reading /\ ~reading' => YouStop \/ YouQuit \/ YouRelaunch]_vars
====
