"""Input on the X display in $DISPLAY through XTest.

    move X Y | click X Y [BUTTON] | drag X1 Y1 X2 Y2 | key COMBO... | type TEXT
"""
import ctypes as C
import os
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from mapped import windows

x = C.CDLL("libX11.so.6")
t = C.CDLL("libXtst.so.6")
x.XOpenDisplay.restype = C.c_void_p
x.XFlush.argtypes = [C.c_void_p]
x.XSync.argtypes = [C.c_void_p, C.c_int]
x.XStringToKeysym.restype = C.c_ulong
x.XStringToKeysym.argtypes = [C.c_char_p]
x.XKeysymToKeycode.restype = C.c_ubyte
x.XKeysymToKeycode.argtypes = [C.c_void_p, C.c_ulong]
x.XkbKeycodeToKeysym.restype = C.c_ulong
x.XkbKeycodeToKeysym.argtypes = [C.c_void_p, C.c_ubyte, C.c_int, C.c_int]
x.XDisplayKeycodes.argtypes = [C.c_void_p, C.POINTER(C.c_int), C.POINTER(C.c_int)]
x.XGetKeyboardMapping.restype = C.POINTER(C.c_ulong)
x.XGetKeyboardMapping.argtypes = [C.c_void_p, C.c_ubyte, C.c_int, C.POINTER(C.c_int)]
x.XChangeKeyboardMapping.argtypes = [C.c_void_p, C.c_int, C.c_int, C.POINTER(C.c_ulong), C.c_int]
x.XFree.argtypes = [C.c_void_p]
x.XSetInputFocus.argtypes = [C.c_void_p, C.c_ulong, C.c_int, C.c_ulong]
t.XTestFakeMotionEvent.argtypes = [C.c_void_p, C.c_int, C.c_int, C.c_int, C.c_ulong]
t.XTestFakeButtonEvent.argtypes = [C.c_void_p, C.c_uint, C.c_int, C.c_ulong]
t.XTestFakeKeyEvent.argtypes = [C.c_void_p, C.c_uint, C.c_int, C.c_ulong]

ALIASES = {"ctrl": "Control_L", "control": "Control_L", "shift": "Shift_L", "alt": "Alt_L",
           "meta": "Meta_L", "super": "Super_L", "win": "Super_L", "enter": "Return",
           "esc": "Escape", "space": "space", "tab": "Tab", "backspace": "BackSpace"}
CHARS = {"\n": "Return", "\t": "Tab"}

d = x.XOpenDisplay(None)
if not d:
    sys.exit("xin: cannot open the display")
spare = None


def fail(message):
    sys.exit(f"xin: {message}")


def sync():
    x.XSync(d, 0)


def char_keysym(c):
    if c in CHARS:
        return x.XStringToKeysym(CHARS[c].encode())
    return ord(c) if 0x20 <= ord(c) <= 0xFF else 0x1000000 + ord(c)


def name_keysym(name):
    sym = x.XStringToKeysym(ALIASES.get(name.lower(), name).encode())
    if not sym and len(name) == 1:
        sym = char_keysym(name)
    if not sym:
        fail(f"unknown key {name!r}")
    return sym


def free_keycode():
    low, high, per = C.c_int(), C.c_int(), C.c_int()
    x.XDisplayKeycodes(d, C.byref(low), C.byref(high))
    count = high.value - low.value + 1
    syms = x.XGetKeyboardMapping(d, low.value, count, C.byref(per))
    try:
        for i in range(count - 1, -1, -1):
            if not any(syms[i * per.value + j] for j in range(per.value)):
                return low.value + i
    finally:
        x.XFree(syms)
    fail("no spare keycode")


def keycode(sym):
    global spare
    code = x.XKeysymToKeycode(d, sym)
    if code:
        return code, x.XkbKeycodeToKeysym(d, code, 0, 0) != sym
    spare = spare or free_keycode()
    x.XChangeKeyboardMapping(d, spare, 2, (C.c_ulong * 2)(sym, sym), 1)
    sync()
    time.sleep(0.1)
    return spare, False


def focus():
    found = windows(d)
    if not found:
        fail("no window to type into")
    x.XSetInputFocus(d, found[-1], 1, 0)
    sync()


def press(syms):
    codes = []
    for sym in syms:
        code, shift = keycode(sym)
        if shift:
            codes.append(x.XKeysymToKeycode(d, x.XStringToKeysym(b"Shift_L")))
        codes.append(code)
    for code in codes:
        t.XTestFakeKeyEvent(d, code, 1, 0)
    for code in reversed(codes):
        t.XTestFakeKeyEvent(d, code, 0, 0)
    sync()
    time.sleep(0.04)


def move(px, py):
    t.XTestFakeMotionEvent(d, -1, px, py, 0)
    sync()
    time.sleep(0.05)


def button(b, down):
    t.XTestFakeButtonEvent(d, b, down, 0)
    sync()
    time.sleep(0.05)


def ints(args, n):
    if len(args) != n:
        fail(f"expected {n} numbers, got {args}")
    try:
        return [int(a) for a in args]
    except ValueError:
        fail(f"not numbers: {args}")


def main(cmd, args):
    if cmd == "move":
        move(*ints(args, 2))
    elif cmd == "click":
        px, py, b = ints(args if len(args) == 3 else args + ["1"], 3)
        move(px, py)
        button(b, 1)
        button(b, 0)
    elif cmd == "drag":
        x1, y1, x2, y2 = ints(args, 4)
        move(x1, y1)
        button(1, 1)
        for i in range(1, 11):
            move(x1 + (x2 - x1) * i // 10, y1 + (y2 - y1) * i // 10)
        button(1, 0)
    elif cmd == "key":
        focus()
        for combo in args:
            press([name_keysym(n) for n in combo.split("+")])
    elif cmd == "type":
        focus()
        for c in " ".join(args):
            press([char_keysym(c)])
    else:
        fail(f"unknown command {cmd!r}")


if __name__ == "__main__":
    if len(sys.argv) < 2:
        fail(__doc__.strip())
    main(sys.argv[1], sys.argv[2:])
