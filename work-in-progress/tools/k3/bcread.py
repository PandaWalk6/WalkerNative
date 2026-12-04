# K3: the BCPack check's lines in a run's log (VICTORY_BCPACK_CHECK).
#   python bcread.py <label>      last totals per reading, and the disagreeing requests
import sys, re
R = 'E:/crash/victory-scarlett-5080-runs/'
label = sys.argv[1]
text = open(R + 'bench-%s/stderr.log' % label, encoding='utf-8', errors='replace').read().splitlines()
last = {}
for l in text:
    if 'BCPack check (VICTORY_BCPACK_CHECK)' in l:
        m = re.search(r'reading="?([^"]+?)"? requests=', l) or re.search(r'reading=(\S+)', l)
        last[m.group(1)] = l
    elif 'readings disagree' in l:
        print('DISAGREE', l[l.find('bc='):][:600])
for k, l in last.items():
    f = dict(re.findall(r'(\w+)=(\d+)', l))
    print('%-34s req=%s blocks=%s fmt[1,3,4,5,6,7]=%s,%s,%s,%s,%s,%s disagreeing=%s | failed=%s diff_req=%s diff_blocks=%s all_taken=%s left_bytes=%s | bc7 dict %s bad %s, other %s bad %s' % (
        k, f.get('requests'), f.get('blocks'), f.get('bc1'), f.get('bc3'), f.get('bc4'), f.get('bc5'), f.get('bc6'), f.get('bc7'), f.get('disagreeing'),
        f.get('failed'), f.get('differing_requests'), f.get('differing_blocks'), f.get('all_input_taken'), f.get('left_bytes'),
        f.get('bc7_dictionary_blocks'), f.get('bc7_dictionary_bad_anchors'), f.get('bc7_other_blocks'), f.get('bc7_other_bad_anchors')))
