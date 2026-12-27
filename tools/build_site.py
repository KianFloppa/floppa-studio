#!/usr/bin/env python3
"""Builds the Floppa Studio website (https://floppastudio.pages.dev) into updates/.

Version: 1.0.0 (2026-12-14)

Same design system as floppaboost.pages.dev, floppastreamchat.pages.dev and floppacrosshair.pages.dev (fonts, header,
footer, security headers, sitemap rules), with a red "live" accent. Facts on the site come from the project itself:
  - version and the OBS / Aitum versions from floppa.json
  - date, SHA-256 and size of the published zip from updates/release.json (written after a GitHub release)
  - the patch notes from updates/changelog.json
The zip itself is too big for Cloudflare Pages (25 MiB per file), so the download button points to the latest GitHub
release (a stable address). It also writes sitemap.xml (lastmod = the day a page really changed, kept in
tools/site_lastmod.json), robots.txt, llms.txt, security.txt, 404.html, the icons and the share picture assets/og.png.
The only script is the shared KianFloppa footer.

Usage: python3 tools/build_site.py
"""
import datetime
import hashlib
import html
import io
import json
import pathlib
import re
import zoneinfo

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = ROOT / "updates"
SRC = ROOT / "tools" / "site"
HOST = "https://floppastudio.pages.dev"
PATREON = "https://www.patreon.com/c/kianfloppa"
IMPRINT = "https://mein.online-impressum.de/kianfloppa/"
CONTACT = "https://floppaland.com/contact/"
DISCORD = "https://discord.gg/eMkAEEGpPB"
GITHUB = "https://github.com/KianFloppa/floppa-studio"
STREAMCHAT = "https://floppastreamchat.pages.dev"
BING = "9A0A752A0233CA00ADC194C65C154B3F"  # same Bing Webmaster code on every KianFloppa site
INDEXNOW_KEY = "93471775a7b577d6d017b1f3f17518d5"
GOOGLE_FILE = "googlee3e2342532254b80.html"  # same Google Search Console verification file as the other KianFloppa sites
ZIP = "FloppaStudio-windows-x64.zip"
ZIP_URL = f"{GITHUB}/releases/latest/download/{ZIP}"
SETUP = "FloppaStudio-Setup.exe"
SETUP_URL = f"{GITHUB}/releases/latest/download/{SETUP}"
TODAY = datetime.datetime.now(zoneinfo.ZoneInfo("Europe/Berlin")).date()
MONTHS = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"]

e = html.escape


# Platform icons in the download buttons (2026-12-22, Kian's pick): Windows (Devicon, MIT), Tux (Simple Icons, CC0). Styled by svg.osi in site.css.
WIN_SVG = '<svg class="osi" viewBox="0 0 128 128" aria-hidden="true"><path d="M67.328 67.331h60.669V128H67.328zm-67.325 0h60.669V128H.003zM67.328 0h60.669v60.669H67.328zM.003 0h60.669v60.669H.003z"/></svg>'
TUX_SVG = '<svg class="osi" viewBox="0 0 24 24" aria-hidden="true"><path d="M12.504 0c-.155 0-.315.008-.48.021-4.226.333-3.105 4.807-3.17 6.298-.076 1.092-.3 1.953-1.05 3.02-.885 1.051-2.127 2.75-2.716 4.521-.278.832-.41 1.684-.287 2.489a.424.424 0 00-.11.135c-.26.268-.45.6-.663.839-.199.199-.485.267-.797.4-.313.136-.658.269-.864.68-.09.189-.136.394-.132.602 0 .199.027.4.055.536.058.399.116.728.04.97-.249.68-.28 1.145-.106 1.484.174.334.535.47.94.601.81.2 1.91.135 2.774.6.926.466 1.866.67 2.616.47.526-.116.97-.464 1.208-.946.587-.003 1.23-.269 2.26-.334.699-.058 1.574.267 2.577.2.025.134.063.198.114.333l.003.003c.391.778 1.113 1.132 1.884 1.071.771-.06 1.592-.536 2.257-1.306.631-.765 1.683-1.084 2.378-1.503.348-.199.629-.469.649-.853.023-.4-.2-.811-.714-1.376v-.097l-.003-.003c-.17-.2-.25-.535-.338-.926-.085-.401-.182-.786-.492-1.046h-.003c-.059-.054-.123-.067-.188-.135a.357.357 0 00-.19-.064c.431-1.278.264-2.55-.173-3.694-.533-1.41-1.465-2.638-2.175-3.483-.796-1.005-1.576-1.957-1.56-3.368.026-2.152.236-6.133-3.544-6.139zm.529 3.405h.013c.213 0 .396.062.584.198.19.135.33.332.438.533.105.259.158.459.166.724 0-.02.006-.04.006-.06v.105a.086.086 0 01-.004-.021l-.004-.024a1.807 1.807 0 01-.15.706.953.953 0 01-.213.335.71.71 0 00-.088-.042c-.104-.045-.198-.064-.284-.133a1.312 1.312 0 00-.22-.066c.05-.06.146-.133.183-.198.053-.128.082-.264.088-.402v-.02a1.21 1.21 0 00-.061-.4c-.045-.134-.101-.2-.183-.333-.084-.066-.167-.132-.267-.132h-.016c-.093 0-.176.03-.262.132a.8.8 0 00-.205.334 1.18 1.18 0 00-.09.4v.019c.002.089.008.179.02.267-.193-.067-.438-.135-.607-.202a1.635 1.635 0 01-.018-.2v-.02a1.772 1.772 0 01.15-.768c.082-.22.232-.406.43-.533a.985.985 0 01.594-.2zm-2.962.059h.036c.142 0 .27.048.399.135.146.129.264.288.344.465.09.199.14.4.153.667v.004c.007.134.006.2-.002.266v.08c-.03.007-.056.018-.083.024-.152.055-.274.135-.393.2.012-.09.013-.18.003-.267v-.015c-.012-.133-.04-.2-.082-.333a.613.613 0 00-.166-.267.248.248 0 00-.183-.064h-.021c-.071.006-.13.04-.186.132a.552.552 0 00-.12.27.944.944 0 00-.023.33v.015c.012.135.037.2.08.334.046.134.098.2.166.268.01.009.02.018.034.024-.07.057-.117.07-.176.136a.304.304 0 01-.131.068 2.62 2.62 0 01-.275-.402 1.772 1.772 0 01-.155-.667 1.759 1.759 0 01.08-.668 1.43 1.43 0 01.283-.535c.128-.133.26-.2.418-.2zm1.37 1.706c.332 0 .733.065 1.216.399.293.2.523.269 1.052.468h.003c.255.136.405.266.478.399v-.131a.571.571 0 01.016.47c-.123.31-.516.643-1.063.842v.002c-.268.135-.501.333-.775.465-.276.135-.588.292-1.012.267a1.139 1.139 0 01-.448-.067 3.566 3.566 0 01-.322-.198c-.195-.135-.363-.332-.612-.465v-.005h-.005c-.4-.246-.616-.512-.686-.71-.07-.268-.005-.47.193-.6.224-.135.38-.271.483-.336.104-.074.143-.102.176-.131h.002v-.003c.169-.202.436-.47.839-.601.139-.036.294-.065.466-.065zm2.8 2.142c.358 1.417 1.196 3.475 1.735 4.473.286.534.855 1.659 1.102 3.024.156-.005.33.018.513.064.646-1.671-.546-3.467-1.089-3.966-.22-.2-.232-.335-.123-.335.59.534 1.365 1.572 1.646 2.757.13.535.16 1.104.021 1.67.067.028.135.06.205.067 1.032.534 1.413.938 1.23 1.537v-.043c-.06-.003-.12 0-.18 0h-.016c.151-.467-.182-.825-1.065-1.224-.915-.4-1.646-.336-1.77.465-.008.043-.013.066-.018.135-.068.023-.139.053-.209.064-.43.268-.662.669-.793 1.187-.13.533-.17 1.156-.205 1.869v.003c-.02.334-.17.838-.319 1.35-1.5 1.072-3.58 1.538-5.348.334a2.645 2.645 0 00-.402-.533 1.45 1.45 0 00-.275-.333c.182 0 .338-.03.465-.067a.615.615 0 00.314-.334c.108-.267 0-.697-.345-1.163-.345-.467-.931-.995-1.788-1.521-.63-.4-.986-.87-1.15-1.396-.165-.534-.143-1.085-.015-1.645.245-1.07.873-2.11 1.274-2.763.107-.065.037.135-.408.974-.396.751-1.14 2.497-.122 3.854a8.123 8.123 0 01.647-2.876c.564-1.278 1.743-3.504 1.836-5.268.048.036.217.135.289.202.218.133.38.333.59.465.21.201.477.335.876.335.039.003.075.006.11.006.412 0 .73-.134.997-.268.29-.134.52-.334.74-.4h.005c.467-.135.835-.402 1.044-.7zm2.185 8.958c.037.6.343 1.245.882 1.377.588.134 1.434-.333 1.791-.765l.211-.01c.315-.007.577.01.847.268l.003.003c.208.199.305.53.391.876.085.4.154.78.409 1.066.486.527.645.906.636 1.14l.003-.007v.018l-.003-.012c-.015.262-.185.396-.498.595-.63.401-1.746.712-2.457 1.57-.618.737-1.37 1.14-2.036 1.191-.664.053-1.237-.2-1.574-.898l-.005-.003c-.21-.4-.12-1.025.056-1.69.176-.668.428-1.344.463-1.897.037-.714.076-1.335.195-1.814.12-.465.308-.797.641-.984l.045-.022zm-10.814.049h.01c.053 0 .105.005.157.014.376.055.706.333 1.023.752l.91 1.664.003.003c.243.533.754 1.064 1.189 1.637.434.598.77 1.131.729 1.57v.006c-.057.744-.48 1.148-1.125 1.294-.645.135-1.52.002-2.395-.464-.968-.536-2.118-.469-2.857-.602-.369-.066-.61-.2-.723-.4-.11-.2-.113-.602.123-1.23v-.004l.002-.003c.117-.334.03-.752-.027-1.118-.055-.401-.083-.71.043-.94.16-.334.396-.4.69-.533.294-.135.64-.202.915-.47h.002v-.002c.256-.268.445-.601.668-.838.19-.201.38-.336.663-.336zm7.159-9.074c-.435.201-.945.535-1.488.535-.542 0-.97-.267-1.28-.466-.154-.134-.28-.268-.373-.335-.164-.134-.144-.333-.074-.333.109.016.129.134.199.2.096.066.215.2.36.333.292.2.68.467 1.167.467.485 0 1.053-.267 1.398-.466.195-.135.445-.334.648-.467.156-.136.149-.267.279-.267.128.016.034.134-.147.332a8.097 8.097 0 01-.69.468zm-1.082-1.583V5.64c-.006-.02.013-.042.029-.05.074-.043.18-.027.26.004.063 0 .16.067.15.135-.006.049-.085.066-.135.066-.055 0-.092-.043-.141-.068-.052-.018-.146-.008-.163-.065zm-.551 0c-.02.058-.113.049-.166.066-.047.025-.086.068-.14.068-.05 0-.13-.02-.136-.068-.01-.066.088-.133.15-.133.08-.031.184-.047.259-.005.019.009.036.03.03.05v.02h.003z"/></svg>'

