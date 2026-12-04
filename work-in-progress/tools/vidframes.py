"""Pull frames out of a video: every Nth frame as PNG plus a contact sheet. Usage: vidframes.py <video> <outdir> [step]"""
import os
import sys
import cv2

video, out = sys.argv[1], sys.argv[2]
step = int(sys.argv[3]) if len(sys.argv) > 3 else 6
os.makedirs(out, exist_ok=True)
cap = cv2.VideoCapture(video)
fps = cap.get(cv2.CAP_PROP_FPS)
n = int(cap.get(cv2.CAP_PROP_FRAME_COUNT))
w = int(cap.get(cv2.CAP_PROP_FRAME_WIDTH))
h = int(cap.get(cv2.CAP_PROP_FRAME_HEIGHT))
print('fps %.2f, frames %d, %dx%d, %.1f s' % (fps, n, w, h, n / fps if fps else 0))
thumbs = []
i = 0
kept = 0
while True:
    ok, frame = cap.read()
    if not ok:
        break
    if i % step == 0:
        cv2.imwrite(os.path.join(out, 'f%04d.png' % i), frame)
        t = cv2.resize(frame, (480, int(480 * h / w)))
        cv2.putText(t, 'f%d %.2fs' % (i, i / fps if fps else 0), (6, 18), cv2.FONT_HERSHEY_SIMPLEX, 0.5, (0, 255, 255), 1)
        thumbs.append(t)
        kept += 1
    i += 1
print('read %d frames, kept %d' % (i, kept))
cols = 4
rows = []
for r in range(0, len(thumbs), cols):
    row = thumbs[r:r + cols]
    while len(row) < cols:
        row.append(row[0] * 0)
    rows.append(cv2.hconcat(row))
sheet_no = 0
per = 4
for r in range(0, len(rows), per):
    cv2.imwrite(os.path.join(out, 'sheet%d.png' % sheet_no), cv2.vconcat(rows[r:r + per]))
    sheet_no += 1
print('sheets %d' % sheet_no)
