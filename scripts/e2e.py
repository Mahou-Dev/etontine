#!/usr/bin/env python3
"""Parcours de bout en bout contre un serveur de DÉVELOPPEMENT lancé (données fictives).

Prérequis : `seed-demo` exécuté et OTP_DEV_ECHO=true.  Usage : python3 scripts/e2e.py [URL]
"""
import json
import sys
import urllib.error
import urllib.request
import uuid

BASE = sys.argv[1] if len(sys.argv) > 1 else "http://localhost:8080"
PIN = "274913"


def call(method, path, token=None, body=None, headers=None, expect=None):
    request = urllib.request.Request(BASE + path, method=method, headers=headers or {})
    if token:
        request.add_header("Authorization", f"Bearer {token}")
    data = None
    if body is not None:
        data = json.dumps(body).encode()
        request.add_header("Content-Type", "application/json")
    try:
        with urllib.request.urlopen(request, data, timeout=15) as response:
            status, raw = response.status, response.read()
    except urllib.error.HTTPError as error:
        status, raw = error.code, error.read()
    if expect is not None and status != expect:
        raise SystemExit(f"ÉCHEC {method} {path} : {status} au lieu de {expect} — {raw[:300]!r}")
    try:
        return status, json.loads(raw)
    except ValueError:
        return status, raw


def login(phone):
    body = {"phone": phone, "pin": PIN, "device": {"uid": "e2e-device-" + phone[-4:], "name": "E2E", "platform": "script"}}
    status, result = call("POST", "/api/v1/auth/login", body=body)
    if status == 403:  # nouvel appareil
        _, otp = call("POST", "/api/v1/auth/otp/request", body={"phone": phone, "purpose": "device"}, expect=200)
        check = {"challenge_id": otp["challenge_id"], "phone": phone, "purpose": "device", "code": otp["dev_code"]}
        _, proof = call("POST", "/api/v1/auth/otp/verify", body=check, expect=200)
        body["verification_token"] = proof["verification_token"]
        status, result = call("POST", "/api/v1/auth/login", body=body)
    assert status == 200, result
    return result["access_token"]


def path_of(url):
    return "/" + url.split("/", 3)[3]


def main():
    awa, moussa, fatou = (login(f"+22177000000{i}") for i in (1, 2, 3))
    api = "/api/v1"
    today = __import__("datetime").datetime.now(__import__("datetime").timezone.utc).date().isoformat()
    group = {"name": "Natt des commerçantes", "description": "Tontine de démonstration du marché Sandaga",
             "category": "professionnel", "visibility": "public", "contribution_amount": 25000, "frequency": "monthly",
             "max_members": 3, "start_date": today, "rules": "Cotisation avant l'échéance.", "penalty_type": "percent",
             "penalty_value": 500, "grace_days": 3, "allocation_method": "draw"}
    _, t = call("POST", f"{api}/tontines", awa, group, expect=201)
    tid = t["id"]
    call("POST", f"{api}/tontines/{tid}/publish", awa, expect=200)
    for member in (moussa, fatou):
        call("POST", f"{api}/tontines/{tid}/join", member, expect=204)
    _, members = call("GET", f"{api}/tontines/{tid}/members", awa, expect=200)
    for m in members:
        if m["status"] == "pending":
            call("POST", f"{api}/tontines/{tid}/members/{m['id']}/approve", awa, expect=204)
    call("POST", f"{api}/tontines/{tid}/start", awa, expect=200)
    print("✓ tontine créée, adhésions validées, tirage effectué")

    for token in (awa, moussa, fatou):
        _, due = call("GET", f"{api}/me/contributions?status=due", token, expect=200)
        contribution = next(c for c in due if c["tontine_id"] == tid and c["payable"])
        _, payment = call("POST", f"{api}/contributions/{contribution['id']}/pay", token,
                          headers={"Idempotency-Key": str(uuid.uuid4())}, expect=201)
        call("POST", path_of(payment["checkout_url"]) + "/confirm", expect=200)
        call("GET", f"{api}/payments/{payment['id']}/receipt", token, expect=200)
    print("✓ trois cotisations payées (simulateur) avec reçus")

    _, cycles = call("GET", f"{api}/tontines/{tid}/cycles", awa, expect=200)
    _, released = call("POST", f"{api}/cycles/{cycles[0]['id']}/release", awa, expect=201)
    assert released["amount"] == 75000
    call("POST", path_of(released["simulation_url"]), expect=200)
    _, funds = call("GET", f"{api}/tontines/{tid}/funds", awa, expect=200)
    assert (funds["released"], funds["blocked"], funds["pending_payout"]) == (75000, 0, 0), funds
    print("✓ fonds libérés et versement confirmé : 75 000 F CFA")

    call("POST", f"{api}/tontines/{tid}/disputes", moussa,
         {"kind": "rules", "title": "Date d'échéance", "description": "La date annoncée ne me semble pas correcte."}, expect=201)
    call("POST", f"{api}/tontines/{tid}/report", fatou, {"reason": "Signalement de démonstration."}, expect=201)
    print("✓ litige et signalement ouverts")
    print("Parcours de bout en bout réussi.")


if __name__ == "__main__":
    main()
