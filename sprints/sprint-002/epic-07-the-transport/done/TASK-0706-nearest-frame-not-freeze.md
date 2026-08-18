---
id: TASK-0706
title: Show the nearest frame so a slow source stutters instead of freezing
epic: EP-07
work: S
eye: RUN
owner: agent
---

# TASK-0706 — Show the nearest frame so a slow source stutters instead of freezing

## Why

**The phone capture plays a couple of frames and then the picture dies.** The user
found it on 2026-08-18: *"solo en preview del editor se reproduce un par de frames
el video del telefono y se queda colgado, si lo detengo y voy manualmente frame a
frame los frames se ven bien"*. The export of the same file is clean.

`FrameCache::frame_at` answers the EXACT frame number or nothing. That is right for
an export and wrong for a window: when a source decodes slower than it plays, the
playhead runs away from the frames in memory, the exact number is never there
again, and nothing replaces the last texture. **The playhead keeps moving and the
picture is dead.**

`sprints/sprints.md` already stated the contract this broke:

> Frame timing. The preview drops frames and stays usable. The export must not.

**Measured on 2026-08-18**, walking 300 frames of `media/video-4.mp4` at 30 fps:

| lookup | frames shown of 300 | worst run of blanks |
|---|---|---|
| `frame_at`, exact only | **16** | 31 |
| `frame_near`, nearest held | **291** | 9 |

## 🔴 Why the phone file is slow, measured and not guessed

One run of 12 frames costs **341 ms** and covers **400 ms** of video. There is no
lead to build: the decode is barely faster than the playback it feeds.

⛔ **A smaller decode does NOT fix it, and it was measured.** The same run scaled to
540x960 inside ffmpeg costs **312 ms** against 341. The cost is decoding H.264 at
1080x1920, not the scaling and not the pixel transfer. **A proxy has to be a
separate file, made ahead of time.** `docs/BACKLOG.md` holds proxies.

⚠️ **So this task does not make the phone capture play smoothly.** It makes it
stutter instead of dying, which is what the contract asks for. Smooth playback of a
slow source needs proxies, and no task owns them yet.

## What to do

1. Add `FrameCache::frame_near`. It answers the exact frame, or the nearest one
   held, with the number it sits on so a caller can tell them apart.
2. Prefer the newest frame AT OR BEFORE the position. Video runs forward: a late
   picture is late, and an early one is the wrong picture.
3. Use it in `crates/app/src/preview.rs`, and upload a texture only when the frame
   on screen actually changed. One phone frame is 8,3 MB.
4. Keep asking for the real frame while it can still arrive, and stop asking past
   the end of the file. `TASK-0705` owns that rule.
5. Leave the export alone. It never reads this cache.

## Done when

- **Artifact checked: the running window.** The user plays the phone clip in the
  preview.
- The user looks at it and writes a verdict. Copy their words, never invent them.
- The picture keeps moving for the whole clip. It may stutter; it must not stop.
- A test proves a stand-in is used when the exact frame is missing, and that the
  exact frame wins whenever it is here.
- `cargo test --workspace` is green, and clippy reports nothing.

## Not covered

- **No proxies, so no smooth playback of a 1080x1920 phone capture.** The numbers
  above say why, and `docs/BACKLOG.md` holds the item.
- No change to the export. It must keep answering the exact frame or failing.
- No frame interpolation and no dropping the audio to match.
