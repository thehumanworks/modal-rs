import requests
import os
import json


def modal_auth_headers() -> dict:
    key = os.environ.get("MODAL_KEY")
    secret = os.environ.get("MODAL_SECRET")
    if not key or not secret:
        raise RuntimeError("MODAL_KEY and MODAL_SECRET must be set.")
    return {"Modal-Key": key, "Modal-Secret": secret}


def healthz():
    res = requests.get(
        "https://tomas-5909--codex-auth-proxy-web-app-dev.modal.run/healthz",
        headers=modal_auth_headers(),
    )
    res.raise_for_status()
    return res.json()


def update_auth():
    auth_file = os.path.expanduser("~/.codex/auth.json")
    with open(auth_file, "r") as f:
        data = json.load(f)

    print(data)
    res = requests.put(
        "https://tomas-5909--codex-auth-proxy-web-app-dev.modal.run/auth",
        headers={**modal_auth_headers(), "Content-Type": "application/json"},
        json=data,
    )
    if res.status_code >= 400:
        print(res.text)
    res.raise_for_status()
    return res.json()


def get_auth():
    res = requests.get(
        "https://tomas-5909--codex-auth-proxy-web-app-dev.modal.run/auth",
        headers=modal_auth_headers(),
    )
    if res.status_code >= 400:
        print(res.text)
    res.raise_for_status()
    return res.text


def refresh_auth():
    res = requests.post(
        "https://tomas-5909--codex-auth-proxy-web-app-dev.modal.run/auth/refresh",
        headers=modal_auth_headers(),
    )
    if res.status_code >= 400:
        print(res.text)
    res.raise_for_status()
    return res.json()


if __name__ == "__main__":
    try:
        auth_json = get_auth()
        with open("/root/.codex/auth.json", "w+") as f:
            f.write(auth_json)
    except Exception as e:
        print(f"Error getting auth: {e}")
        exit(1)