def nice_date(iso):
    y, m, d = (int(x) for x in iso.split("-"))
    return f"{d} {MONTHS[m - 1]} {y}"


SPEC = json.loads((ROOT / "floppa.json").read_text(encoding="utf-8"))
LOG = json.loads((OUT / "changelog.json").read_text(encoding="utf-8"))
REL_PATH = OUT / "release.json"
REL = json.loads(REL_PATH.read_text(encoding="utf-8")) if REL_PATH.exists() else None
# Patch notes only for versions that are out (release.json, or beta.json for a beta): notes for the next version can
# already be in changelog.json while its build is still running.
def _ver_key(v):
    main, _, beta = v.partition("-beta.")
    return tuple(int(x) for x in main.split(".")) + ((0, int(beta)) if beta else (1, 0))


_BETA_PATH = OUT / "beta.json"
_OUT_VERS = [json.loads(p.read_text(encoding="utf-8"))["version"] for p in (REL_PATH, _BETA_PATH, OUT / "linux-beta.json") if p.exists()]
if _OUT_VERS:
    _newest = max(_OUT_VERS, key=_ver_key)
    LOG = [x for x in LOG if _ver_key(x["version"]) <= _ver_key(_newest)]
OBS_VER = SPEC["obs"]["tag"]
AITUM_VER = SPEC["aitum"]["tag"]
SPOUT_VER = next((p["tag"] for p in SPEC.get("plugins", []) if p.get("name") == "win-spout"), "")
if REL:
    VER = REL["version"]
    UPDATED = nice_date(REL["date"])
    SIZE = f"{REL['sizeMB']:.0f} MB"
    HAS_SETUP = bool(REL.get("setupSha256"))
    if HAS_SETUP:
        SIZE = f"{REL['setupSizeMB']:.0f} MB"
        DL_META = f"Version {VER}, updated {UPDATED}. {SIZE} installer for Windows 10 and 11 (64-bit), no admin rights needed."
    else:
        DL_META = f"Version {VER}, updated {UPDATED}. {SIZE} zip for Windows 10 and 11 (64-bit), no installer."
else:
    VER = SPEC["version"]
    UPDATED = ""
    SIZE = ""
    HAS_SETUP = False
    DL_META = f"Version {VER} is being tested right now. The download button works as soon as it is published."


def asset_v(name):
    # the source copy has the same bytes as the built one, and also exists on a fresh checkout
    return hashlib.sha256((SRC / name).read_bytes()).hexdigest()[:10]


# ---------------------------------------------------------------- page frame

NAV = [("/features/", "Features"), ("/vs-obs/", "vs OBS"), ("/anti-cheat/", "Game capture"), ("/questions/", "Questions"),
       ("/patch-notes/", "Patch notes")]


def header(path):
    links = "".join(f'<a href="{h}"{" aria-current=\"page\"" if path == h else ""}>{t}</a>' for h, t in NAV)
    dl_cur = ' aria-current="page"' if path == "/download/" else ""
    return f"""<header class="top"><div class="wrap">
<a class="brand" href="/"><img src="/icon.png" alt="" width="32" height="32">FLOPPA <span>STUDIO</span></a>
<nav aria-label="Main">{links}</nav>
<a class="top-dl" href="/download/"{dl_cur}>Download</a>
</div></header>"""


FOOTER = f"""<footer class="foot"><div class="wrap">
<div id="kf-footer" data-by="Made by" data-links="Legal imprint|{IMPRINT};Privacy|/privacy/;Terms|/legal/;Floppa StreamChat|{STREAMCHAT};Source code|{GITHUB}" data-note="Only official download: floppastudio.pages.dev. Built from OBS Studio; not made by or connected with the OBS Project or Aitum."></div>
</div></footer>
<script src="/assets/kf-footer.js?v={asset_v('kf-footer.js')}" defer></script>
<script src="/now/count.js" defer></script>"""


def breadcrumbs(path, name):
    return {"@context": "https://schema.org", "@type": "BreadcrumbList", "itemListElement": [
        {"@type": "ListItem", "position": 1, "name": "Floppa Studio", "item": HOST + "/"},
        {"@type": "ListItem", "position": 2, "name": name, "item": HOST + path}]}


PAGES = {}


def page(path, title, desc, main, crumb=None, ld=None, noindex=False, extra_head=""):
    assert len(title) <= 70, title
    assert 50 <= len(desc) <= 160, (path, len(desc))
    canonical = HOST + path
    lds = list(ld or [])
    if crumb:
        lds.append(breadcrumbs(path, crumb))
    ld_html = "".join(f'<script type="application/ld+json">{json.dumps(x, ensure_ascii=False)}</script>\n' for x in lds)
    robots = '<meta name="robots" content="noindex">\n' if noindex else ""
    PAGES[path] = f"""<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{e(title)}</title>
<meta name="description" content="{e(desc)}">
{robots}<link rel="canonical" href="{canonical}">
<meta property="og:type" content="website">
<meta property="og:site_name" content="Floppa Studio">
<meta property="og:title" content="{e(title)}">
<meta property="og:description" content="{e(desc)}">
<meta property="og:url" content="{canonical}">
<meta property="og:image" content="{HOST}/assets/og.png">
<meta property="og:image:width" content="1200">
<meta property="og:image:height" content="630">
<meta property="og:image:alt" content="Floppa Studio: stream everywhere, nothing extra">
<meta name="twitter:card" content="summary_large_image">
<meta name="theme-color" content="#1a1d21">
<link rel="icon" type="image/png" href="/favicon.png">
<link rel="preload" href="/fonts/chakra-petch-latin-700-normal.woff2" as="font" type="font/woff2" crossorigin>
<link rel="preload" href="/fonts/atkinson-hyperlegible-latin-400-normal.woff2" as="font" type="font/woff2" crossorigin>
<link rel="stylesheet" href="/assets/site.css?v={asset_v('site.css')}">
<link rel="stylesheet" href="/assets/kf-footer.css?v={asset_v('kf-footer.css')}">
{extra_head}{ld_html}</head>
<body>
<a class="skip" href="#main">Skip to content</a>
{header(path)}
<main id="main">
{main}
</main>
{FOOTER}
</body>
</html>
"""


