#!/usr/bin/env python3
"""Keyboard teleop for a Lite 6 through the XoQ bridge (cartesian velocity, mode 5).

Run `xarm-bridge-client <server-id>` first, then:  python teleop_keyboard.py [ip]

  w/s  +x/-x     a/d  +y/-y     r/f  +z/-z
  q/e  yaw +/-   t/g  pitch +/- y/h roll +/-
  o / c  gripper open / close     [ / ]  slower / faster
  space  stop    x  quit (arm is left in a safe stopped state)

Safety: every velocity command carries a short `duration`, so if the network
drops or this script dies, the arm stops by itself within DURATION seconds.
"""
import curses, sys, time
from xarm.wrapper import XArmAPI

IP = sys.argv[1] if len(sys.argv) > 1 else "127.0.0.1"
HZ = 30
DURATION = 0.2          # s — arm auto-stops if no new command arrives
KEY_HOLD = 0.12         # s — treat key as still held for this long (terminal repeat gaps)

LIN = {"w": (0, 1), "s": (0, -1), "a": (1, 1), "d": (1, -1), "r": (2, 1), "f": (2, -1)}
ROT = {"y": (3, 1), "h": (3, -1), "t": (4, 1), "g": (4, -1), "q": (5, 1), "e": (5, -1)}


def main(scr):
    curses.cbreak(); scr.nodelay(True); scr.keypad(True)
    arm = XArmAPI(IP, is_radian=False)
    arm.clean_warn(); arm.clean_error()
    arm.motion_enable(True)
    arm.set_mode(5); arm.set_state(0)
    time.sleep(0.5)
    lin_speed, rot_speed = 50.0, 15.0     # mm/s, deg/s
    last_key, last_t = None, 0.0
    try:
        while True:
            t0 = time.time()
            k = scr.getch()
            while k != -1:  # drain buffer, keep newest
                ch = chr(k) if 0 <= k < 256 else ""
                if ch == "x":
                    return
                if ch == " ":
                    last_key = None
                elif ch == "[":
                    lin_speed = max(5, lin_speed / 1.5); rot_speed = max(2, rot_speed / 1.5)
                elif ch == "]":
                    lin_speed = min(200, lin_speed * 1.5); rot_speed = min(45, rot_speed * 1.5)
                elif ch == "o":
                    arm.open_lite6_gripper()
                elif ch == "c":
                    arm.close_lite6_gripper()
                elif ch in LIN or ch in ROT:
                    last_key, last_t = ch, t0
                k = scr.getch()

            v = [0.0] * 6
            if last_key and t0 - last_t < KEY_HOLD:
                if last_key in LIN:
                    i, s = LIN[last_key]; v[i] = s * lin_speed
                else:
                    i, s = ROT[last_key]; v[i] = s * rot_speed
            arm.vc_set_cartesian_velocity(v, duration=DURATION)

            _, pose = arm.get_position()
            scr.erase()
            scr.addstr(0, 0, __doc__.split("Safety")[0])
            scr.addstr(14, 0, f"lin {lin_speed:5.1f} mm/s  rot {rot_speed:4.1f} deg/s   cmd {['%.0f' % x for x in v]}")
            scr.addstr(15, 0, f"pose {['%.1f' % p for p in pose] if pose else '?'}   state {arm.state} err {arm.error_code} warn {arm.warn_code}")
            scr.refresh()
            time.sleep(max(0, 1 / HZ - (time.time() - t0)))
    finally:
        arm.vc_set_cartesian_velocity([0] * 6)
        arm.set_state(4)  # stop
        arm.disconnect()


if __name__ == "__main__":
    curses.wrapper(main)
