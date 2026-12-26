------------------------------- MODULE Copies -------------------------------
(* Opening the app twice at once, or while it quits: app.rs run, line.rs open.
   Two copies that both take the key would read everything twice.
   HasLock is the guard in the code; check.sh turns it off once. *)
EXTENDS Naturals, FiniteSets

CONSTANTS
  Copies,
  MaxOpens, MaxEnds,   \* how often the user opens it, and how often a copy quits or crashes
  HasLock              \* line.rs open: a file lock that macOS frees when the copy ends

VARIABLES
  at,       \* where each copy is
  lock,     \* the copy that holds the lock file, or "nobody"
  socket,   \* the copy whose socket the file control.sock is, or "nobody"
  opens, ends

vars == <<at, lock, socket, opens, ends>>
Go(c, place) == at' = [at EXCEPT ![c] = place]
Running == {c \in Copies: at[c] \in {"running", "quitting"}}

Init ==
  /\ at = [c \in Copies |-> "closed"] /\ lock = "nobody" /\ socket = "nobody"
  /\ opens = 0 /\ ends = 0

Open(c) ==
  /\ at[c] = "closed" /\ opens < MaxOpens /\ opens' = opens + 1
  /\ Go(c, IF HasLock THEN "locking" ELSE "asking")
  /\ UNCHANGED <<lock, socket, ends>>

Lock(c) ==
  /\ at[c] = "locking"
  /\ IF lock = "nobody"
       THEN lock' = c /\ Go(c, "clearing")
       ELSE Go(c, "asking") /\ UNCHANGED lock
  /\ UNCHANGED <<socket, opens, ends>>

\* The copy that runs opens its settings, and this one ends. Without the lock
\* a copy that was about to end answered as well.
Ask(c) ==
  /\ at[c] = "asking"
  /\ LET answers == socket # "nobody" /\ at[socket] \in (IF HasLock THEN {"running"} ELSE {"running", "quitting"}) IN
     Go(c, IF answers THEN "closed" ELSE IF HasLock THEN "locking" ELSE "clearing")
  /\ UNCHANGED <<lock, socket, opens, ends>>

Clear(c) ==
  /\ at[c] = "clearing" /\ Go(c, "binding") /\ socket' = "nobody"
  /\ UNCHANGED <<lock, opens, ends>>

Bind(c) ==
  /\ at[c] = "binding"
  /\ IF socket = "nobody"
       THEN socket' = c /\ Go(c, "running") /\ UNCHANGED lock
       ELSE Go(c, "closed") /\ UNCHANGED socket /\ lock' = (IF lock = c THEN "nobody" ELSE lock)
  /\ UNCHANGED <<opens, ends>>

Quit(c) ==
  /\ at[c] = "running" /\ ends < MaxEnds /\ ends' = ends + 1
  /\ Go(c, "quitting")
  /\ UNCHANGED <<lock, socket, opens>>

\* At the end of quitting, or in a crash at any point.
Gone(c) ==
  /\ at[c] = "quitting" \/ (at[c] \notin {"closed", "quitting"} /\ ends < MaxEnds)
  /\ ends' = IF at[c] = "quitting" THEN ends ELSE ends + 1
  /\ Go(c, "closed") /\ lock' = (IF lock = c THEN "nobody" ELSE lock)
  /\ UNCHANGED <<socket, opens>>

Steps(c) == Lock(c) \/ Ask(c) \/ Clear(c) \/ Bind(c) \/ (at[c] = "quitting" /\ Gone(c))
Next == \E c \in Copies: Open(c) \/ Steps(c) \/ Quit(c) \/ Gone(c)
Spec == Init /\ [][Next]_vars /\ \A c \in Copies: WF_vars(Steps(c))

\* Only one copy ever takes the key.
One == Cardinality(Running) <= 1

\* Whoever opens it finds it running afterwards, unless it was quit or crashed since.
Opens == \A c \in Copies, n \in 0..MaxEnds:
  (at[c] # "closed" /\ at[c] # "quitting" /\ ends = n) ~> ((\E x \in Copies: at[x] = "running") \/ ends # n)
=============================================================================