# ---------------------------------------------------------------- pages

AUTHOR = {"@type": "Person", "name": "KianFloppa", "url": "https://kianfloppa.pages.dev/"}
SHORT = ("Free streaming app for Windows and Linux, built from OBS Studio with multistream and a vertical canvas built in, "
         "and the parts a gaming PC doesn't need taken out.")
APP_LD = {
    "@context": "https://schema.org", "@type": "SoftwareApplication", "name": "Floppa Studio",
    "description": SHORT, "applicationCategory": "MultimediaApplication", "operatingSystem": "Windows 10, Windows 11, Linux",
    "softwareVersion": VER, "downloadUrl": HOST + "/download/", "isAccessibleForFree": True,
    "license": "https://www.gnu.org/licenses/old-licenses/gpl-2.0.html", "sameAs": [GITHUB],
    "offers": {"@type": "Offer", "price": "0", "priceCurrency": "EUR"}, "author": AUTHOR,
    "url": HOST + "/", "image": HOST + "/assets/og.png",
}
if REL:
    APP_LD["dateModified"] = REL["date"]
    APP_LD["fileSize"] = SIZE
SITE_LD = {"@context": "https://schema.org", "@type": "WebSite", "name": "Floppa Studio", "url": HOST + "/", "author": AUTHOR}

GH_SVG = ('<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38 0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.58 1.23.82.72 1.21 1.87.87 2.33.66.07-.52.28-.87.51-1.07-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82.64-.18 1.32-.27 2-.27.68 0 1.36.09 2 .27 1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38A8.013 8.013 0 0016 8c0-4.42-3.58-8-8-8z"/></svg>')

# What is different from OBS Studio: (part, OBS Studio, Floppa Studio)
DIFF = [
    ("Multistream to several platforms", "plugin to install", "built in"),
    ("Vertical canvas (TikTok, Instagram, Shorts)", "plugin to install", "built in"),
    ("Stream alerts", "browser source (StreamElements)", "native source, no hidden browser"),
    ("Chat on stream", "browser source (ChatIS)", "native source, no hidden browser"),
    ("Input overlay and Spout2", "plugins to install", "built in"),
    ("First start", "wizard and an empty setup", "one page, then ready to go live"),
    ("Reconnecting after a drop", "stops after 25 tries", "never stops, at least every 10 seconds"),
    ("Stream status", "one status", "a dot per platform"),
    ("AMD encoder settings", "fill in yourself", "set to the best values"),
    ("Internet requests at start", "5", "1, and nothing is sent"),
    ("Install", "admin prompt", "no admin prompt"),
    ("Defaults", "30 FPS, 160 kbps audio", "60 FPS, 320 kbps audio, Lanczos"),
    ("Look", "dark grey", "OLED true black"),
]
KEPT = ["game, window and display capture", "cameras", "audio and filters", "images, text and browser sources",
        "AMD and x264 encoders", "recording, replay buffer and stream delay", "scenes, transitions and hotkeys", "obs-websocket"]


def diff_table(upd="small"):
    rows = "".join(f"<tr><td>{e(a)}</td><td>{e(b)}</td><td>{e(c.format(upd=upd))}</td></tr>" for a, b, c in DIFF)
    return f'<table class="plain"><thead><tr><th>Part</th><th>OBS Studio</th><th>Floppa Studio</th></tr></thead><tbody>{rows}</tbody></table>'


def home():
    # an example (not anyone's real setup): each output with its status dot like in the app's Outputs dock
    outs = [("on", "tw", "TTV", "Twitch", "Main canvas, H.264", "ok", "6,000 kbps"),
            ("on", "yt", "YT", "YouTube", "Main canvas, AV1", "ok", "9,000 kbps"),
            ("on", "kk", "KICK", "Kick", "Main canvas, 720p", "ok", "4,500 kbps"),
            ("on", "tt", "TT", "TikTok", "Vertical canvas, HEVC", "wait", "Connecting"),
            ("", "ig", "IG", "Instagram", "Vertical canvas, 30 fps", "off", "Off")]
    rows = "".join(f'<li class="{c}"><span class="switch"></span><span class="row-name"><span class="out-tag {t}">{e(tag)}</span>{e(n)}'
                   f'<span class="row-state">{e(s)}</span></span><span class="row-live {d}"><i></i>{e(k)}</span></li>'
                   for c, t, tag, n, s, d, k in outs)
    main = f"""<div class="wrap hero">
<div class="hero-text">
<h1>Stream everywhere. Nothing&nbsp;extra.</h1>
<p class="lede">Floppa Studio is built from OBS Studio, with multistreaming and a vertical canvas built in, and native sources for your alerts and chat instead of the heavy browser sources other OBS setups use. Parts a gaming PC can't use are left out, and it sends no data about you. Game capture keeps the official, signed files that anti-cheats allow.</p>
<div class="hero-cta"><a class="btn-dl" href="/download/">{WIN_SVG}Download for Windows</a> <a class="btn-src" href="/download/#linux">{TUX_SVG}Linux</a> <a class="btn-src" href="{GITHUB}" rel="noopener">{GH_SVG}Source code</a></div>
<div class="open"><span>Open source, GPL-2.0</span><span>No account, no ads</span><span>Your OBS stays untouched</span></div>
<p class="meta">{e(DL_META)} Built from OBS Studio {OBS_VER} and Aitum Stream Suite {AITUM_VER}.</p>
</div>
<div class="app" aria-label="Example: one stream sent to several platforms">
<div class="app-bar"><img src="/icon.png" alt="" width="18" height="18">Floppa Studio</div>
<div class="canvas-row"><div class="wide">Main canvas 2560x1440</div><div class="tall">Vertical 720x1280</div></div>
<ul class="app-rows">{rows}</ul>
</div>
</div>
<div class="wrap">{big_numbers(link=True)}</div>
<div class="wrap"><div class="facts">
<a class="fact" href="/features/#multistream"><b>Multistream built in</b><span>Twitch, YouTube, Kick, TikTok and more at once from one app, each with its own encoder, bitrate and resolution.</span></a>
<a class="fact" href="/features/#vertical"><b>Vertical canvas</b><span>A second 9:16 canvas with its own scenes for TikTok, Instagram Live and Shorts, next to your normal stream.</span></a>
<a class="fact" href="/anti-cheat/"><b>Game capture anti-cheats allow</b><span>The official, signed OBS capture files of the same version, checked during every build.</span></a>
<a class="fact" href="/features/#native"><b>Alerts and chat, no browser</b><span>Your alerts and your chat from every platform are native sources, not the heavy browser sources other OBS setups use, so no hidden browser costs CPU and memory while you play.</span></a>
<a class="fact" href="/privacy/"><b>No data sent</b><span>No crash or log uploads, no install ID sent anywhere, no online docks. It only reads the newest version number from this site.</span></a>
<a class="fact" href="/features/#long-streams"><b>Made for long streams</b><span>Never stops reconnecting after a drop, warns when the recording drive gets low, shows your stream delay, and is true OLED black by default.</span></a>
</div></div>
<div class="wrap"><a class="companion" href="{STREAMCHAT}" rel="noopener">
<img src="/streamchat.png" alt="Floppa StreamChat logo" width="72" height="72">
<span class="companion-text"><b>Floppa StreamChat</b><span>Chat from Twitch, YouTube, Kick, TikTok and Instagram in one window. Its chat and your alerts show in Floppa Studio as native sources, no browser source needed. Made to go with Floppa Studio.</span></span>
<span class="btn-line">Get Floppa StreamChat</span>
</a></div>
<div class="wrap"><div class="support">
<p><b>Free, no ads, no account.</b> Made by KianFloppa. Support on Patreon means more time for Floppa Studio and my other game projects and content.</p>
<a class="btn-line" href="{PATREON}" rel="noopener">Support on Patreon</a>
</div></div>"""
    page("/", "Floppa Studio: lean streaming app with multistream", SHORT, main, ld=[SITE_LD, APP_LD],
         extra_head=f'<meta name="msvalidate.01" content="{BING}">\n')


