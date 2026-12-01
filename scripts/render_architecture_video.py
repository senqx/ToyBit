#!/usr/bin/env python3
"""
Builds demo_video/toybit_architecture.mp4: a separate, diagram-only video
explaining HOW ToyBit works, visually. Unlike the terminal walkthrough
video, this one isn't a recording of anything running -- it's a sequence
of simple geometric diagrams (boxes, arrows, circles) drawn with PIL,
one scene per core concept: overall architecture, wallets/ECDSA,
transactions/UTXO, blocks/mining, the blockchain itself, and the gossip
network between nodes. Each box label and every claim made matches the
real code (see the comment above each scene for the exact source file).
"""
import os
from PIL import Image, ImageDraw, ImageFont

WIDTH, HEIGHT = 1280, 720
FPS = 30

BG = (16, 17, 22)
TEXT = (230, 231, 235)
TEXT_DIM = (150, 154, 163)
BOX_FILL = (30, 33, 42)
BOX_BORDER = (70, 120, 220)
BOX_BORDER_ALT = (220, 160, 60)
ARROW = (120, 170, 255)
ACCENT_GREEN = (70, 200, 130)
ACCENT_RED = (220, 90, 90)
ACCENT_YELLOW = (230, 190, 90)

FONT_DIR = "/usr/share/fonts/truetype/dejavu/"
F_TITLE = ImageFont.truetype(FONT_DIR + "DejaVuSans-Bold.ttf", 40)
F_SUBTITLE = ImageFont.truetype(FONT_DIR + "DejaVuSans.ttf", 22)
F_BOX = ImageFont.truetype(FONT_DIR + "DejaVuSans-Bold.ttf", 20)
F_BOX_SMALL = ImageFont.truetype(FONT_DIR + "DejaVuSans.ttf", 15)
F_LABEL = ImageFont.truetype(FONT_DIR + "DejaVuSans.ttf", 16)
F_CODE = ImageFont.truetype(FONT_DIR + "DejaVuSansMono.ttf", 14)
F_FOOT = ImageFont.truetype(FONT_DIR + "DejaVuSans.ttf", 14)

frames_dir = "/tmp/toybit_arch_frames"
os.makedirs(frames_dir, exist_ok=True)
for f in os.listdir(frames_dir):
    os.remove(os.path.join(frames_dir, f))
frame_idx = 0


def new_canvas():
    img = Image.new("RGB", (WIDTH, HEIGHT), BG)
    return img, ImageDraw.Draw(img)


def center_text(draw, y, text, font, fill=TEXT):
    w = draw.textlength(text, font=font)
    draw.text(((WIDTH - w) / 2, y), text, font=font, fill=fill)


def wrapped_center(draw, y, lines, font, fill=TEXT_DIM, line_h=26):
    for line in lines:
        center_text(draw, y, line, font, fill)
        y += line_h
    return y


def box(draw, x, y, w, h, title, lines=None, border=BOX_BORDER, fill=BOX_FILL, radius=12):
    draw.rounded_rectangle([x, y, x + w, y + h], radius=radius, fill=fill, outline=border, width=2)
    tw = draw.textlength(title, font=F_BOX)
    draw.text((x + (w - tw) / 2, y + 12), title, font=F_BOX, fill=TEXT)
    if lines:
        ly = y + 42
        for line in lines:
            lw = draw.textlength(line, font=F_BOX_SMALL)
            draw.text((x + (w - lw) / 2, ly), line, font=F_BOX_SMALL, fill=TEXT_DIM)
            ly += 18


def arrow(draw, x1, y1, x2, y2, color=ARROW, width=3, label=None, label_font=F_LABEL):
    draw.line([x1, y1, x2, y2], fill=color, width=width)
    import math
    angle = math.atan2(y2 - y1, x2 - x1)
    ah = 10
    for da in (0.5, -0.5):
        ax = x2 - ah * math.cos(angle - da)
        ay = y2 - ah * math.sin(angle - da)
        draw.line([x2, y2, ax, ay], fill=color, width=width)
    if label:
        mx, my = (x1 + x2) / 2, (y1 + y2) / 2
        lw = draw.textlength(label, font=label_font)
        draw.rectangle([mx - lw / 2 - 4, my - 11, mx + lw / 2 + 4, my + 11], fill=BG)
        draw.text((mx - lw / 2, my - 9), label, font=label_font, fill=TEXT_DIM)


def footer(draw, text):
    w = draw.textlength(text, font=F_FOOT)
    draw.text(((WIDTH - w) / 2, HEIGHT - 34), text, font=F_FOOT, fill=TEXT_DIM)


def save_frame(img, seconds):
    global frame_idx
    n = max(1, round(seconds * FPS))
    path = os.path.join(frames_dir, f"frame_{frame_idx:06d}.png")
    img.save(path)
    frame_idx += 1
    for _ in range(n - 1):
        dst = os.path.join(frames_dir, f"frame_{frame_idx:06d}.png")
        os.link(path, dst)
        frame_idx += 1


