import os

# ruleid: tidemark.env-or-fallback-py
SOLVE_URL = os.environ.get("SOLVE_URL") or "http://127.0.0.1:8390"
# ruleid: tidemark.env-or-fallback-py
DB = os.getenv("DATABASE_URL", "") or "postgresql://localhost/app"
# ok: tidemark.env-or-fallback-py
LEVEL = os.environ.get("LOG_LEVEL") or "info"
# ok: tidemark.env-or-fallback-py
URL = os.environ["SOLVE_URL"]