def install_steps():
    if HAS_SETUP:
        return f"""<h2 class="sub" id="install">Install</h2>
<ol class="steps">
<li>Run {SETUP}. It installs Floppa Studio for your Windows user into <code>AppData\\Local\\Programs\\FloppaStudio</code> (no admin prompt) and adds it to the Start menu, and to the desktop if you tick that.</li>
<li>Done: Floppa Studio starts. After that you can delete {SETUP} from your Downloads. Updates come in the app itself.</li>
<li>Your normal OBS install stays as it is. Both can be used side by side, just not streaming at the same time. To remove Floppa Studio: Windows Settings, Apps, Installed apps.</li>
</ol>"""
    return f"""<h2 class="sub" id="install">Install</h2>
<ol class="steps">
<li>Unzip {ZIP} to a folder of your choice, for example <code>Documents\\FloppaStudio</code>. Not into Program Files: Floppa Studio keeps its settings in its own folder.</li>
<li>Start <code>FloppaStudio.exe</code> in that folder. You can pin it to the taskbar or make a desktop shortcut.</li>
<li>Your normal OBS install stays as it is. Both can be used side by side, just not streaming at the same time.</li>
</ol>"""


def linux_download():
    path = OUT / "linux-beta.json"
    if not path.exists():
        return ""
    rel = json.loads(path.read_text(encoding="utf-8"))
    v = rel["version"]
    pkg = "floppa-studio-linux-x86_64.pkg.tar.zst"
    test = " test version" if "-beta." in v else ""
    return f"""<h2 class="sub" id="linux">Linux (Arch, CachyOS){test}</h2>
<p>Version {e(v)}, updated {nice_date(rel["date"])}, {rel["sizeMB"]:.0f} MB. It has not been tried on real hardware yet.</p>
<a class="btn-line" href="{GITHUB}/releases/download/linux-{e(v)}/{pkg}" rel="noopener">Download for Linux</a>
<p>Install it from the folder you saved it to:</p>
<p><code class="hash">sudo pacman -Syu &amp;&amp; sudo pacman -U {pkg}</code></p>
<p class="small">SHA-256: <code class="hash">{rel["sha256"]}</code></p>
<p class="small">How to bring your setup over from Windows and what is different: <a href="{GITHUB}/blob/linux/docs/LINUX.md" rel="noopener">Floppa Studio on Linux</a>.</p>"""


def download():
    if REL and HAS_SETUP:
        card = f"""<a class="btn-dl" href="{SETUP_URL}">{WIN_SVG}Download {SETUP}</a>
<p class="meta">{e(DL_META)} The file comes from the project's GitHub releases.</p>"""
        check = f"""<details id="check"><summary>Check that you got the real file</summary>
<p>Open a command window in your Downloads folder and run <code>certutil -hashfile {SETUP} SHA256</code>. The result must be exactly this (version {VER}):</p>
<p><code class="hash">{REL["setupSha256"]}</code></p>
</details>"""
    elif REL:
        card = f"""<a class="btn-dl" href="{ZIP_URL}">Download {ZIP}</a>
<p class="meta">{e(DL_META)} The file comes from the project's GitHub releases.</p>
<h2 class="sub" id="setup">Or let the setup script do it</h2>
<p>Double-click <code>floppa_studio.bat</code> and it installs Floppa Studio into <code>Documents\\FloppaStudio</code>, checks the download's SHA-256, can copy your OBS profiles, scenes and Aitum outputs over (your OBS stays as it is) and makes a desktop shortcut. Run it again later to update; your settings stay.</p>
<a class="btn-line" href="/floppa_studio.bat" download>Download floppa_studio.bat</a>"""
        check = f"""<details id="check"><summary>Check that you got the real file</summary>
<p>Open a command window in your Downloads folder and run <code>certutil -hashfile {ZIP} SHA256</code>. The result must be exactly this (version {VER}):</p>
<p><code class="hash">{REL["sha256"]}</code></p>
</details>"""
    else:
        card = f"""<a class="btn-dl" href="{GITHUB}/releases" rel="noopener">See the releases</a>
<p class="meta">{e(DL_META)}</p>"""
        check = ""
    main = f"""<div class="wrap narrow">
<h1>Download Floppa Studio</h1>
<div class="dl-card">
{card}
</div>
<div class="warn">
<h2>Windows will probably warn you once</h2>
<p>Floppa Studio isn't code-signed, because a signing certificate costs money every year. So your browser and Windows SmartScreen may say they don't know it. All of the code and the build itself are <a href="{GITHUB}" rel="noopener">public on GitHub</a>. The game capture files inside are the official, signed ones.</p>
<ol class="steps">
<li>Your browser says the file isn't commonly downloaded: choose <b>Keep</b>.</li>
<li>Windows says <b>Windows protected your PC</b>: click <b>More info</b>, then <b>Run anyway</b>.</li>
</ol>
</div>
{install_steps()}
{linux_download()}
<h2 class="sub" id="move">Bring your OBS setup over</h2>
<ol class="steps">
<li>In OBS: <b>Profile &gt; Export</b> and <b>Scene Collection &gt; Export</b>, each into a folder of your choice.</li>
<li>In Floppa Studio: <b>Profile &gt; Import</b> and <b>Scene Collection &gt; Import</b>, then pick them in the Profile and Scene Collection menus.</li>
<li>Multistream outputs: set them up again in the Aitum Stream Suite settings (the gear in its toolbar). Stream keys are in your OBS profile and the platform dashboards.</li>
</ol>
<p class="small">An exported profile contains your stream keys. Keep those files private and delete them when you're done.</p>
<h2 class="sub">Stuck? Pick what you see</h2>
<details><summary>Your browser blocked the download</summary>
<p><b>Chrome</b>: press Ctrl+J to open your downloads, open the menu next to {SETUP if HAS_SETUP else ZIP}, choose <b>Keep</b> and confirm.</p>
<p><b>Edge</b>: open the downloads (Ctrl+J), open the menu next to the file, choose <b>Keep</b>, then <b>Show more</b> and <b>Keep anyway</b>.</p>
<p><b>Firefox</b>: open the downloads list at the top right, right-click the file and choose <b>Allow Download</b>.</p>
</details>
<details><summary>Windows blocked it</summary>
<p><b>Windows protected your PC</b> (SmartScreen): click <b>More info</b>, then <b>Run anyway</b>.</p>
<p><b>Smart App Control</b> blocked it: the app can't start while Smart App Control is on. Please don't switch Smart App Control off just for this: Windows can't switch it back on later without a reset.</p>
</details>
<details><summary>It says a Visual C++ file is missing</summary>
<p>Install the Microsoft Visual C++ Redistributable for Visual Studio (x64) from Microsoft's website, then start Floppa Studio again. Most gaming PCs already have it.</p>
</details>
<details><summary>Game capture stays black</summary>
<p>Start Floppa Studio before the game, or restart the game once. Some games with strict anti-cheat allow no game capture at all: use <b>Window Capture</b> (method Windows 10) or <b>Display Capture</b> for those. More on the <a href="/anti-cheat/">game capture page</a>.</p>
</details>
{check}
<p class="small">Everything that is different from OBS Studio is on <a href="/vs-obs/">Floppa Studio vs OBS Studio</a>. Every version is in the <a href="/patch-notes/">patch notes</a>.</p>
<p class="small">Floppa Studio is free. If it helps you, you can <a href="{PATREON}" rel="noopener">support it on Patreon</a>.</p>
</div>"""
    page("/download/", "Download – Floppa Studio",
         "Download Floppa Studio for Windows for free, install it next to OBS, bring your scenes over, and what to click when SmartScreen warns you.",
         main, crumb="Download")


