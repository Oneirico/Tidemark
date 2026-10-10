import requests
from flask import request


def proxy():
    target = request.args.get("url")
    # ruleid: tidemark.ssrf-user-url-py
    r = requests.get(target, timeout=5)
    # ok: tidemark.ssrf-user-url-py
    s = requests.get(settings.UPSTREAM_URL, timeout=5)
    return r.text + s.text
