# 678: coor wrap --headless

Issue: NeoTech/agent-swarm#678. Decided by the issue worker `m3-tnancy`.

## Chosen

- **The same wrapper loop with a different terminal.** `--headless` gives the
  loop a terminal of its own: the output goes to a screen model, and the input
  has only the answers of that terminal. Nudges, direct messages, the deny
  policy and the log are the same code as in a normal wrap.
- **A fixed size of 200x50.** It is the size that docs/wrap.md gives for a tmux
  start. In 80 columns a typed line wraps, and coor can hold its Enter.
- **coor answers three questions of the tool:** the status, the cursor position
  and the device attributes. The pseudo-terminal of Windows asks for the cursor
  position at its start and shows nothing before the answer. Each other
  question gets no answer.
- **`TERM=xterm-256color`.** A service manager sets no `TERM`, or a wrong one.
- **Remote control is on by default, only with `--headless`.** The option is
  `remote_control` of the tool profile (built in for claude:
  `--remote-control`). The name is the agent id, or `remote_control` of
  `[wrap]`. `--no-remote-control` or `remote_control = false` turns it off.
  coor adds nothing when the program words have the option.
- **The words go before the deny rules.** `--disallowedTools` of claude takes
  each word after it.
- **The last screen is the file `wrap/screen.txt`.** A thread writes it at most
  one time each second and at the end, as a new file that moves to the name. So
  a reader never sees a part of a screen. The mode is 0600.
- **A stop ends the process tree.** On Unix coor reads the process table with
  `ps`, because a tool can start a child in its own process group. It sends
  SIGTERM, waits at most 10 seconds and sends SIGKILL. On Windows coor puts
  itself in a Job Object with "kill on close" before the start of the tool:
  each child is a member from its first moment, and the end of coor in any way
  ends them.
- **Exit code 0 after a stop.** A service manager then sees no failure.
- **No channel delivery.** Claude Code shows a warning dialog at each start with
  channels, and a person must accept it. `--headless` with
  `deliver = "channel"` is refused (exit 2) and not changed silently.

## Limits

- **Not proven: remote control of a real claude from the hidden terminal**, and
  its new connection after a network loss. It needs the login of a person. The
  steps are in docs/wrap.md, "Check remote control by hand".
- On Unix, a process that left its parent and its process group before the stop
  is not found. Under systemd, `KillMode=control-group` (the default) ends it.
- `coor agent new --mode wrap` does not make a headless start script.

## Dropped

- **A command that prints the last screen.** The file is enough, and a command
  needs a way to talk to the running coor.
- **An option for the size.** No need is known.
- **A watchdog process as in `coor agent run`.** When coor gets SIGKILL, its
  end of the pseudo-terminal closes, and the system sends SIGHUP to the tool.