def features():
    kept = "".join(f"<li><b>{e(k)}</b></li>" for k in KEPT)
    main = f"""<div class="wrap narrow prose">
<h1>Features</h1>
<p class="lede">Floppa Studio is OBS Studio {OBS_VER} with Aitum Stream Suite {AITUM_VER} built in, and with the parts a gaming PC doesn't need taken out. It works and looks like the OBS you know.</p>
<h2 id="multistream">Multistream built in</h2>
<p>Send your stream to Twitch, YouTube, Kick, TikTok and any other RTMP service at the same time, from one app. Each output gets its own encoder, bitrate and resolution, for example AV1 at 1440p for YouTube and H.264 at 720p for Kick. Outputs can share one encoder where the settings allow it, which saves work on the graphics card.</p>
<h2 id="vertical">Vertical canvas</h2>
<p>A second 9:16 canvas with its own scenes and sources, next to your normal 16:9 stream. Stream it to TikTok, Instagram Live or YouTube Shorts while the main stream runs, or record it for clips.</p>
<h2 id="native">Floppa Native: alerts and chat without browser sources</h2>
<p>Alerts and chat are usually browser sources in OBS: each one runs a hidden web browser while you play, which costs CPU and memory. Floppa Native sources are drawn by Floppa Studio itself, written in Rust, so no browser runs for them.</p>
<ul class="ticks">
<li><b>Stream alerts</b><span>Subs, gift subs, raids, bits, follows, Super Chats, memberships and TikTok gifts, with the platform's icon. Settings, Stream alerts has everything in one place: seconds on screen, font, volume, 9 built-in sounds or your own file per alert type, a test alert, and Export and Import as a .txt file. Every alerts source in every scene uses that one setup.</span></li>
<li><b>Chat on stream</b><span>Your chat from Twitch, YouTube, Kick, TikTok and Instagram together, with platform icons, badges and emotes (animated ones too), set up like a ChatIS link: size, font, shadow, outline, fade-out time, hide bots and !commands. Deleted messages, timeouts and bans disappear from it too.</span></li>
<li><b>FINALS DATA pop-ups</b><span>The FINALS DATA app's rank pop-ups and lobby ranks panel, drawn by Floppa Studio instead of a browser source.</span></li>
</ul>
<p>Alerts and chat come from <a href="{STREAMCHAT}" rel="noopener">Floppa StreamChat</a> running on the same PC. Both apps also work fully on their own.</p>
<h2 id="instagram">Instagram Live</h2>
<p>Instagram Live from a PC needs a public professional account with at least 1,000 followers and the Live Producer on instagram.com, and it gives a new stream key every time. Floppa Studio sets up the rest by itself every time the Instagram output starts: the whole 16:9 game turned to 9:16 (switchable live to an upright middle crop), a constant bitrate (CBR, which Instagram needs to keep the picture from freezing or going gray), 30 fps as Instagram recommends, and audio Instagram takes. In the Add Stream Output list, Instagram has a guided page with links to where the stream URL and key are.</p>
<p>With <a href="{STREAMCHAT}" rel="noopener">Floppa StreamChat</a>, paste the stream URL and key from Live Producer on its Instagram Live page and press Go live: Floppa Studio starts the output (through the <code>set_output_target</code> request it adds to obs-websocket), and the Instagram comments show in StreamChat's chat. End the live on Instagram first, then press Stop.</p>
<h2 id="status">Live status for every platform</h2>
<p>Every stream output in the Outputs dock has a dot that shows what is really happening: green when the platform took your stream key and receives the video (the tooltip shows the speed in kbps), yellow while it connects or the stream delay fills, and while it ends, red while it reconnects or nothing was sent for 2 seconds. Before you go live, it reminds you which outputs still need their details or a fresh stream key (Instagram gives a new one for every live).</p>
<h2 id="long-streams">Made for long streams</h2>
<ul class="ticks">
<li><b>Never stops reconnecting</b><span>After a drop, the main stream and every platform keep trying again, at least every 10 seconds, for as long as it takes. OBS stops after 25 tries.</span></li>
<li><b>Low disk space warning</b><span>When the drive you record to has less than 100 GB left during a recording, a warning shows once, without stopping anything or getting in the way of the game.</span></li>
<li><b>Stream delay always shown</b><span>With a stream delay on, the bottom bar always shows it (for example "Delay (15 sec)"), not only while live.</span></li>
<li><b>OLED style by default</b><span>Windows, panels, docks and the preview background are true black, so an OLED screen switches those pixels off. Buttons, borders and text use dark grey steps so everything stays readable.</span></li>
</ul>
<h2 id="encoder">AMD encoder settings that set themselves</h2>
<p>Keyframes every 2 seconds as Twitch, YouTube and Kick ask for, the best preset (the encoder steps down by itself if your graphics card can't keep up), H.264 profile High, B-frames where they make the picture sharper, and Pre-Analysis off because it costs game FPS for a very small gain. Stream outputs only offer the constant-bitrate modes platforms want (CBR and HQCBR). Settings, Advanced, "Show expert encoder options" brings every field back.</p>
<h2 id="updates">Updates that don't interrupt your game</h2>
<p>Check For Updates answers with a small overlay in the corner of the screen with a sound. It never takes the focus or brings Floppa Studio to the front, so a game keeps running. When an update is out, Floppa Studio asks UPDATE NOW or SKIP VERSION at its next start, downloads with a progress window and starts the new version by itself.</p>
<h2 id="spout">Spout2 output built in</h2>
<p>Share the Floppa Studio picture with other apps on the same PC over Spout2, with no delay and no extra encoding, for example for a VTuber app, a second program or a projector tool. It's the official Off World Live plugin {SPOUT_VER}, signed by them and checked during every build. Tools &gt; Spout Output Settings.</p>
<h2 id="input-overlay">Input overlay built in</h2>
<p>Floppa Input Overlay shows your keyboard, mouse and controller on stream. It's built in, so the source works without installing a plugin. It reads your keys through Windows' normal input functions, only on your PC, and never touches a game.</p>
<h2 id="taken-out">What is different from OBS Studio</h2>
<p>What is built in, what is taken out and why is explained on <a href="/vs-obs/">Floppa Studio vs OBS Studio</a>.</p>
{diff_table()}
<h2>What stays</h2>
<ul class="ticks">{kept}</ul>
<h2>Chat</h2>
<p>Reading and answering chat happens in <a href="{STREAMCHAT}" rel="noopener">Floppa StreamChat</a>: Twitch, YouTube, Kick, TikTok and Instagram in one window. Floppa Studio shows that chat on stream with its native <a href="#native">StreamChat chat source</a>. Aitum's online chat docks and the Twitch and YouTube chat docks aren't included.</p>
<h2>Good to know</h2>
<ul class="ticks">
<li><b>Windows 10 and 11, 64-bit</b><span>Built and tested for gaming PCs with an AMD graphics card; x264 works on any PC.</span></li>
<li><b>Settings folder</b><span>Everything is saved in <code>config\\obs-studio</code> inside the Floppa Studio folder.</span></li>
<li><b>Coming from OBS with Aitum Stream Suite?</b><span>Tools &gt; Import from OBS Studio brings over your scenes, profiles and every output with its stream key. OBS itself isn't changed, and your Floppa Studio setup is backed up first.</span></li>
<li><b>Plugins</b><span>OBS plugins can be added to the Floppa Studio folder like in a portable OBS. Plugins that need the parts taken out won't work.</span></li>
<li><b>Help and log files</b><span>Help &gt; Log Files opens your logs. Questions about Floppa Studio go to the <a href="/contact/">contact page</a>, not to OBS support.</span></li>
</ul>
</div>"""
    page("/features/", "Features – Floppa Studio",
         "Multistream and a vertical canvas built in, and a full list of what Floppa Studio takes out of OBS Studio and what it keeps.",
         main, crumb="Features")


# Measured 2026-12-16, method in docs/NUMBERS.md: lines of C/C++ code not built (switched-off parts) plus lines
# deleted by patches/, start-up internet requests in OBS 33.0.3 + Aitum 1.2.6 vs Floppa Studio.
BIG_NUMBERS = [
    ("70,000+", "lines of old code gone", "About a fifth of the Windows code of OBS Studio is not in Floppa Studio: less to load, less that can break."),
    ("1 instead of 5", "internet requests at start", "OBS with Aitum makes five requests at every start (updates, What's New, two lists, Aitum's check). Floppa Studio reads one version number and sends nothing."),
    ("{removed}", "outdated parts removed", "Settings and features for Windows 7 PCs, TV studios and hardware a gaming PC doesn't have, all listed on this page."),
]

# every part taken out (the page lists the main ones; the smaller ones are in the patch notes)
REMOVED_TOTAL = 42

VS_GROUPS = [
    ("Old-PC leftovers", "Every PC that streams today has Direct3D 11 and Windows Graphics Capture. These only kept OBS starting on very old PCs.",
     ["OpenGL renderer", "BitBlt capture", "Windows 7 and 8 code",
      "SLI/Crossfire mode", "Safe Mode"]),
    ("TV studio gear", "Interlaced video, TV frame rates and studio capture cards never come up on a stream.",
     ["Deinterlacing", "29.97 and 59.94 FPS", "44.1 kHz audio",
      "AJA and DeckLink cards", "SRT and RIST"]),
    ("Other hardware", "Built for AMD graphics cards. The AMD encoders (H.264, HEVC, AV1) and x264 stay.",
     ["NVIDIA NVENC and effects", "Intel QuickSync"]),
    ("Background data", "Floppa Studio sends nothing. The only request is reading the newest version number at start.",
     ["Log uploads", "OBS updater, What's New", "Aitum check and ads",
      "Aitum online docks", "List downloads"]),
    ("Stream breakers", "A stream that goes over a platform's limit gets refused.",
     ["Ignore platform limits", "Audio under 128 kbps"]),
    ("Rarely used extras", "Each one is a second way to do the same thing, or something you set up once and forget.",
     ["Studio Mode", "Setup wizard", "Lua and Python scripts", "Virtual camera",
      "VLC, VST and WebRTC", "Account login",
      "Scene Switcher, Captions"]),
]


