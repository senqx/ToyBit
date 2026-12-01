#!/usr/bin/env python3
"""
Renders a real asciinema .cast recording (scripts/demo_session.cast) into an
MP4. Unlike an earlier version of this video, nothing about the terminal
content is simulated or hand-drawn: scripts/demo_session.cast was produced
by `asciinema rec` actually running scripts/recorded_session.sh (which only
invokes the real, compiled toybit binary) under a real pty. The real bytes
the terminal received -- including real ANSI color codes the CLI itself
emits -- are replayed here through `pyte`, a real VT100/ANSI terminal
emulator, and each resulting screen state is rasterized to a PNG frame with
PIL, then encoded to video with ffmpeg. The only "rendering" happening here
is turning an already-real terminal screen buffer into pixels; no command,
no output, and no color was invented for this video.
"""
import json
import os
import pyte
from PIL import Image, ImageDraw, ImageFont

FONT_PATH = "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf"
FONT_BOLD_PATH = "/usr/share/fonts/truetype/dejavu/DejaVuSansMono-Bold.ttf"
CHAR_W = 10
CHAR_H = 20
FONT_SIZE = 16
MARGIN_X = 20
MARGIN_TOP = 50
WINDOW_CHROME_H = 40
FPS = 30
# Gaps in the recording were sped up (sleeps scaled down) to fit the
# environment's per-command time limits while recording. STRETCH restores a
# comfortable viewing pace -- it only changes how long each already-real
# screen state is HELD on screen, never what was typed or printed.
STRETCH = 3.2

# 16-color ANSI palette (standard xterm-ish colors), matching what a real
# terminal emulator would use to render the SGR codes toybit emits.
PALETTE = {
    "black": (30, 30, 30), "red": (205, 49, 49), "green": (13, 188, 121),
    "brown": (229, 229, 16), "blue": (36, 114, 200), "magenta": (188, 63, 188),
    "cyan": (17, 168, 205), "white": (229, 229, 229),
    "brightblack": (102, 102, 102), "brightred": (241, 76, 76),
    "brightgreen": (35, 209, 139), "brightbrown": (245, 245, 67),
    "brightblue": (59, 142, 234), "brightmagenta": (214, 112, 214),
    "brightcyan": (41, 184, 219), "brightwhite": (255, 255, 255),
    "default": (220, 220, 225),
}
BG_DEFAULT = (18, 18, 23)

font = ImageFont.truetype(FONT_PATH, FONT_SIZE)
font_bold = ImageFont.truetype(FONT_BOLD_PATH, FONT_SIZE)
header_font = ImageFont.truetype(FONT_BOLD_PATH, 16)


def color_for(name, bold, is_fg):
    if name in (None, "default"):
        return PALETTE["default"] if is_fg else BG_DEFAULT
    base = PALETTE.get(name)
    if base is None:
        # pyte can report raw "rgb(...)"/hex; fall back gracefully.
        return PALETTE["default"] if is_fg else BG_DEFAULT
    if is_fg and bold and not name.startswith("bright"):
        bright = PALETTE.get("bright" + name)
        if bright:
            return bright
    return base


def render_screen(screen, cols, rows):
    width = MARGIN_X * 2 + cols * CHAR_W
    height = WINDOW_CHROME_H + MARGIN_TOP - 30 + rows * CHAR_H + 20
    img = Image.new("RGB", (width, height), BG_DEFAULT)
    draw = ImageDraw.Draw(img)

    # window chrome
    draw.rectangle([(0, 0), (width, WINDOW_CHROME_H)], fill=(28, 28, 34))
    for i, c in enumerate([(255, 95, 86), (255, 189, 46), (39, 201, 63)]):
        draw.ellipse([(16 + i * 24, 13), (29 + i * 24, 26)], fill=c)
    title = "toybit — terminal"
    tw = draw.textlength(title, font=header_font)
    draw.text(((width - tw) / 2, 11), title, font=header_font, fill=(170, 170, 180))

    top = WINDOW_CHROME_H + 10
    for y in range(rows):
        row = screen.buffer[y]
        for x in range(cols):
            ch = row[x]
            if ch.bg not in (None, "default"):
                bg = color_for(ch.bg, False, False)
                if bg != BG_DEFAULT:
                    draw.rectangle(
                        [MARGIN_X + x * CHAR_W, top + y * CHAR_H,
                         MARGIN_X + (x + 1) * CHAR_W, top + (y + 1) * CHAR_H],
                        fill=bg,
                    )
            if ch.data and ch.data != " ":
                fg = color_for(ch.fg, ch.bold, True)
                f = font_bold if ch.bold else font
                draw.text((MARGIN_X + x * CHAR_W, top + y * CHAR_H - 2), ch.data, font=f, fill=fg)
    return img


def main():
    project_dir = os.path.join(os.path.dirname(__file__), "..")
    cast_path = os.path.join(project_dir, "scripts", "demo_session.cast")
    frames_dir = "/tmp/toybit_cast_frames"
    os.makedirs(frames_dir, exist_ok=True)
    for f in os.listdir(frames_dir):
        os.remove(os.path.join(frames_dir, f))

    with open(cast_path) as f:
        header = json.loads(f.readline())
        events = [json.loads(line) for line in f if line.strip()]

    cols, rows = header["width"], header["height"]
    screen = pyte.Screen(cols, rows)
    stream = pyte.Stream(screen)

    frame_idx = 0
    last_t = 0.0

    def emit_frames_for_gap(gap_seconds):
        nonlocal frame_idx
        n = max(1, round(gap_seconds * FPS))
        img = render_screen(screen, cols, rows)
        # Encode the PNG once and hard-link/copy the bytes for repeated
        # identical held frames -- re-running PIL's PNG encoder N times for
        # byte-identical output was the main bottleneck when a gap is long.
        first_path = os.path.join(frames_dir, f"frame_{frame_idx:06d}.png")
        img.save(first_path)
        frame_idx += 1
        for _ in range(n - 1):
            dst = os.path.join(frames_dir, f"frame_{frame_idx:06d}.png")
            os.link(first_path, dst)
            frame_idx += 1

    # Hold the very first (empty) frame briefly before anything happens.
    emit_frames_for_gap(0.3)

    # IMPORTANT ordering: for each event, first HOLD the screen state that
    # was already on screen for exactly as long as it really was (the gap
    # leading up to this event), and only THEN feed this event's bytes.
    # Feeding first and holding afterwards (an earlier, buggy version of
    # this script) attributes each screen's hold time to the WRONG state --
    # e.g. a title card would flash by almost instantly while the blank
    # screen that followed it got held for several seconds, because the
    # real gap that belonged to the title card was instead applied after
    # the title had already been cleared.
    for ev in events:
        t, kind, data = ev
        if kind != "o":
            continue
        gap = max(0.0, t - last_t)
        last_t = t
        emit_frames_for_gap(max(gap * STRETCH, 1.0 / FPS))
        stream.feed(data)

    # Hold the final frame (after the very last event was fed) for a few seconds.
    emit_frames_for_gap(3.0)

    print(f"Rendered {frame_idx} frames ({frame_idx / FPS:.1f}s) to {frames_dir}")


if __name__ == "__main__":
    main()