# ---------------------------------------------------------------------
# Scene 1: Title
# ---------------------------------------------------------------------
img, d = new_canvas()
center_text(d, 290, "How ToyBit Works", F_TITLE, fill=ACCENT_YELLOW)
wrapped_center(d, 360, [
    "A visual tour of the architecture --",
    "no terminal, just the pieces and how they fit together.",
], F_SUBTITLE)
save_frame(img, 3.5)

# ---------------------------------------------------------------------
# Scene 2: Big picture architecture
# ---------------------------------------------------------------------
img, d = new_canvas()
center_text(d, 40, "The Big Picture", F_TITLE, fill=ACCENT_YELLOW)
footer(d, "src/main.rs ties the CLI, the RPC server, and the blockchain together")

box(d, 60, 150, 260, 90, "CLI / Web UI", ["toybit balance / mine / send", "embedded web console"], border=BOX_BORDER_ALT)
box(d, 420, 150, 260, 90, "JSON-RPC Server", ["hand-rolled over TCP", "src/main.rs"])
box(d, 780, 150, 260, 90, "Blockchain + UTXO", ["src/chain.rs"])

box(d, 420, 320, 260, 90, "Miner", ["single-threaded PoW, no reward", "src/miner.rs"])
box(d, 780, 320, 260, 90, "Gossip Network", ["real TCP, peer-to-peer", "src/network.rs"])

box(d, 60, 460, 260, 90, "Wallet", ["ECDSA keypair", "src/wallet.rs, src/ecdsa.rs"])
box(d, 420, 460, 260, 90, "Transactions", ["UTXO in/out + signature", "src/transaction.rs"])
box(d, 780, 460, 260, 90, "BLAKE2s-256", ["RFC 7693, implemented locally", "src/hash.rs"])

arrow(d, 320, 195, 420, 195, label="RPC call")
arrow(d, 680, 195, 780, 195, label="reads/writes")
arrow(d, 550, 240, 550, 320, label="mines into")
arrow(d, 910, 240, 910, 320, label="broadcasts")
arrow(d, 1040, 320, 1040, 240, label="syncs")
save_frame(img, 6.0)

# ---------------------------------------------------------------------
# Scene 3: Wallets & ECDSA
# ---------------------------------------------------------------------
img, d = new_canvas()
center_text(d, 40, "Wallets: Keys and Addresses", F_TITLE, fill=ACCENT_YELLOW)
footer(d, "src/ecdsa.rs (hand-written secp256k1) + src/wallet.rs")

box(d, 60, 220, 260, 110, "Private Key", ["random 256-bit number", "keep this SECRET"], border=ACCENT_RED)
box(d, 420, 220, 260, 110, "Public Key", ["a point on the secp256k1", "elliptic curve"])
box(d, 780, 220, 260, 110, "Address", ["hash(public key)", "safe to share"], border=ACCENT_GREEN)

arrow(d, 320, 275, 420, 275, label="scalar mult. by G")
arrow(d, 680, 275, 780, 275, label="BLAKE2s-256")

box(d, 350, 420, 580, 140, "Signing a transaction", [
    "sign(message, private_key)  ->  signature",
    "verify(message, signature, public_key)  ->  true/false",
    "",
    "Only the private key holder can produce a valid signature,",
    "but ANYONE can verify it using just the public key.",
], border=BOX_BORDER_ALT)
save_frame(img, 6.5)

# ---------------------------------------------------------------------
# Scene 4: Transactions & UTXO
# ---------------------------------------------------------------------
img, d = new_canvas()
center_text(d, 40, "Transactions: Spending Coins", F_TITLE, fill=ACCENT_YELLOW)
footer(d, "src/transaction.rs -- no scripts, just signatures and amounts")

box(d, 60, 160, 260, 70, "Input", ["UTXO #1 (30 coins)"])
box(d, 60, 260, 260, 70, "Input", ["UTXO #2 (25 coins)"])
box(d, 500, 200, 300, 160, "Transaction", [
    "inputs: [UTXO #1, UTXO #2]",
    "outputs: [...]",
    "signature: signed by sender",
], border=BOX_BORDER_ALT)
box(d, 940, 160, 260, 70, "Output", ["40 coins -> recipient"])
box(d, 940, 260, 260, 70, "Output", ["15 coins -> change"])

arrow(d, 320, 195, 500, 240)
arrow(d, 320, 295, 500, 320)
arrow(d, 800, 240, 940, 195)
arrow(d, 800, 320, 940, 295)

wrapped_center(d, 460, [
    "A transaction is valid only if:",
    "every input UTXO exists, is unspent, and really belongs to the signer,",
    "the signature matches the input's owner, and",
    "the total inputs (55) EXACTLY EQUAL the total outputs (55) -- no fees.",
], F_SUBTITLE, line_h=30)
save_frame(img, 7.0)

# ---------------------------------------------------------------------
# Scene 5: Blocks & Mining
# ---------------------------------------------------------------------
img, d = new_canvas()
center_text(d, 40, "Blocks and Mining", F_TITLE, fill=ACCENT_YELLOW)
footer(d, "src/block.rs + src/miner.rs -- single CPU thread, no GPU")