def big_numbers(link=False):
    removed = REMOVED_TOTAL
    tiles = "".join(f'<div class="bignum"><b>{e(n.format(removed=removed))}</b><strong>{e(t)}</strong><span>{e(d)}</span></div>'
                    for n, t, d in BIG_NUMBERS)
    more = '<p class="small">How these are counted and everything that changed: <a href="/vs-obs/">Floppa Studio vs OBS Studio</a>.</p>' if link else ""
    return f'<div class="bignums">{tiles}</div>{more}'


def vs_obs():
    groups = '<div class="outgrid">' + "".join(f'<div class="outcard"><b>{len(items)}</b><h3>{e(t)}</h3><ul>' + "".join(f"<li>{e(i)}</li>" for i in items) + "</ul></div>" for t, why, items in VS_GROUPS) + "</div>"
    kept = ", ".join(KEPT)
    upd = f"about {REL['updateSizeMB']:.0f} MB" if REL and REL.get("updateSizeMB") else "small"
    main = f"""<div class="wrap narrow prose">
<h1>Floppa Studio vs OBS Studio</h1>
<p class="lede">Floppa Studio is OBS Studio {OBS_VER} made into one ready streaming app: what streamers usually add is built in, and what only exists for old PCs, TV studios or other hardware is taken out of the code.</p>
{big_numbers()}
<h2 id="table">The differences</h2>
{diff_table(upd)}
<p>Picture quality and encoding are exactly OBS's, and game capture uses the same official, signed files (<a href="/anti-cheat/">details</a>). Everything else you know stays: {e(kept)}.</p>
<h2 id="built-in">Built in instead of added later</h2>
<ul class="ticks">
<li><b>Multistream and vertical canvas</b><span>From Aitum Stream Suite {AITUM_VER}, built together with Floppa Studio, without its online parts and ads.</span></li>
<li><b>Stream alerts and chat, native</b><span>Drawn by Floppa Studio itself from <a href="{STREAMCHAT}" rel="noopener">Floppa StreamChat</a>, instead of browser sources that each run a web browser while you play (<a href="/features/#native">details</a>).</span></li>
<li><b>Input overlay and Spout2</b><span>Floppa Input Overlay, and the official Off World Live plugin {SPOUT_VER}.</span></li>
<li><b>Updater and import from OBS</b><span>Updates with a progress window, and your OBS scenes, profiles and stream keys in one step.</span></li>
</ul>
<p>They update together with the app, so a new version never leaves a plugin behind.</p>
<h2 id="taken-out">Taken out, and why</h2>
<p>Removed from the code, not just hidden: parts for old PCs, TV studios and other hardware, anything that sends data, and settings that only make a stream fail.</p>
{groups}
<p>Plus {REMOVED_TOTAL - sum(len(i) for _, _, i in VS_GROUPS)} smaller ones, like extra text and image formats and example files, in the <a href="/patch-notes/">patch notes</a>.</p>
<p class="small">Every change, version by version, is in the <a href="/patch-notes/">patch notes</a>; the source code and every build log are on <a href="{GITHUB}" rel="noopener">GitHub</a>.</p>
</div>"""
    page("/vs-obs/", "Floppa Studio vs OBS Studio – what's different",
         "What Floppa Studio builds in, what it takes out of OBS Studio and why: old-PC parts, TV gear, background uploads and options that break streams.",
         main, crumb="vs OBS")


def anti_cheat():
    files = ["graphics-hook32.dll", "graphics-hook64.dll", "inject-helper32.exe", "inject-helper64.exe",
             "get-graphics-offsets32.exe", "get-graphics-offsets64.exe", "obs-vulkan32.json", "obs-vulkan64.json"]
    flist = "".join(f"<li><code>{f}</code></li>" for f in files)
    main = f"""<div class="wrap narrow prose">
<h1>Game capture and anti-cheat</h1>
<p class="lede">Floppa Studio uses the official, signed OBS game capture files, never its own. That's what anti-cheats allow.</p>
<h2>Why it matters</h2>
<p>Game capture works by loading a small capture file, the hook, into the game. Anti-cheats such as Easy Anti-Cheat, BattlEye or Vanguard only allow hook files that carry the OBS Project's signature. A hook built by anyone else would be blocked, or worse, look like a cheat.</p>
<h2>What the build does</h2>
<ol class="steps">
<li>It downloads the official OBS Studio {OBS_VER} release for Windows from the OBS Project's GitHub.</li>
<li>It checks that file's SHA-256 against the value written in the project's <code>floppa.json</code>.</li>
<li>It checks the signatures of the hook files and copies these official files into Floppa Studio:</li>
</ol>
<ul class="ticks">{flist}</ul>
<p>The capture files that go into games are never changed. Only two old settings were taken out of the source windows: SLI/Crossfire mode in Game Capture and the BitBlt method in Window Capture. Inside every download, <code>README.txt</code> lists these files with their SHA-256 and signer, so you can check them yourself. The build script is public: <a href="{GITHUB}/blob/main/build/build.ps1" rel="noopener">build/build.ps1</a>.</p>
<h2>If a game blocks game capture</h2>
<p>Some games allow no game capture at all, or only from programs they know. Then use <b>Window Capture</b> with the capture method <b>Windows 10 (1903 and up)</b>, or <b>Display Capture</b>. Both only take the picture Windows already shows and never touch the game.</p>
<h2>Game rules</h2>
<p>Streaming and recording a game is allowed in most games. Following the rules of the games and tournaments you play is up to you.</p>
</div>"""
    page("/anti-cheat/", "Game capture and anti-cheat – Floppa Studio",
         "Floppa Studio uses the official, signed OBS game capture files that anti-cheats allow, checked by hash and signature in every build.",
         main, crumb="Game capture")


# Questions and answers: one place for "does it work with X" questions, so the home page stays short. Each entry is
# (question, answer as HTML); the plain-text answer for search engines is made from it.
QA = [
    ("Does Floppa Studio work with a Stream Deck?",
     "<p>Yes. The OBS Studio actions in the Stream Deck app (switch scene, start and stop the stream or recording, mute a "
     "source and so on) work through the WebSocket server, which Floppa Studio keeps complete.</p>"
     "<ol><li>In Floppa Studio open <b>Tools &gt; WebSocket Server Settings</b>, make sure the server is on, press "
     "<b>Show Connect Info</b> and copy the password.</li>"
     "<li>In the Stream Deck app, put an <b>OBS Studio</b> action (for example <b>Scene</b>) on a button. When it asks for "
     "the connection, enter <b>127.0.0.1</b>, port <b>4455</b> and that password.</li></ol>"
     "<p>The Stream Deck app may not find the password by itself the way it does with OBS Studio, because Floppa Studio "
     "keeps its settings in its own folder: type it in once. The server only takes connections from this PC by default, "
     "which is right for a Stream Deck on the same PC. A plain <b>Hotkey</b> button with a shortcut from "
     "<b>Settings &gt; Hotkeys</b> works too, without any connection. The separate multistream outputs (one per "
     "platform) aren't part of the Stream Deck's OBS actions.</p>"),
    ("Does it work with Streamer.bot, Touch Portal and other remote control apps?",
     "<p>Yes, the same way as the Stream Deck: they connect to the WebSocket server (<b>127.0.0.1</b>, port <b>4455</b>, "
     "the password from <b>Tools &gt; WebSocket Server Settings</b>). For an app on another device, such as a tablet, tick "
     "<b>Allow other devices on my network</b> in the same window.</p>"),
    ("Can I bring over my OBS setup?",
     "<p>Yes. If you used OBS with Aitum Stream Suite, <b>Tools &gt; Import from OBS Studio</b> brings over your scenes, "
     "profiles and every output with its stream key in one step. OBS itself isn't changed. Otherwise use <b>Profile &gt; "
     "Export</b> and <b>Scene Collection &gt; Export</b> in OBS, then <b>Import</b> in Floppa Studio. An exported profile "
     "contains your stream keys, so keep those files private.</p>"),
    ("Does it work together with Floppa StreamChat?",
     f"<p>Yes, when both are on the same PC: <a href=\"{STREAMCHAT}\" rel=\"noopener\">Floppa StreamChat</a> connects by "
     "itself, the bottom bar shows <b>StreamChat: connected</b>, and its Instagram Live page can start your Instagram "
     "output. Each app also works fully on its own.</p>"),
]


