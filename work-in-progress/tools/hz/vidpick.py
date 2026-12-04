"""(Engineer H, haze study) vidpick.py <video> <out dir> <frame>...: saves the listed video frames as f<NNNN>.png
(seeking; the video is data, read only)."""
import os, sys
import cv2
video, out = sys.argv[1], sys.argv[2]
os.makedirs(out, exist_ok=True)
cap = cv2.VideoCapture(video)
for f in sorted(int(x) for x in sys.argv[3:]):
    cap.set(cv2.CAP_PROP_POS_FRAMES, f)
    ok, frame = cap.read()
    if ok:
        cv2.imwrite(os.path.join(out, 'f%04d.png' % f), frame)
        print('saved', f)
