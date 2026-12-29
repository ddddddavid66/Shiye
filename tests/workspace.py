"""Send mouse input only on the test runner's private display."""
import ctypes as ct
import os
import sys
import time

assert os.environ["DISPLAY"] == os.environ["SHIYE_ISOLATED_DISPLAY"]
xlib = ct.CDLL("libX11.so.6")
xt = ct.CDLL("libXtst.so.6")
xlib.XOpenDisplay.restype = ct.c_void_p
display = ct.c_void_p(xlib.XOpenDisplay(None))
assert display

def sync():
    xlib.XSync(display, False)
    time.sleep(0.035)

def move(x, y):
    xt.XTestFakeMotionEvent(display, -1, x, y, 0)
    sync()

action = sys.argv[1]
x, y, dx, dy = map(int, sys.argv[2:])
button = 3 if action == "menu" else 1
move(x, y)
xt.XTestFakeButtonEvent(display, button, 1, 0)
sync()
if action == "leave":
    move(x + 420, y)
if action not in ("menu", "click"):
    for step in range(1, 7):
        move(x + dx * step // 6, y + dy * step // 6)
    if action == "escape":
        for down in [1, 0]:
            xt.XTestFakeKeyEvent(display, 9, down, 0)
            sync()
    time.sleep(0.1)
xt.XTestFakeButtonEvent(display, button, 0, 0)
sync()