def plain(answer):
    """The answer as plain text: inline tags go, paragraphs and list items become spaces."""
    text = re.sub(r"</?(b|a)\b[^>]*>", "", answer)
    return " ".join(html.unescape(re.sub(r"<[^>]+>", " ", text)).split())


def questions():
    items = "".join(f"<details><summary>{e(q)}</summary>\n{a}\n</details>\n" for q, a in QA)
    main = f"""<div class="wrap narrow prose">
<h1>Questions</h1>
<p class="lede">Short answers to what people ask most. Something missing? Ask on the <a href="/contact/">contact page</a>.</p>
{items}</div>"""
    faq = {"@context": "https://schema.org", "@type": "FAQPage", "mainEntity": [
        {"@type": "Question", "name": q,
         "acceptedAnswer": {"@type": "Answer", "text": plain(a)}}
        for q, a in QA]}
    page("/questions/", "Questions – Floppa Studio",
         "Does Floppa Studio work with a Stream Deck, Streamer.bot or Touch Portal? Can you bring your OBS setup over? Short answers.",
         main, crumb="Questions", ld=[faq])


def patch_notes():
    def item(x, first):
        vid = "v" + x["version"].replace(".", "-")
        v = x["version"]
        shown = (v.split("-beta.")[0] + " Beta " + v.split("-beta.")[1]) if "-beta." in v else v + " Stable"
        return (f'<li id="{vid}"{" class=\"newest\"" if first else ""}><div class="ver">Version {e(shown)}'
                f'<small>{nice_date(x["date"]) if x.get("date") else "in testing"}</small></div><p>{e(x["notes"])}</p></li>')
    main = f"""<div class="wrap narrow">
<h1>Patch notes</h1>
<p class="lede">Every version in plain language, newest first. Download the newest version on the <a href="/download/">download page</a> and unzip it over the old one; your settings stay.</p>
<ul class="notes">{"".join(item(x, i == 0) for i, x in enumerate(LOG))}</ul>
</div>"""
    page("/patch-notes/", "Patch notes – Floppa Studio",
         f"Every Floppa Studio version in plain language, newest first. The latest is version {VER}, built from OBS Studio {OBS_VER}.",
         main, crumb="Patch notes")


def privacy():
    main = f"""<div class="wrap narrow prose">
<h1>Privacy policy</h1>
<p class="lede">No cookies, no tracking, no ads, no accounts, and Floppa Studio sends nothing to me. Last updated 26 December 2026.</p>
<h2>1. Who is responsible</h2>
<p>KianFloppa, with address and email in the <a href="{IMPRINT}" rel="noopener">legal imprint</a>. You can also write through the <a href="/contact/">contact page</a>.</p>
<h2>2. This website</h2>
<p>This website is hosted by Cloudflare, Inc. (San Francisco, USA) with Cloudflare Pages. To deliver a page, Cloudflare processes your IP address, the date and time, the requested address and your browser name. Legal basis: Art. 6(1)(f) GDPR (a working, secure website). Transfers to the USA rely on the EU-US Data Privacy Framework and standard contractual clauses.</p>
<p>Live visitor counter: while a page is open, it keeps a connection to our counter, which holds your country (as Cloudflare reports it) and the page you are on, only in memory. To count each device once per day, a one-way code is made from your IP address, your browser name and a random value that changes every day; the codes are deleted every day at midnight UTC. Kept are only totals: visits per country and day for 30 days, and the most people online at once. No IP address, cookie or identifier is stored. Legal basis: Art. 6(1)(f) GDPR (visitor statistics without personal profiles); you can object under Art. 21 GDPR.</p>
<h2>3. The download</h2>
<p>The zip file is too big for this website, so it is delivered by GitHub, Inc. (San Francisco, USA) from the project's GitHub releases. GitHub then processes your IP address and request in the same way, under its own privacy statement.</p>
<h2>4. The app</h2>
<p>Floppa Studio runs on your PC and keeps its settings, scenes, stream keys and logs in its own folder. The built-in input overlay reads your keyboard, mouse and controller only on your PC, to draw them on your stream; nothing of it leaves your PC except in the picture you stream. It has no telemetry and no crash or log uploads. Once per start it reads the newest version number from this website (the file release.json, on Linux linux.json), sends nothing about you, and tells you when a new version is out. Otherwise it connects to the internet only for what you set up: the streaming services you send to, browser sources and docks you add, and the bandwidth test if you run it. When you open <b>Help &gt; About</b>, it loads the list of OBS supporters from obsproject.com, like OBS Studio does.</p>
<h2>5. Links to other sites</h2>
<p>Links to GitHub, Patreon, Discord, my other sites and the imprint provider send nothing until you click them. Then their own privacy policies apply.</p>
<h2>6. Email</h2>
<p>If you email me, I use your address and message only to answer you (Art. 6(1)(b) or (f) GDPR) and delete them when they're no longer needed.</p>
<h2>7. Your rights</h2>
<p>You have the right to access (Art. 15 GDPR), rectification (Art. 16), erasure (Art. 17), restriction (Art. 18), data portability (Art. 20) and to object (Art. 21). Write to the email address in the legal imprint. You can also complain to a data protection supervisory authority (Art. 77 GDPR).</p>
</div>"""
    page("/privacy/", "Privacy policy – Floppa Studio",
         "Privacy policy of Floppa Studio and its website: no cookies, no tracking, no telemetry, and the app sends nothing to me. Settings stay on your PC.",
         main, crumb="Privacy policy")


def legal():
    main = f"""<div class="wrap narrow prose">
<h1>Terms</h1>
<h2>Legal imprint</h2>
<p>The legal imprint (Impressum) of KianFloppa is at <a href="{IMPRINT}" rel="noopener">mein.online-impressum.de/kianfloppa</a>.</p>
<h2>License and source code</h2>
<p>Floppa Studio is free software under the <a href="{GITHUB}/blob/main/LICENSE" rel="noopener">GNU General Public License, version 2</a>, like OBS Studio and Aitum Stream Suite, which it is built from. You may use, copy, change and share it under that license. The complete source code of every release, with every change and the build script, is at <a href="{GITHUB}" rel="noopener">github.com/KianFloppa/floppa-studio</a>; each release is tagged there. The fonts on this site are under the SIL Open Font License (<a href="/fonts/OFL-chakra-petch.txt">Chakra Petch</a>, <a href="/fonts/OFL-atkinson-hyperlegible.txt">Atkinson Hyperlegible</a>).</p>
<h2>Credits and trademarks</h2>
<p>OBS Studio is made by the OBS Project and its contributors; Aitum Stream Suite is made by Aitum. Floppa Studio is not made by, endorsed by or connected with either of them, so please don't ask them for help with it. "OBS" and the OBS logo are trademarks of the OBS Project and are not used for Floppa Studio's name or branding. Windows is a trademark of Microsoft Corporation. Other names belong to their owners.</p>
<h2>Game rules</h2>
<p>Following the rules of the games, leagues and tournaments you stream or record is up to you.</p>
<h2>Use at your own risk</h2>
<p>Floppa Studio is given away for free and without any warranty, as the GPL says. Liability is limited as far as the law allows, which for a free gift under German law means intent and gross negligence (&sect; 521 BGB). Nothing here limits liability where the law doesn't allow it.</p>
<h2>Downloads</h2>
<p>The only official download is linked from this site. A file from anywhere else may be changed: check it with the SHA-256 value on the <a href="/download/#check">download page</a>.</p>
</div>"""
    page("/legal/", "Terms – Floppa Studio",
         "Legal imprint, GPL-2.0 license and source code, credits to OBS Studio and Aitum, trademarks and terms of use for Floppa Studio.",
         main, crumb="Terms")


def contact():
    main = f"""<div class="wrap narrow prose">
<h1>Contact</h1>
<p class="lede">For problems, questions, press and business. Please don't ask OBS or Aitum support about Floppa Studio.</p>
<div class="two">
<section><h2>Email</h2><p>My email address is on my <a href="{CONTACT}" rel="noopener">main contact page</a> and in the <a href="{IMPRINT}" rel="noopener">legal imprint</a>. I usually reply within a few days.</p></section>
<section><h2>Quick questions</h2><p>Ask in the <a href="{DISCORD}" rel="noopener">Floppa Discord</a>. Code problems can also go to the <a href="{GITHUB}/issues" rel="noopener">GitHub issues</a>.</p></section>
</div>
<h2>A good bug report has</h2>
<ul class="ticks"><li><b>The Floppa Studio version</b><span>It's in the window title.</span></li>
<li><b>Your log file</b><span>Help &gt; Log Files &gt; Show Log Files, then send the newest file. It contains no stream keys.</span></li>
<li><b>Your Windows version and graphics card</b><span>Both are at the top of the log file.</span></li>
<li><b>What you saw</b><span>A screenshot helps most.</span></li></ul>
<p class="small">What happens with your email is in the <a href="/privacy/">privacy policy</a>.</p>
</div>"""
    page("/contact/", "Contact – Floppa Studio",
         "Contact KianFloppa about Floppa Studio: email for problems, press and business, the Floppa Discord for quick questions, and what a good report needs.",
         main, crumb="Contact")


