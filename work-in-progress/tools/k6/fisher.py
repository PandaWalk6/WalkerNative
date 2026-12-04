"""(K6) fisher.py a n b m: one-sided Fisher exact p that group 1 (a of n) has a HIGHER rate than group 2 (b of m).
No scipy on this PC: hypergeometric tail with math.comb. Also prints the two-sided p (sum of tables no likelier)."""
import sys
from math import comb


def main():
    a, n, b, m = (int(v) for v in sys.argv[1:5])
    N, K = n + m, a + b
    pr = lambda x: comb(K, x) * comb(N - K, n - x) / comb(N, n)
    lo, hi = max(0, K - m), min(K, n)
    one = sum(pr(x) for x in range(a, hi + 1))
    p0 = pr(a)
    two = sum(pr(x) for x in range(lo, hi + 1) if pr(x) <= p0 * (1 + 1e-9))
    print('%d/%d (%.1f %%) against %d/%d (%.1f %%): one-sided p = %.3g, two-sided p = %.3g' % (
        a, n, 100.0 * a / n, b, m, 100.0 * b / m, one, min(1.0, two)))


if __name__ == '__main__':
    main()
