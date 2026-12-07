#!/usr/bin/env python3
"""Closed-loop policy inference on the GPU PC, driving the Lite 6 through the XoQ bridge.

    xarm-bridge-client <server-id> &          # arm appears at 127.0.0.1
    python inference_loop.py --camera 0        # local USB cam on the GPU PC
    python inference_loop.py --camera xoq:<camera-server-id>   # cam plugged into the Lenovo

Replace `Policy` with your model (LeRobot ACT/Diffusion/pi0, etc.). The loop:
  observe (joints + gripper + image) -> policy -> safety clamp -> set_servo_angle_j (mode 1)
"""
import argparse, time
import numpy as np
from xarm.wrapper import XArmAPI


class Policy:
    """Stub: hold position. Swap in your model; return 6 joint targets (rad) + gripper (0=open,1=close)."""
    def __init__(self, device="cuda"):
        self.device = device
        # e.g. from lerobot.policies.act.modeling_act import ACTPolicy
        #      self.model = ACTPolicy.from_pretrained("you/your-policy").to(device).eval()

    def __call__(self, obs):
        return np.concatenate([obs["joints"], [obs["gripper"]]])


def open_camera(spec):
    if spec is None:
        return None
    if spec.startswith("xoq:"):
        import xoq_cv2  # pip install xoq-opencv ; server: XoQ camera-server on the Lenovo
        return xoq_cv2.VideoCapture(spec[4:])
    import cv2
    return cv2.VideoCapture(int(spec) if spec.isdigit() else spec)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--ip", default="127.0.0.1")
    ap.add_argument("--hz", type=float, default=30)
    ap.add_argument("--camera", default=None)
    ap.add_argument("--max-step-deg", type=float, default=2.0, help="max joint change per tick")
    ap.add_argument("--seconds", type=float, default=60)
    a = ap.parse_args()

    arm = XArmAPI(a.ip, is_radian=True)
    arm.clean_warn(); arm.clean_error()
    arm.motion_enable(True)
    arm.set_mode(1); arm.set_state(0)       # servo mode: stream joint targets
    time.sleep(0.5)

    cam = open_camera(a.camera)
    policy = Policy()
    max_step = np.deg2rad(a.max_step_deg)
    gripper_closed = 0.0
    dt = 1.0 / a.hz
    t_end = time.time() + a.seconds
    try:
        while time.time() < t_end:
            t0 = time.time()
            if arm.error_code:
                print("arm error", arm.error_code); break
            code, angles = arm.get_servo_angle(is_radian=True)
            if code != 0:
                print("read failed", code); break
            joints = np.asarray(angles[:6])
            obs = {"joints": joints, "gripper": gripper_closed}
            if cam is not None:
                ok, frame = cam.read()
                if ok:
                    obs["image"] = frame

            action = np.asarray(policy(obs), dtype=float)
            target = joints + np.clip(action[:6] - joints, -max_step, max_step)
            arm.set_servo_angle_j(target.tolist(), is_radian=True)

            g = 1.0 if action[6] > 0.5 else 0.0
            if g != gripper_closed:
                (arm.close_lite6_gripper if g else arm.open_lite6_gripper)()
                gripper_closed = g

            lag = time.time() - t0
            if lag > dt:
                print(f"loop overrun {lag*1000:.1f} ms")
            time.sleep(max(0, dt - lag))
    finally:
        arm.set_state(4)
        arm.disconnect()
        if cam is not None:
            cam.release()


if __name__ == "__main__":
    main()
