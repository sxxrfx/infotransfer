------------------------------ MODULE Reading ------------------------------
(* Who may make sound, and what the app says about it, in every order of the
   key, the commands, the voice thread, the sound output and the window program.
   Each action names the function it stands for. The switches are guards
   in the code; check.sh turns each of them off once, and then a promise breaks. *)
EXTENDS Naturals, Sequences

CONSTANTS
  MaxActs,         \* what the user does in one run: keys, clicks and commands
  MaxDeaths,       \* times the sound output stops asking for samples
  GateUnderLock,   \* reader.rs let_out: looks at turn and paused in one step with hold
  GrowCarriesOn,   \* reader.rs Order::Grow: the voice thread itself reads on, under the same turn
  HushOnTap,       \* hands.rs up: a tap pauses before other apps are asked
  TapsNumbered,    \* hands.rs act: a pause or a new reading came after the tap, so the tap does nothing
  EndKeepsPaused,  \* reader.rs end: a pause just before the end still counts when the reading grows
  StartHasLimit,   \* reader.rs start_output: gives up on an output that does not start
  WishesNumbered,  \* hands.rs ask and answer: what a slow command finds is dropped once it is late
  EscapeEndsBox,   \* hands.rs drew: a box that Escape ended is not read
  EndIsItsOwn,     \* reader.rs Session: asking for a prepared text does not forget where its sound ends
  PrepareInTime,   \* reader.rs Order::Prepare: nothing is prepared once a reading was asked for
  PreparedIsApart  \* reader.rs Order::Pause and Resume: they leave a text alone that is only prepared

VARIABLES
  turn, passage, paused, notice,   \* reader.rs Picture, behind one lock; passage is a turn, 0 for none
  end,                             \* the last sample of the session is known
  hold, sound,                     \* player.rs Queue; sound is the turn whose samples wait, 0 for none
  inbox,                           \* the orders sent to the voice thread
  pc, session, retried,            \* reader.rs Worker; a held session waits for the key to come up, and all of an ended one is written
  after,                           \* where the voice thread goes on once the output has started
  out, deaths,                     \* the sound output: off, on, dead, lost
  eyes, hushed,                    \* hands.rs: other apps are being asked what is selected
  lane,                            \* a command thread that waits for Order::Grow, holding this turn
  slow,                            \* a wish whose text is still being found: none, current, late, unwanted
  box,                             \* the pointer: none, drawing, given up
  face,                            \* the window program: off, on, hung
  wish,                            \* what the user asked for last: silence or sound
  acts                             \* how much the user did

vars == <<turn, passage, paused, notice, end, hold, sound, inbox, pc, session, retried, after, out, deaths, eyes, hushed, lane, slow, box, face, wish, acts>>
picture == <<turn, passage, paused, notice, end>>
worker == <<pc, session, retried, after>>
Session(t, held) == [turn |-> t, paused |-> FALSE, held |-> held, ended |-> FALSE]
none == Session(0, FALSE)

Says == passage # 0 /\ ~paused                      \* the bar shows a reading
Audible == out = "on" /\ ~hold /\ sound # 0
Running == out \in {"on", "dead"}                   \* start_output does nothing then

Send(order) == inbox' = Append(inbox, order)
Act == acts < MaxActs /\ acts' = acts + 1
Outdate == slow' = IF slow = "current" THEN "late" ELSE slow    \* Reader::begin counts on

Init ==
  /\ turn = 1 /\ passage = 0 /\ paused = FALSE /\ notice = FALSE /\ end = FALSE
  /\ hold = TRUE /\ sound = 0 /\ inbox = <<>>
  /\ pc = "loop" /\ session = none /\ retried = FALSE /\ after = "loop"
  /\ out = "off" /\ deaths = 0
  /\ eyes = "none" /\ hushed = FALSE /\ lane = 0 /\ slow = "none" /\ box = "none" /\ face = "off" /\ wish = "silence" /\ acts = 0

(* ---- reader.rs, called by any thread; each is one step because of the lock ---- *)

StartReading ==    \* read_since
  /\ turn' = turn + 1 /\ passage' = turn + 1 /\ paused' = FALSE /\ notice' = FALSE
  /\ end' = (EndIsItsOwn /\ end)
  /\ Send([do |-> "read", turn |-> turn + 1])
  /\ UNCHANGED <<hold, sound>>

