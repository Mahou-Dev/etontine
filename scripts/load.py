#!/usr/bin/env python3
"""Mesure de charge simple (lecture) contre un serveur de développement après e2e.py.
Relever RATE_LIMIT_PER_MINUTE avant de l'exécuter. Usage : python3 scripts/load.py [URL] [requêtes] [parallélisme]"""
import sys
import time
from concurrent.futures import ThreadPoolExecutor

sys.path.insert(0, __file__.rsplit("/", 1)[0])
import e2e  # noqa: E402

e2e.BASE = sys.argv[1] if len(sys.argv) > 1 else "http://localhost:8080"
TOTAL = int(sys.argv[2]) if len(sys.argv) > 2 else 2000
WORKERS = int(sys.argv[3]) if len(sys.argv) > 3 else 20

token = e2e.login("+221770000001")
tontine = e2e.call("GET", "/api/v1/tontines", token, expect=200)[1][0]["id"]

for name, path in [("tableau de bord", "/api/v1/me/dashboard"), ("mes cotisations", "/api/v1/me/contributions"),
                   ("fonds du groupe", f"/api/v1/tontines/{tontine}/funds"), ("portefeuille", "/api/v1/me/wallet")]:
    def one(_):
        start = time.perf_counter()
        status, _body = e2e.call("GET", path, token)
        return status, (time.perf_counter() - start) * 1000

    began = time.perf_counter()
    with ThreadPoolExecutor(WORKERS) as pool:
        results = list(pool.map(one, range(TOTAL)))
    elapsed = time.perf_counter() - began
    times = sorted(t for _, t in results)
    errors = sum(1 for s, _ in results if s != 200)
    print(f"{name:18} {TOTAL / elapsed:7.0f} req/s  p50 {times[len(times) // 2]:6.1f} ms  "
          f"p95 {times[int(len(times) * .95)]:6.1f} ms  erreurs {errors}")
