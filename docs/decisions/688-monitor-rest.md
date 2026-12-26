# 688: a slow cursor write does not end the last check before a session

Issue: #688. The agent took each choice below alone. The maintainer can
overrule each entry.

## 688.1 Correct the loop, not the wait of the test

- **Status**: proposed.
- **Chosen**: the correction is in `coor agent run`. The 10 s wait of the test
  `a_hold_behind_other_messages_starts_no_session_and_keeps_each_of_them`
  stays.
- **Why**: the issue says that no session started. The log of the failed run
  shows `session start` directly after message 1, and the HOLD (message 31)
  about 1 s later. The loop then ended, so no longer wait can make that run
  green. The test found the case that decision 561.2 names as "not covered".
- **Dropped**: a longer wait in the test. It hides nothing here, but it also
  corrects nothing.

## 688.2 The quiet time counts only while the monitor waits for a frame

- **Status**: proposed. It replaces the "not covered" case of the slow cursor
  write in 561.2.
- **Chosen**: the monitor has a shared signal, `monitor::Rest`. It shows
  "works" from the receipt of a frame to the end of its work (the line, the
  cursor write, a gap, a poll answer), and during a catch-up. `settle_for`
  ends when the monitor was at rest for 250 ms, or after 5 s in total.
- **Why**: a cursor write is not a pause of the stream. The next frame can be
  a HOLD that the broker sent before. The signal also covers messages for
  other agents: they give no line, but each one writes the cursor.
- **Cost**: usually none. The wait is longer only while the monitor works, and
  never more than the 5 s of before.
- **Not covered**: cursor writes that need more than 5 s in total before the
  HOLD. The session then starts, and the hold pauses the loop after it, as
  before.
- **Dropped**: a longer quiet time. Each session start then waits longer, and a
  slower disk gives the same fault again.
- **Dropped**: a new event to the loop after each frame. The channel is a
  rendezvous: the monitor would wait for the loop one more time for each
  message, also while a session runs.
