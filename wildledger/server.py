"""A small web server that only this computer can reach."""
import gzip
import json
import sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, urlparse, unquote

from .cards import LANGS

WEB = Path(__file__).parent / "web"
STATIC = {"/": ("index.html", "text/html; charset=utf-8"),
          "/app.js": ("app.js", "text/javascript; charset=utf-8"),
          "/i18n.js": ("i18n.js", "text/javascript; charset=utf-8"),
          "/search.js": ("search.js", "text/javascript; charset=utf-8"),
          "/style.css": ("style.css", "text/css; charset=utf-8"),
          "/logo.svg": ("logo.svg", "image/svg+xml")}
MAX_BODY = 500_000  # a whole collection pasted as a list fits
CSP = ("default-src 'self'; img-src 'self' https://api.scryfall.com https://cards.scryfall.io; "
       "connect-src 'self' https://api.scryfall.com; frame-ancestors 'none'")


def make_server(app, port: int) -> ThreadingHTTPServer:
    class Handler(BaseHTTPRequestHandler):
        def log_message(self, *args):
            pass

        def _send(self, status, content_type, body, extra=None):
            # A whole collection is megabytes of text that compresses very well.
            if len(body) > 4096 and "gzip" in self.headers.get("Accept-Encoding", ""):
                body = gzip.compress(body, 5)
                extra = {**(extra or {}), "Content-Encoding": "gzip"}
            self.send_response(status)
            headers = {"Content-Type": content_type, "Content-Length": str(len(body)),
                       "Content-Security-Policy": CSP, "X-Content-Type-Options": "nosniff",
                       "Cache-Control": "no-store", **(extra or {})}
            for name, value in headers.items():
                self.send_header(name, value)
            self.end_headers()
            self.wfile.write(body)

        def _json(self, value, status=200):
            self._send(status, "application/json", json.dumps(value).encode())

        def _local(self) -> bool:
            # Stops a web page from reaching us through a domain pointed at 127.0.0.1.
            port = self.server.server_address[1]
            return self.headers.get("Host") in (f"127.0.0.1:{port}", f"localhost:{port}")

        def _handle(self, work):
            if not self._local():
                return self._json({"error": "forbidden"}, 403)
            url = urlparse(self.path)
            lang = parse_qs(url.query).get("lang", ["en"])[0]
            try:
                work(url.path, lang if lang in LANGS else "en")
            except Exception as error:  # shown to the person using the app
                self._json({"error": str(error)}, 500)

        def do_GET(self):
            def work(path, lang):
                if path in STATIC:
                    name, content_type = STATIC[path]
                    return self._send(200, content_type, (WEB / name).read_bytes())
                if path == "/api/summary":
                    return self._json(app.summary())
                if path == "/api/cards":
                    return self._json(app.collection(lang))
                if path == "/api/terms":
                    return self._json(app.terms(lang))
                if path.startswith("/api/card/") and path[10:].isdigit():
                    if int(path[10:]) not in app.db.cards:
                        return self._json({"error": "not found"}, 404)
                    return self._json(app.card(int(path[10:]), lang))
                if path == "/api/decks":
                    return self._json(app.decks(lang))
                if path.startswith("/api/set/"):
                    return self._json(app.set_cards(unquote(path[9:]), lang))
                if path == "/api/sets":
                    return self._json(app.sets())
                if path.startswith("/export/") and path[8:] in ("csv", "xlsx", "json", "txt"):
                    name, content_type, body = app.export(path[8:], lang)
                    return self._send(200, content_type, body,
                                      {"Content-Disposition": f'attachment; filename="{name}"'})
                self._json({"error": "not found"}, 404)

            self._handle(work)

        def do_POST(self):
            def work(path, lang):
                length = int(self.headers.get("Content-Length") or 0)
                if (path not in ("/api/analyze", "/api/compare", "/api/plan") or not 0 <= length <= MAX_BODY
                        or self.headers.get("Content-Type") != "application/json"):
                    return self._json({"error": "bad request"}, 400)
                body = json.loads(self.rfile.read(length))
                if path == "/api/plan":
                    lists = body.get("lists")
                    if not isinstance(lists, list):
                        return self._json({"error": "bad request"}, 400)
                    return self._json(app.plan(lists, lang))
                if path == "/api/compare":
                    return self._json(app.compare(str(body.get("a", "")), str(body.get("b", "")), lang))
                self._json(app.analyze(str(body.get("text", "")), lang))

            self._handle(work)

    class Server(ThreadingHTTPServer):
        # On Windows "reuse address" lets a second copy take the same port silently.
        allow_reuse_address = sys.platform != "win32"

    return Server(("127.0.0.1", port), Handler)