box(d, 400, 140, 480, 130, "Block Header", [
    "previous block's hash",
    "BLAKE2s transaction-list commitment",
    "nonce  (starts at 0)  +  fixed difficulty (16 bits)",
], border=BOX_BORDER_ALT)

box(d, 150, 340, 300, 90, "nonce += 1", ["try again"])
box(d, 780, 340, 300, 90, "hash(header)", ["compute the block hash"])

arrow(d, 640, 270, 930, 340, label="")
arrow(d, 780, 385, 450, 385, label="not small enough")
arrow(d, 300, 340, 500, 270, label="try again")

box(d, 400, 500, 480, 110, "Does the hash start with enough zero bits?", [
    "NO  -> increment nonce, hash again",
    "YES -> block is valid! broadcast it (mining creates no new coins)",
], border=ACCENT_GREEN)
arrow(d, 930, 385, 640, 500, label="check")
save_frame(img, 6.5)

# ---------------------------------------------------------------------
# Scene 6: The Blockchain (chain of blocks)
# ---------------------------------------------------------------------
img, d = new_canvas()
center_text(d, 40, "The Blockchain: A Hash-Linked Chain", F_TITLE, fill=ACCENT_YELLOW)
footer(d, "src/chain.rs -- each block points to the previous block's hash")

names = ["Genesis\nBlock", "Block 1", "Block 2", "Block 3"]
bw, bh, gap = 200, 120, 110
total_w = len(names) * bw + (len(names) - 1) * gap
x0 = (WIDTH - total_w) // 2
for i, name in enumerate(names):
    x = x0 + i * (bw + gap)
    y = 280
    lines = name.split("\n")
    box(d, x, y, bw, bh, lines[0], lines[1:] if len(lines) > 1 else ["txs + prev_hash"])
    if i > 0:
        arrow(d, x - gap, y + bh / 2, x, y + bh / 2, label="prev_hash")

wrapped_center(d, 470, [
    "Each block's header stores the HASH of the block before it.",
    "Changing any old block would change its hash, breaking every",
    "block that comes after it -- that's what makes the chain tamper-evident.",
], F_SUBTITLE, line_h=30)
save_frame(img, 6.5)

# ---------------------------------------------------------------------
# Scene 6b: Where coins come from
# ---------------------------------------------------------------------
img, d = new_canvas()
center_text(d, 40, "Where Do Coins Come From?", F_TITLE, fill=ACCENT_YELLOW)
footer(d, "src/chain.rs -- genesis allocation is the only coin creation event")

box(d, 490, 180, 300, 110, "Genesis Block", ["one-time allocation", "to a single chosen address"], border=ACCENT_GREEN)
arrow(d, 640, 290, 640, 380, label="only here")
box(d, 350, 400, 580, 150, "Every block after genesis", [
    "mining produces NO reward",
    "there are NO transaction fees",
    "every ordinary transaction must spend exactly",
    "what it creates: total in == total out",
], border=BOX_BORDER_ALT)

wrapped_center(d, 600, [
    "The total coin supply is fixed forever at genesis.",
    "Coins only move between wallets -- they are never created or destroyed again.",
], F_SUBTITLE, line_h=28)
save_frame(img, 6.5)

# ---------------------------------------------------------------------
# Scene 7: Gossip network between nodes
# ---------------------------------------------------------------------
img, d = new_canvas()
center_text(d, 40, "Gossip: How Nodes Stay in Sync", F_TITLE, fill=ACCENT_YELLOW)
footer(d, "src/network.rs -- real TCP sockets between separate OS processes")

box(d, 120, 220, 340, 160, "Node A", ["RPC port 8000", "gossip port 8001", "", "Alice mines a block"], border=BOX_BORDER_ALT)
box(d, 820, 220,340, 160, "Node B", ["RPC port 9000", "gossip port 9001", "", "...receives it over TCP"])

arrow(d, 460, 280, 820, 280, label="broadcast_block()  (TCP)")
arrow(d, 820, 340, 460, 340, label="broadcast_transaction()")

wrapped_center(d, 460, [
    "Every new block or transaction is pushed to connected peers",
    "over a plain TCP socket. Each peer validates it independently",
    "(same rules as a locally-mined block) before re-broadcasting it.",
], F_SUBTITLE, line_h=30)
save_frame(img, 6.5)

# ---------------------------------------------------------------------
# Scene 8: Outro
# ---------------------------------------------------------------------
img, d = new_canvas()
center_text(d, 280, "That's the whole picture", F_TITLE, fill=ACCENT_YELLOW)
wrapped_center(d, 350, [
    "Wallets sign transactions.",
    "Miners bundle transactions into blocks -- for proof-of-work only, not profit.",
    "Nodes gossip blocks to stay in sync.",
    "",
    "See the terminal walkthrough video to watch it run for real.",
], F_SUBTITLE, line_h=28)
save_frame(img, 5.0)

print(f"Rendered {frame_idx} frames ({frame_idx / FPS:.1f}s) to {frames_dir}")
