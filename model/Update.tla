---- MODULE Update ----
\* Berang updating itself through Sparkle while you read and download voice engines.
\*
\* Sparkle checks the feed on its own or when you ask. It offers only a newer build, and downloads it once you choose
\* to install, or on its own if you ticked "Automatically download and install updates". It keeps the download only
\* if its EdDSA signature and code signature check out. The new build replaces the app when you choose Install and
\* Relaunch, or when you quit.
\*
\* Quitting or relaunching cuts any engine download short. An engine that appears installed must be whole, so
\* it can read and the Voices window can still offer the download after an interruption.
\*
\* With KittenPublishWhole or PocketPublishWhole off, a staged file can look installed.
\* Phonon's CPU checkpoint is staged beside its install directory. PublishPhononAtomically hides
\* partial bytes. VerifyPhononDownload requires the pinned size and digest before publication.
\* SerializePhononInstall holds the staging lock from the first write through publication.
\* Check: java -cp tla2tools.jar tlc2.TLC -config Update.cfg Update.tla
EXTENDS Naturals, Sequences
CONSTANTS KittenPublishWhole, PocketPublishWhole, PublishPhononAtomically, VerifyPhononDownload, SerializePhononInstall

Engines == {"kitten", "pocket", "phonon"}
\* What an engine's install writes, in order.
Steps(e) ==
    CASE e = "pocket" -> <<"models staged", "embeddings staged", "verified directory published">>
      [] e = "kitten" -> <<"model staged", "phonemizer staged", "verified directory published">>
\* The step whose file Berang takes as proof the engine is installed.
Proof(e) ==
    CASE e = "kitten" -> IF KittenPublishWhole THEN Len(Steps(e)) ELSE 1
      [] e = "pocket" -> IF PocketPublishWhole THEN Len(Steps(e)) ELSE 1

VARIABLES running, reading, written, fetching, version, feed, updater, archive, installedFrom, automatic, staged, published
vars == <<running, reading, written, fetching, version, feed, updater, archive, installedFrom, automatic, staged, published>>

Installed(e) == IF e = "phonon" THEN published # "none" ELSE written[e] >= Proof(e)
Whole(e) == IF e = "phonon" THEN published = "verified" ELSE written[e] = Len(Steps(e))

Init ==
    /\ running = TRUE /\ reading = FALSE /\ fetching = "none"
    /\ written \in [Engines \ {"phonon"} -> {0}]
    /\ staged = "none" /\ published = "none"
    /\ version = 1 /\ feed \in 1..2
    /\ updater = "idle" /\ archive = "none" /\ installedFrom = "release" /\ automatic = FALSE

\* Reading needs a whole engine. An engine that only looks installed fails to load and reads nothing.
YouRead ==
    /\ running /\ ~reading /\ \E e \in Engines : Whole(e)
    /\ reading' = TRUE
    /\ UNCHANGED <<running, written, fetching, version, feed, updater, archive, installedFrom, automatic, staged, published>>

YouStop ==
    /\ reading /\ reading' = FALSE
    /\ UNCHANGED <<running, written, fetching, version, feed, updater, archive, installedFrom, automatic, staged, published>>

\* The Voices window offers Download for an engine that isn't installed, one download at a time.
YouDownload ==
    \E e \in Engines :
        /\ running /\ fetching = "none" /\ ~Installed(e)
        /\ fetching' = e
        /\ written' = IF e = "phonon" THEN written ELSE [written EXCEPT ![e] = 0]
        /\ staged' = IF e = "phonon" THEN "none" ELSE staged
        /\ UNCHANGED <<running, reading, version, feed, updater, archive, installedFrom, automatic, published>>

FileArrives ==
    /\ fetching \in Engines \ {"phonon"}
    /\ written' = [written EXCEPT ![fetching] = @ + 1]
    /\ fetching' = IF written[fetching] + 1 = Len(Steps(fetching)) THEN "none" ELSE fetching
    /\ UNCHANGED <<running, reading, version, feed, updater, archive, installedFrom, automatic, staged, published>>

PhononStartsWriting ==
    /\ fetching = "phonon" /\ staged = "none" /\ staged' = "partial"
    /\ published' = IF PublishPhononAtomically THEN published ELSE "partial"
    /\ UNCHANGED <<running, reading, written, fetching, version, feed, updater, archive, installedFrom, automatic>>

PhononFinishesWriting ==
    /\ fetching = "phonon" /\ staged = "partial" /\ staged' \in {"verified", "corrupt"}
    /\ UNCHANGED <<running, reading, written, fetching, version, feed, updater, archive, installedFrom, automatic, published>>

\* A second installer can overwrite files in the shared staging directory after verification.
AnotherPhononWriter ==
    /\ ~SerializePhononInstall /\ fetching = "phonon" /\ staged = "verified" /\ staged' = "overwritten"
    /\ UNCHANGED <<running, reading, written, fetching, version, feed, updater, archive, installedFrom, automatic, published>>

