"""webview.swift for WebKitGTK: loads mail documents one after the other and
prints the text that each sends (render/frame.js). Used by frame_text.rs.

stdin: a JSON array of [html, query]; stdout: a JSON array of [text, whether
some text is hidden], or null for a document that sent none."""

import json
import sys

import gi

gi.require_version("Gtk", "3.0")
gi.require_version("WebKit2", "4.1")
from gi.repository import GLib, Gtk, WebKit2

LISTEN = (
    "addEventListener('message', e => { webkit.messageHandlers.text.postMessage("
    "JSON.stringify(e.data.h ?? [e.data.text, e.data.hidden])) })"
)

pages = json.load(sys.stdin)
texts = []

content = WebKit2.UserContentManager()
content.add_script(
    WebKit2.UserScript(
        LISTEN,
        WebKit2.UserContentInjectedFrames.TOP_FRAME,
        WebKit2.UserScriptInjectionTime.START,
        None,
        None,
    )
)
content.register_script_message_handler("text")
view = WebKit2.WebView(user_content_manager=content)
window = Gtk.OffscreenWindow()
window.add(view)


def resize(height):
    view.set_size_request(640, height)
    window.set_default_size(640, height)


def load():
    if len(texts) == len(pages):
        Gtk.main_quit()
        return
    html, query = pages[len(texts)]
    resize(120)
    view.load_html(html, "https://mail.example/1.html?" + query)


def answer(text):
    texts.append(text)
    load()


def received(_, result):
    message = json.loads(result.get_js_value().to_string())
    # Like the window, which gives the frame the height it asks for.
    if isinstance(message, list):
        answer(message)
    else:
        resize(int(min(message, 5000)))


def loaded(_, event):
    if event == WebKit2.LoadEvent.FINISHED:
        count = len(texts)
        GLib.timeout_add_seconds(
            5, lambda: answer(None) if len(texts) == count else None
        )


content.connect("script-message-received::text", received)
view.connect("load-changed", loaded)
window.show_all()
load()
Gtk.main()
json.dump(texts, sys.stdout)