def not_found():
    main = """<div class="wrap narrow"><h1>Page not found</h1>
<p class="lede">This address doesn't exist (any more). The site has a <a href="/download/">download page</a>, the <a href="/features/">features</a> and the <a href="/anti-cheat/">game capture page</a>.</p></div>"""
    page("/404/", "Page not found – Floppa Studio",
         "This page of the Floppa Studio website doesn't exist. Go to the download page, the features or the game capture page.",
         main, noindex=True)


# ---------------------------------------------------------------- files around the pages

def write(rel, data):
    p = OUT / rel
    p.parent.mkdir(parents=True, exist_ok=True)
    b = data.encode("utf-8") if isinstance(data, str) else data
    if not p.exists() or p.read_bytes() != b:
        p.write_bytes(b)


def icons():
    from PIL import Image
    src = Image.open(ROOT / "assets" / "icon1024.png").convert("RGBA")
    for name, size in (("icon.png", 128), ("favicon.png", 48)):
        buf = io.BytesIO()
        src.resize((size, size), Image.LANCZOS).save(buf, "PNG")
        write(name, buf.getvalue())
    chat = Image.open(ROOT / "assets" / "streamchat256.png").convert("RGBA")
    buf = io.BytesIO()
    chat.resize((144, 144), Image.LANCZOS).save(buf, "PNG")
    write("streamchat.png", buf.getvalue())


def og_image():
    from fontTools.ttLib import TTFont
    from PIL import Image, ImageDraw, ImageFont

    def font(name, size):
        f = TTFont(str(OUT / "fonts" / name))
        f.flavor = None
        b = io.BytesIO()
        f.save(b)
        b.seek(0)
        return ImageFont.truetype(b, size)
    img = Image.new("RGB", (1200, 630), "#1a1d21")
    d = ImageDraw.Draw(img)
    d.rectangle([0, 0, 1200, 8], fill="#ff4757")
    icon = Image.open(ROOT / "assets" / "icon1024.png").convert("RGBA").resize((96, 96), Image.LANCZOS)
    img.paste(icon, (80, 92), icon)
    big = font("chakra-petch-latin-700-normal.woff2", 64)
    d.text((196, 104), "FLOPPA", font=big, fill="#eceef0")
    d.text((196 + d.textlength("FLOPPA ", font=big), 104), "STUDIO", font=big, fill="#ff4757")
    head = font("chakra-petch-latin-700-normal.woff2", 76)
    d.text((80, 250), "Stream everywhere.", font=head, fill="#eceef0")
    d.text((80, 336), "Nothing extra.", font=head, fill="#eceef0")
    body = font("atkinson-hyperlegible-latin-400-normal.woff2", 34)
    d.text((80, 470), "Built from OBS Studio. Multistream and vertical built in.", font=body, fill="#a3abb4")
    d.text((80, 520), "floppastudio.pages.dev", font=font("atkinson-hyperlegible-latin-700-normal.woff2", 34), fill="#ff8f99")
    big_icon = Image.open(ROOT / "assets" / "icon1024.png").convert("RGBA").resize((230, 230), Image.LANCZOS)
    img.paste(big_icon, (900, 215), big_icon)
    buf = io.BytesIO()
    img.save(buf, "PNG")
    write("assets/og.png", buf.getvalue())


HEADERS = """# Security headers (same rules as the other KianFloppa sites: SECURITY.md in floppatreasure-site).
# The only script is the shared footer from /assets, so script-src stays 'self'.
/*
  Strict-Transport-Security: max-age=31536000; includeSubDomains
  Content-Security-Policy: default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:; font-src 'self'; connect-src 'self'; frame-src 'none'; object-src 'none'; base-uri 'self'; form-action 'self'; frame-ancestors 'self'; upgrade-insecure-requests
  X-Frame-Options: SAMEORIGIN
  X-Content-Type-Options: nosniff
  Referrer-Policy: strict-origin-when-cross-origin
  Permissions-Policy: camera=(), microphone=(), geolocation=(), payment=(), usb=(), serial=(), bluetooth=(), interest-cohort=(), browsing-topics=()
  Cross-Origin-Opener-Policy: same-origin-allow-popups
  X-Permitted-Cross-Domain-Policies: none

/release.json
  Cache-Control: no-cache, no-store, must-revalidate
/linux.json
  Cache-Control: no-cache, no-store, must-revalidate
/linux-beta.json
  Cache-Control: no-cache, no-store, must-revalidate
/floppa_studio.bat
  Cache-Control: no-cache
  Content-Type: application/octet-stream
"""


def sitemap_and_more():
    lm_path = ROOT / "tools" / "site_lastmod.json"
    lm = json.loads(lm_path.read_text()) if lm_path.exists() else {}
    urls = []
    for path, htm in sorted(PAGES.items()):
        if path == "/404/":
            continue
        h = hashlib.sha256(htm.encode()).hexdigest()
        old = lm.get(path) or {}
        if old.get("hash") != h:
            lm[path] = {"hash": h, "date": TODAY.isoformat()}
        urls.append(f"<url><loc>{HOST}{path}</loc><lastmod>{lm[path]['date']}</lastmod></url>")
    lm_path.write_text(json.dumps(lm, indent=1, sort_keys=True) + "\n")
    write("sitemap.xml", '<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n' + "\n".join(urls) + "\n</urlset>\n")
    write("robots.txt", f"User-agent: *\nAllow: /\nDisallow: /api/\n\nSitemap: {HOST}/sitemap.xml\n")
    write(INDEXNOW_KEY + ".txt", INDEXNOW_KEY)
    write(GOOGLE_FILE, "google-site-verification: " + GOOGLE_FILE)
    write("llms.txt", f"# Floppa Studio\n\n> {SHORT}\n\nVersion {VER}, built from OBS Studio {OBS_VER} and Aitum Stream Suite {AITUM_VER}. Free, GPL-2.0, Windows 10 and 11, Arch Linux. "
          f"Not made by or connected with the OBS Project or Aitum.\n\n"
          f"- [Download]({HOST}/download/)\n- [Features and what is different from OBS Studio]({HOST}/features/)\n- [Game capture and anti-cheat]({HOST}/anti-cheat/)\n- [Questions (Stream Deck, remote control apps, OBS import)]({HOST}/questions/)\n"
          f"- [Patch notes]({HOST}/patch-notes/)\n- [Privacy policy]({HOST}/privacy/)\n- [Source code]({GITHUB})\n")
    write(".well-known/security.txt", f"Contact: {CONTACT}\nExpires: {(TODAY + datetime.timedelta(days=365)).isoformat()}T00:00:00.000Z\nPreferred-Languages: en, de\nCanonical: {HOST}/.well-known/security.txt\n")
    write("_headers", HEADERS)
    write("floppa_studio.bat", (ROOT / "tools" / "floppa_studio.bat").read_bytes())
    write("floppa_studio_build.bat", (ROOT / "tools" / "floppa_studio_build.bat").read_bytes())   # local build script, updates itself from here   # the setup script updates itself from here


def main():
    (OUT / "assets").mkdir(parents=True, exist_ok=True)
    write("assets/site.css", (SRC / "site.css").read_text(encoding="utf-8"))
    for f in ("kf-footer.css", "kf-footer.js"):   # the shared KianFloppa footer (its only script)
        write("assets/" + f, (SRC / f).read_text(encoding="utf-8"))
    icons()
    og_image()
    home(); download(); features(); vs_obs(); anti_cheat(); questions(); patch_notes(); privacy(); legal(); contact(); not_found()
    for path, htm in PAGES.items():
        write("404.html" if path == "/404/" else (path.strip("/") + "/index.html" if path != "/" else "index.html"), htm)
    sitemap_and_more()
    print(f"site: {len(PAGES)} pages, version {VER}" + (f", {SIZE}" if SIZE else ", not published yet"))


if __name__ == "__main__":
    main()