PhononPublishes ==
    /\ fetching = "phonon" /\ staged \in {"verified", "corrupt", "overwritten"}
    /\ published' = IF VerifyPhononDownload /\ staged = "corrupt" THEN published ELSE staged
    /\ fetching' = "none" /\ staged' = "none"
    /\ UNCHANGED <<running, reading, written, version, feed, updater, archive, installedFrom, automatic>>

\* A newer build may be published at any time.
NewRelease ==
    /\ feed < 3 /\ feed' = feed + 1
    /\ UNCHANGED <<running, reading, written, fetching, version, updater, archive, installedFrom, automatic, staged, published>>

\* Sparkle checks once a day or when you choose Check for Updates; during an update, asking again shows it.
Check ==
    /\ running /\ updater = "idle" /\ updater' = "checking"
    /\ UNCHANGED <<running, reading, written, fetching, version, feed, archive, installedFrom, automatic, staged, published>>

FeedAnswers ==
    /\ updater = "checking"
    /\ updater' = IF feed <= version THEN "idle" ELSE IF automatic THEN "downloading" ELSE "offered"
    /\ UNCHANGED <<running, reading, written, fetching, version, feed, archive, installedFrom, automatic, staged, published>>

YouSayLater ==
    /\ updater = "offered" /\ updater' = "idle"
    /\ UNCHANGED <<running, reading, written, fetching, version, feed, archive, installedFrom, automatic, staged, published>>

\* Install Update, optionally ticking "Automatically download and install updates in the future".
YouInstall ==
    /\ updater = "offered" /\ updater' = "downloading" /\ automatic' \in BOOLEAN
    /\ UNCHANGED <<running, reading, written, fetching, version, feed, archive, installedFrom, staged, published>>

\* Whoever serves the download may serve a changed one.
ArchiveArrives ==
    /\ updater = "downloading" /\ updater' = "verifying"
    /\ archive' \in {"signed", "tampered"}
    /\ UNCHANGED <<running, reading, written, fetching, version, feed, installedFrom, automatic, staged, published>>

\* Sparkle keeps an update only if both signatures check out, and otherwise shows an error.
Verify ==
    /\ updater = "verifying"
    /\ updater' = IF archive = "signed" THEN "ready" ELSE "idle"
    /\ archive' = IF archive = "signed" THEN archive ELSE "none"
    /\ UNCHANGED <<running, reading, written, fetching, version, feed, installedFrom, automatic, staged, published>>

Install ==
    /\ version' = feed /\ installedFrom' = archive
    /\ updater' = "idle" /\ archive' = "none"

\* Install and Relaunch: Berang quits, the new build replaces it, and it opens again.
YouRelaunch ==
    /\ running /\ updater = "ready" /\ Install
    /\ reading' = FALSE /\ fetching' = "none"
    /\ UNCHANGED <<running, written, feed, automatic, staged, published>>

\* Quitting installs an update that is ready.
YouQuit ==
    /\ running /\ running' = FALSE /\ reading' = FALSE /\ fetching' = "none"
    /\ IF updater = "ready" THEN Install ELSE updater' = "idle" /\ archive' = "none" /\ UNCHANGED <<version, installedFrom>>
    /\ UNCHANGED <<written, feed, automatic, staged, published>>

YouOpen ==
    /\ ~running /\ running' = TRUE
    /\ UNCHANGED <<reading, written, fetching, version, feed, updater, archive, installedFrom, automatic, staged, published>>

Next ==
    \/ YouRead \/ YouStop \/ YouDownload \/ FileArrives \/ NewRelease \/ Check \/ FeedAnswers \/ YouSayLater
    \/ PhononStartsWriting \/ PhononFinishesWriting \/ AnotherPhononWriter \/ PhononPublishes
    \/ YouInstall \/ ArchiveArrives \/ Verify \/ YouRelaunch \/ YouQuit \/ YouOpen

\* Once its download stops, an engine that looks installed is whole, so it reads. One that isn't whole offers its
\* download again.
InstalledMeansWhole == \A e \in Engines : Installed(e) /\ fetching # e => Whole(e)
KittenVisibleMeansWhole == Installed("kitten") => Whole("kitten")
PocketVisibleMeansWhole == Installed("pocket") => Whole("pocket")
\* Only a build with both signatures intact replaces the app.
OnlySignedBuilds == installedFrom \in {"release", "signed"}
\* An update never goes back to an older build.
NeverOlder == [][version' >= version]_version
\* Only you stop the reading: by pressing stop, quitting, or choosing to relaunch.
OnlyYouStopReading == [][reading /\ ~reading' => YouStop \/ YouQuit \/ YouRelaunch]_vars
====