Pause ==           \* pause
  /\ passage # 0
  /\ paused' = TRUE /\ hold' = TRUE /\ Send([do |-> "pause", turn |-> turn])
  /\ UNCHANGED <<turn, passage, notice, end, sound>>

Resume ==          \* resume
  /\ passage # 0
  /\ paused' = FALSE /\ Send([do |-> "resume", turn |-> turn])
  /\ UNCHANGED <<turn, passage, notice, end, hold, sound>>

(* ---- the main thread: the key and Escape ---- *)

Escape ==          \* App::stop, Reader::stop
  /\ Act /\ (passage # 0 \/ eyes # "none" \/ slow = "current" \/ box = "drawing")
  /\ turn' = turn + 1 /\ passage' = 0 /\ paused' = FALSE /\ notice' = FALSE
  /\ hold' = TRUE /\ sound' = 0 /\ Send([do |-> "stop", turn |-> turn + 1])
  /\ eyes' = "none" /\ hushed' = FALSE /\ wish' = "silence" /\ Outdate
  /\ box' = IF box = "drawing" /\ ~EscapeEndsBox THEN "given up" ELSE "none"
  /\ UNCHANGED <<end, worker, out, deaths, lane, face>>

KeyDown ==         \* hands.rs down, Reader::prepare
  /\ passage = 0 /\ \A i \in 1..Len(inbox): inbox[i].do # "prepare"
  /\ Send([do |-> "prepare", turn |-> turn])
  /\ UNCHANGED <<picture, hold, sound, worker, out, deaths, eyes, hushed, lane, slow, box, face, wish, acts>>

Tap ==             \* hands.rs up
  /\ Act /\ eyes = "none" /\ box = "none"
  /\ eyes' = "asked" /\ Outdate
  /\ IF Says /\ HushOnTap
       THEN Pause /\ hushed' = TRUE /\ wish' = "silence"
       ELSE /\ hushed' = FALSE
            /\ wish' = IF Says THEN "silence" ELSE wish
            /\ UNCHANGED <<picture, hold, sound, inbox>>
  /\ UNCHANGED <<worker, out, deaths, lane, box, face>>

SeenSomethingElse ==   \* hands.rs act, Seen::Text of another text
  /\ eyes = "asked" /\ eyes' = "none" /\ hushed' = FALSE
  /\ StartReading /\ wish' = "sound"
  /\ UNCHANGED <<worker, out, deaths, lane, slow, box, face, acts>>

SeenNothingNew ==      \* hands.rs act, the same text or none: a tap goes back and forth
  /\ eyes = "asked" /\ eyes' = "none" /\ hushed' = FALSE
  /\ CASE hushed \/ passage = 0 -> UNCHANGED <<picture, hold, sound, inbox, wish>>
       [] ~hushed /\ passage # 0 /\ paused -> Resume /\ wish' = "sound"
       [] ~hushed /\ passage # 0 /\ ~paused -> Pause /\ wish' = "silence"
  /\ UNCHANGED <<worker, out, deaths, lane, slow, box, face, acts>>

(* ---- command threads: the bar, the windows and the command line ---- *)

Command(change, now) ==
  /\ Act /\ change /\ wish' = now
  /\ UNCHANGED <<worker, out, deaths, hushed, lane, box, face>>

Overtake == Outdate /\ eyes' = IF eyes = "asked" THEN "late" ELSE eyes
ReadCommand == Command(StartReading /\ Overtake, "sound")
PauseCommand == Command(Pause /\ Overtake, "silence")
ResumeCommand == Command(Resume /\ UNCHANGED <<slow, eyes>>, "sound")

SeenTooLate ==     \* hands.rs act, when the reader has another number than this tap
  /\ eyes = "late" /\ eyes' = "none" /\ hushed' = FALSE
  /\ IF TapsNumbered \/ hushed \/ passage = 0
       THEN UNCHANGED <<picture, hold, sound, inbox>>
       ELSE IF paused THEN Resume ELSE Pause
  /\ UNCHANGED <<worker, out, deaths, lane, slow, box, face, wish, acts>>

(* ---- wishes whose text takes a moment to find: what was copied, a place, a picture, a box ---- *)

SlowWish ==        \* App::ask
  /\ Act /\ slow = "none" /\ box = "none"
  /\ slow' = "current" /\ wish' = "sound" /\ eyes' = "none" /\ hushed' = FALSE
  /\ UNCHANGED <<picture, hold, sound, inbox, worker, out, deaths, lane, box, face>>

PointerDown ==     \* face.rs "drawing": the key is held, and the pointer begins a box
  /\ Act /\ box = "none" /\ eyes = "none" /\ box' = "drawing" /\ Outdate
  /\ UNCHANGED <<picture, hold, sound, inbox, worker, out, deaths, eyes, hushed, lane, face, wish>>

PointerUp ==       \* App::drew
  /\ box # "none" /\ box' = "none" /\ slow \in {"none", "late"}
  /\ IF box = "drawing" THEN slow' = "current" /\ wish' = "sound" ELSE slow' = "unwanted" /\ UNCHANGED wish
  /\ UNCHANGED <<picture, hold, sound, inbox, worker, out, deaths, eyes, hushed, lane, face, acts>>

SlowFound ==       \* App::answer
  /\ slow # "none" /\ slow' = "none"
  /\ IF slow = "late" /\ WishesNumbered
       THEN UNCHANGED <<picture, hold, sound, inbox, wish>>
       ELSE StartReading /\ wish' = IF slow = "current" THEN "sound" ELSE wish
  /\ UNCHANGED <<worker, out, deaths, eyes, hushed, lane, box, face, acts>>

SlowNothing ==     \* App::answer, when there is nothing to read
  /\ slow # "none" /\ slow' = "none"
  /\ UNCHANGED <<picture, hold, sound, inbox, worker, out, deaths, eyes, hushed, lane, box, face, wish, acts>>

More ==            \* Core::resize while reading
  /\ Act /\ passage # 0 /\ lane = 0
  /\ wish' = "sound"
  /\ IF GrowCarriesOn
       THEN /\ lane' = 0 /\ paused' = FALSE
            /\ inbox' = inbox \o <<[do |-> "grow", turn |-> turn], [do |-> "resume", turn |-> turn]>>
       ELSE /\ lane' = turn /\ UNCHANGED paused
            /\ Send([do |-> "grow", turn |-> turn])
  /\ UNCHANGED <<turn, passage, notice, end, hold, sound, worker, out, deaths, eyes, hushed, slow, box, face>>

MoreWasTooLate ==  \* the old Core::resize: the thread had ended this turn, so read again
  /\ lane # 0 /\ ~GrowCarriesOn
  /\ \A i \in 1..Len(inbox): inbox[i].do # "grow"
  /\ lane' = 0
  /\ IF session.turn = lane THEN UNCHANGED <<picture, hold, sound, inbox>> ELSE StartReading
  /\ UNCHANGED <<worker, out, deaths, eyes, hushed, slow, box, face, wish, acts>>

(* ---- the voice thread ---- *)

Take ==            \* Worker::obey
  /\ pc = "loop" /\ inbox # <<>>
  /\ inbox' = Tail(inbox)
  /\ LET order == Head(inbox) IN
     CASE order.do = "prepare" /\ session.turn = 0 /\ (passage = 0 \/ ~PrepareInTime) ->
            /\ session' = Session(turn, TRUE) /\ pc' = "begin"
            /\ UNCHANGED <<picture, hold, sound, after>>
       [] order.do = "read" /\ order.turn = turn ->
            \/ /\ session' = Session(order.turn, FALSE) /\ pc' = "begin"
               /\ UNCHANGED <<picture, hold, sound, after>>
            \/ /\ session.held             \* the prepared text is the one that is asked for
               /\ session' = [session EXCEPT !.turn = order.turn, !.held = FALSE]
               /\ sound' = (IF sound = 0 THEN 0 ELSE order.turn)
               /\ pc' = "gate" /\ after' = "starting"
               /\ UNCHANGED <<picture, hold>>
       [] order.do = "grow" /\ order.turn = turn /\ session.turn # 0 /\ GrowCarriesOn ->
            /\ session' = [session EXCEPT !.ended = FALSE] /\ end' = FALSE
            /\ UNCHANGED <<turn, passage, paused, notice, hold, sound, pc, after>>
       [] order.do = "grow" /\ order.turn = turn /\ session.turn = 0 /\ GrowCarriesOn ->
            /\ session' = Session(order.turn, FALSE) /\ pc' = "begin"
            /\ passage' = turn /\ paused' = (IF EndKeepsPaused THEN paused ELSE FALSE)
            /\ UNCHANGED <<turn, notice, end, hold, sound, after>>
       [] order.do \in {"pause", "resume"} /\ session.held /\ PreparedIsApart ->
            UNCHANGED <<picture, hold, sound, session, pc, after>>
       [] order.do = "pause" /\ session.turn # 0 ->
            /\ session' = [session EXCEPT !.paused = TRUE] /\ hold' = TRUE
            /\ UNCHANGED <<picture, sound, pc, after>>
       [] order.do = "resume" /\ session.turn # 0 ->
            /\ session' = [session EXCEPT !.paused = FALSE]
            /\ pc' = (IF Running THEN "gate" ELSE "starting") /\ after' = "gate"
            /\ UNCHANGED <<picture, hold, sound>>
       [] order.do = "stop" ->
            /\ session' = none /\ hold' = TRUE /\ sound' = 0 /\ end' = FALSE
            /\ IF order.turn = turn THEN passage' = 0 /\ paused' = FALSE ELSE UNCHANGED <<passage, paused>>
            /\ UNCHANGED <<turn, notice, pc, after>>
       [] OTHER -> UNCHANGED <<picture, hold, sound, session, pc, after>>
  /\ UNCHANGED <<retried, out, deaths, eyes, hushed, lane, slow, box, face, wish, acts>>

Begin ==           \* Worker::begin, up to start_output
  /\ pc = "begin"
  /\ hold' = TRUE /\ sound' = 0 /\ end' = FALSE /\ retried' = FALSE
  /\ pc' = "speak" /\ after' = IF session.held THEN "loop" ELSE "gate"
  /\ UNCHANGED <<turn, passage, paused, notice, inbox, session, out, deaths, eyes, hushed, lane, slow, box, face, wish, acts>>

Speaks(all) ==     \* Worker::speak: all of the text, or a part of it
  /\ sound' = session.turn /\ end' = all /\ session' = [session EXCEPT !.ended = all]
  /\ UNCHANGED <<turn, passage, paused, notice>>

FirstWords ==      \* Worker::speak while the output starts
  /\ pc = "speak"
  /\ Speaks(TRUE) \/ Speaks(FALSE)
  /\ pc' = IF Running THEN after ELSE "starting"
  /\ UNCHANGED <<hold, inbox, retried, after, out, deaths, eyes, hushed, lane, slow, box, face, wish, acts>>

Starts(result) ==  \* Worker::start_output; an output that hangs takes neither step
  /\ pc = "starting" /\ out # "lost"
  /\ out' = result /\ pc' = after
  /\ retried' = (retried /\ result # "on")    \* one that takes sound may die, and be opened again, once more
  /\ UNCHANGED <<picture, hold, sound, inbox, session, after, deaths, eyes, hushed, lane, slow, box, face, wish, acts>>

GivesUpStarting ==
  /\ pc = "starting" /\ StartHasLimit
  /\ out' = "lost" /\ pc' = after
  /\ UNCHANGED <<picture, hold, sound, inbox, session, retried, after, deaths, eyes, hushed, lane, slow, box, face, wish, acts>>

LostComesBack ==   \* the output that hung is there after all, and is stopped
  /\ out = "lost" /\ out' = "off"
  /\ UNCHANGED <<picture, hold, sound, inbox, worker, deaths, eyes, hushed, lane, slow, box, face, wish, acts>>

Gate ==            \* Worker::let_out
  /\ pc = "gate" /\ after' = "loop"
  /\ pc' = IF after = "starting" /\ ~Running THEN "starting" ELSE "loop"
  /\ hold' = IF GateUnderLock THEN turn # session.turn \/ paused ELSE FALSE
  /\ UNCHANGED <<picture, sound, inbox, session, retried, out, deaths, eyes, hushed, lane, slow, box, face, wish, acts>>

MoreWords ==       \* Worker::speak, later sentences
  /\ pc = "loop" /\ session.turn # 0 /\ ~session.held /\ ~session.ended /\ sound = 0
  /\ Speaks(TRUE) \/ Speaks(FALSE)
  /\ UNCHANGED <<hold, inbox, pc, retried, after, out, deaths, eyes, hushed, lane, slow, box, face, wish, acts>>

End(failed) ==     \* Worker::end and Worker::fail
  /\ session' = none /\ hold' = TRUE /\ sound' = 0 /\ end' = FALSE
  /\ IF session.turn = turn
       THEN passage' = 0 /\ paused' = (EndKeepsPaused /\ paused) /\ notice' = (notice \/ failed)
       ELSE UNCHANGED <<passage, paused, notice>>
  /\ UNCHANGED turn

RunsOut ==         \* Queue::fill: the output has taken every sample that was written
  /\ Audible /\ sound' = 0
  /\ UNCHANGED <<picture, hold, inbox, worker, out, deaths, eyes, hushed, lane, slow, box, face, wish, acts>>

AllHeard == end /\ sound = 0

Finished ==        \* Worker::watch: the last sample was heard
  /\ pc = "loop" /\ session.turn # 0 /\ ~session.held /\ ~session.paused /\ AllHeard
  /\ End(FALSE)
  /\ UNCHANGED <<inbox, pc, retried, after, out, deaths, eyes, hushed, lane, slow, box, face, wish, acts>>

HeldTooLong ==     \* Worker::watch: the key stayed down for more than 4 seconds
  /\ pc = "loop" /\ session.held
  /\ End(FALSE)
  /\ UNCHANGED <<inbox, pc, retried, after, out, deaths, eyes, hushed, lane, slow, box, face, wish, acts>>

NoSound ==         \* Worker::watch: the output asked for nothing for too long
  /\ pc = "loop" /\ session.turn # 0 /\ ~session.held /\ ~session.paused /\ out # "on" /\ ~AllHeard
  /\ IF retried
       THEN End(TRUE) /\ out' = (IF out = "lost" THEN out ELSE "off") /\ UNCHANGED <<pc, after, retried>>
       ELSE /\ retried' = TRUE /\ after' = "loop"
            /\ pc' = IF out = "lost" THEN "loop" ELSE "starting"
            /\ out' = (IF out = "lost" THEN out ELSE "off")
            /\ UNCHANGED <<picture, hold, sound, session>>
  /\ UNCHANGED <<inbox, deaths, eyes, hushed, lane, slow, box, face, wish, acts>>

Rests ==           \* Worker::watch: nothing to play for a while
  /\ pc = "loop" /\ (session.turn = 0 \/ session.paused) /\ out \in {"on", "dead"}
  /\ out' = "off"
  /\ UNCHANGED <<picture, hold, sound, inbox, worker, deaths, eyes, hushed, lane, slow, box, face, wish, acts>>

(* ---- what happens around the app ---- *)

OutputDies ==
  /\ out = "on" /\ deaths < MaxDeaths
  /\ out' = "dead" /\ deaths' = deaths + 1
  /\ UNCHANGED <<picture, hold, sound, inbox, worker, eyes, hushed, lane, slow, box, face, wish, acts>>

Window ==          \* face.rs: it starts, ends, crashes or hangs, and nothing here waits for it
  /\ \/ face = "off" /\ face' = "on"
     \/ face = "on" /\ face' \in {"off", "hung"}
     \/ face = "hung" /\ face' = "off"
  /\ UNCHANGED <<picture, hold, sound, inbox, worker, out, deaths, eyes, hushed, lane, slow, box, wish, acts>>

VoiceThread ==
  \/ Take \/ Begin \/ FirstWords \/ Gate \/ MoreWords \/ Finished \/ NoSound \/ GivesUpStarting

Next ==
  \/ Escape \/ KeyDown \/ Tap \/ SeenSomethingElse \/ SeenNothingNew \/ SeenTooLate
  \/ ReadCommand \/ PauseCommand \/ ResumeCommand \/ More \/ MoreWasTooLate
  \/ SlowWish \/ SlowFound \/ SlowNothing \/ PointerDown \/ PointerUp
  \/ VoiceThread \/ Starts("on") \/ Starts("off") \/ HeldTooLong \/ Rests \/ LostComesBack
  \/ RunsOut \/ OutputDies \/ Window

(* The voice thread goes on by itself. Nothing promises that the output ever
   starts, that another app answers, or that the window program lives. *)
Spec == Init /\ [][Next]_vars /\ WF_vars(VoiceThread) /\ WF_vars(MoreWasTooLate)

(* ---- the promise ---- *)

\* Escape, a tap or Pause silences it at once, and nothing that was on its way starts again.
Silence == wish = "silence" => ~Audible

\* No sound while it says that it is idle or paused. An older reading sounds
\* only until the voice thread takes the order for the new one.
OnItsWay == pc = "begin" \/ \E i \in 1..Len(inbox): inbox[i] = [do |-> "read", turn |-> turn]
SaysSo == Audible => Says /\ (sound = turn \/ OnItsWay)

\* When it says that it reads, there is sound soon, or it stops saying so.
Honest == Says ~> (Audible \/ ~Says)
=============================================================================
