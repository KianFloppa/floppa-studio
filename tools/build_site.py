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
_OUT_VERS = [json.loads(p.read_text(encoding="utf-8"))["version"] for p in (REL_PATH, _BETA_PATH) if p.exists()]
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
<script src="/assets/kf-footer.js?v={asset_v('kf-footer.js')}" defer></script>"""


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
SHORT = ("Free streaming app for Windows, built from OBS Studio with multistream and a vertical canvas built in, "
         "and the parts a gaming PC doesn't need taken out.")
APP_LD = {
    "@context": "https://schema.org", "@type": "SoftwareApplication", "name": "Floppa Studio",
    "description": SHORT, "applicationCategory": "MultimediaApplication", "operatingSystem": "Windows 10, Windows 11",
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
    ("Multistream to several platforms at once", "plugin to install", "built in (Aitum Stream Suite)"),
    ("Vertical canvas (TikTok, Instagram, Shorts)", "plugin to install", "built in (Aitum Stream Suite)"),
    ("Settings folder", "in your user profile", "next to the app, so an OBS install is never touched"),
    ("Game capture hook", "official, signed", "the same official, signed files"),
    ("AJA and DeckLink capture cards", "yes", "taken out"),
    ("NVIDIA NVENC and NVIDIA effects, Intel QuickSync", "yes", "taken out (AMD encoders and x264 stay)"),
    ("CoreAudio AAC (a Mac encoder)", "yes", "taken out (FFmpeg AAC stays)"),
    ("VLC video source, VST audio plugins, WebRTC output", "yes", "taken out"),
    ("Lua and Python scripts", "yes", "taken out"),
    ("Automatic Scene Switcher, Captions, FreeType text", "yes", "taken out (Output Timer and the normal Text source stay)"),
    ("Virtual camera", "yes", "taken out"),
    ("Updater, What's New window, crash and log uploads", "yes", "taken out; a short notice when a new version is out"),
    ("Service list and capture list downloads", "from the OBS servers", "come with each release"),
    ("Aitum version check (sent an install ID, showed partner ads)", "with the plugin", "taken out"),
    ("Aitum online docks (chat, activity, info, portal, overlays)", "with the plugin", "taken out"),
    ("Twitch and YouTube account login", "yes", "not included; stream keys work as usual"),
    ("Stream alerts", "browser source (for example StreamElements)", "native source, no browser runs for it (with Floppa StreamChat)"),
    ("Chat on stream", "browser source (for example ChatIS)", "native source, no browser runs for it (with Floppa StreamChat)"),
    ("Reconnecting after a drop", "stops after 25 tries", "never stops, at least every 10 seconds"),
    ("AMD encoder settings", "keyframes, preset, profile and B-frames to fill in yourself", "set to the best values for you (expert fields in Settings, Advanced)"),
    ("Default style", "dark grey", "OLED: true black"),
    ("Stream status", "one status for the main stream", "a dot per platform: green with the speed, yellow while connecting or the delay fills, red while reconnecting"),
    ("Input overlay (keys, mouse, controller on stream)", "plugin to install", "built in (Floppa Input Overlay)"),
    ("Spout2 output (share the picture with other apps)", "plugin to install", "built in (official Off World Live plugin)"),
    ("Program name, texts and icon", "OBS", "FloppaStudio.exe, Floppa Studio texts in English, own icon"),
    ("Compiler settings", "standard", "full inlining and whole-program optimization"),
    ("Aitum mode tabs and toolbar", "emoji icons, donate heart", "plain text, no emoji"),
    ("Auto-Configuration Wizard", "first start, Tools menu, new profiles", "taken out; Floppa Studio comes with its own settings, 60 FPS"),
    ("OpenGL renderer (fallback for old PCs)", "selectable", "taken out; always Direct3D 11"),
    ("Ignore streaming service recommendations", "checkbox", "taken out; the platforms' limits are always followed"),
    ("Downscale filters", "Bilinear, Area, Bicubic, Lanczos", "always Lanczos, the sharpest"),
    ("FPS choices", "10 values, whole and fractional numbers", "30, 60 or your own whole number"),
    ("Deinterlacing", "8 modes for interlaced video", "taken out"),
    ("Window capture methods", "Automatic, Windows Graphics Capture, BitBlt", "Windows Graphics Capture only"),
    ("Game capture SLI/Crossfire mode", "checkbox", "taken out (official capture files unchanged)"),
    ("Safe Mode", "after a crash and in the Help menu", "taken out"),
    ("SRT and RIST streaming", "built in", "taken out"),
    ("Audio sample rate", "44.1 or 48 kHz", "always 48 kHz"),
    ("x264 low CPU usage preset", "in Simple output", "taken out"),
    ("Updates", "OBS updater, update channels, Repair, What's New", "only Floppa Studio's updater: asks UPDATE NOW or SKIP VERSION at start, small update downloads"),
    ("First start", "Auto-Configuration Wizard and an empty setup", "one page: pick camera and microphone, Finish; Desktop Audio, Twitch, YouTube, Kick and TikTok outputs and a ready layout"),
    ("Install", "installer into Program Files (admin prompt)", "installer for your Windows user, no admin prompt; Start menu, uninstaller"),
]
KEPT = ["Game, window and display capture", "Cameras and capture cards that work with Windows", "Desktop and microphone audio, filters",
        "Images, text, browser sources and color sources", "AMD H.264, HEVC and AV1 encoders, and x264",
        "Recording, replay buffer and stream delay", "Scenes, transitions, hotkeys and Studio Mode", "obs-websocket remote control"]


def diff_table():
    rows = "".join(f"<tr><td>{e(a)}</td><td>{e(b)}</td><td>{e(c)}</td></tr>" for a, b, c in DIFF)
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
<div class="hero-cta"><a class="btn-dl" href="/download/">Download for Windows</a> <a class="btn-src" href="{GITHUB}" rel="noopener">{GH_SVG}Source code</a></div>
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


def download():
    if REL and HAS_SETUP:
        card = f"""<a class="btn-dl" href="{SETUP_URL}">Download {SETUP}</a>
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

VS_GROUPS = [
    ("Made for PCs from the Windows 7 era", "Every PC that runs Windows 10 or 11 and streams has Direct3D 11 and Windows Graphics Capture. These parts only existed so OBS still starts on very old PCs, and each one was a setting you could pick by mistake.",
     ["OpenGL renderer (always Direct3D 11)", "BitBlt window capture and the old display capture (Windows Graphics Capture only)",
      "Windows 7 and 8 code and version checks", "Game capture's SLI/Crossfire mode (two-card setups)",
      "Bilinear and Area downscaling (Lanczos and Bicubic stay)", "x264's low CPU usage preset", "Safe Mode after a crash (the crash still goes in the log)"]),
    ("Made for TV and broadcast studios", "Interlaced video, TV frame rates and studio capture cards never come up on a stream to Twitch, YouTube, Kick or TikTok.",
     ["Deinterlacing (8 modes)", "TV and film frame rates (24 NTSC, 25 PAL, 29.97, 59.94 and others): 30, 60 or your own whole number",
      "Fractional FPS", "44.1 kHz audio (always 48 kHz, the video standard)", "AJA and DeckLink capture cards",
      "SRT and RIST streaming (no streaming platform uses them)"]),
    ("Hardware an AMD gaming PC doesn't have", "Floppa Studio is built for AMD graphics cards. The AMD encoders (H.264, HEVC, AV1) and x264 stay.",
     ["NVIDIA NVENC and NVIDIA effects", "Intel QuickSync", "CoreAudio AAC (a Mac encoder)", "Image readers for Mac icons, TGA, WBMP and TIFF in the menus"]),
    ("Things that send data or download in the background", "Floppa Studio sends nothing. The only request of its own is reading the newest version number from this website at start.",
     ["Log and crash log upload to the OBS Project", "OBS's updater, update channels, Repair and the What's New window", "The supporter list download in About",
      "Aitum's version check (sent an install ID and showed partner ads)", "Aitum's online docks and extensions (each one a hidden browser page)",
      "Service list and capture list downloads (they come with each release)"]),
    ("Options that only make a stream fail", "These exist to get around limits, and a stream that goes over a platform's limit gets refused.",
     ["“Ignore streaming service recommendations” (the platforms' limits are always followed)", "Audio bitrates under 128 kbps (320 kbps by default)",
      "The bandwidth test mode"]),
    ("Confusing extras", "Each of these is a whole system most streamers never open, or a second way to do the same thing.",
     ["Studio Mode (preview and program side by side)", "The Auto-Configuration Wizard (Floppa Studio comes set up)",
      "Built-in stream, record, backtrack and virtual camera rows in Outputs (only the platforms are listed)",
      "Lua and Python scripts", "Virtual camera", "VLC video source", "VST audio plugins", "WebRTC/WHIP output",
      "Twitch and YouTube account login (stream keys work as usual)", "The input overlay's second-PC tool (Floppa Studio is a one-PC setup)",
      "British English next to US English (one English)", "Template scenes other than Gaming, and their preview pictures", "The LUT filter's example files",
      "The Automatic Scene Switcher and Captions in the Tools menu (Output Timer stays)", "Text (FreeType 2), a second text source next to the normal Text", "The Luma Wipe transition and its wipe pictures"]),
]


def big_numbers(link=False):
    removed = sum(len(items) for _, _, items in VS_GROUPS)
    tiles = "".join(f'<div class="bignum"><b>{e(n.format(removed=removed))}</b><strong>{e(t)}</strong><span>{e(d)}</span></div>'
                    for n, t, d in BIG_NUMBERS)
    more = '<p class="small">How these are counted and everything that changed: <a href="/vs-obs/">Floppa Studio vs OBS Studio</a>.</p>' if link else ""
    return f'<div class="bignums">{tiles}</div>{more}'


def vs_obs():
    groups = "".join(f'<h3>{e(t)}</h3><p>{e(why)}</p><ul class="ticks">' + "".join(f"<li><b>{e(i)}</b></li>" for i in items) + "</ul>"
                     for t, why, items in VS_GROUPS)
    kept = "".join(f"<li><b>{e(k)}</b></li>" for k in KEPT)
    size = f"{REL['setupSizeMB']:.0f} MB installer" if REL and REL.get("setupSizeMB") else "one download"
    upd = f"about {REL['updateSizeMB']:.0f} MB" if REL and REL.get("updateSizeMB") else "small"
    main = f"""<div class="wrap narrow prose">
<h1>Floppa Studio vs OBS Studio</h1>
<p class="lede">Floppa Studio is OBS Studio {OBS_VER} made into one ready streaming app: the extras streamers usually add are built in, and everything that only exists for old PCs, TV studios or other hardware is taken out of the code. It still works and looks like the OBS you know.</p>
{big_numbers()}
<h2 id="why">What you get from it</h2>
<ul class="ticks">
<li><b>Ready after one page</b><span>Pick your camera and microphone, press Finish: scenes, Desktop Audio, outputs for Twitch, YouTube, Kick and TikTok and the layout are there. No wizard, no plugin hunting.</span></li>
<li><b>One place to go live</b><span>The Outputs dock lists only the platforms, and Start All starts every one that has a stream key. No Studio Mode, no built-in rows to mix up.</span></li>
<li><b>Fewer ways to break a stream</b><span>Settings that only exist for old PCs, TV gear or to get around platform limits are gone, so they can't be picked by mistake.</span></li>
<li><b>Nothing in the background</b><span>No uploads, no install ID, no hidden online pages. The only request is reading the newest version number from this site.</span></li>
<li><b>Alerts and chat without a hidden browser</b><span>Native sources draw your alerts and your chat, instead of browser sources that each run a web browser while you play (<a href="/features/#native">details</a>).</span></li>
<li><b>Never stops reconnecting</b><span>After a drop, the main stream and every platform keep trying, at least every 10 seconds, for as long as it takes. OBS stops after 25 tries.</span></li>
<li><b>Updates that don't interrupt your game</b><span>Update checks answer with a small overlay in the corner of the screen that never takes the focus, so your game keeps running.</span></li>
<li><b>Small updates you can watch</b><span>Updates come inside the app with a progress window, and when the browser engine hasn't changed the download is {upd} instead of the whole app.</span></li>
<li><b>Same game capture</b><span>The official, signed OBS capture files of the same version, so anti-cheats treat it like OBS (<a href="/anti-cheat/">details</a>).</span></li>
</ul>
<p>Picture quality and encoding are exactly OBS's, so your stream looks the same. What's better is everything around it: less to set up, less that can go wrong, nothing running in the background.</p>
<h2 id="built-in">Built in instead of added later</h2>
<p>In OBS these are plugins you find, download and keep matching your OBS version yourself. In Floppa Studio they come in the same download, are built for exactly this version and update together with the app, so a new version never leaves one behind.</p>
<ul class="ticks">
<li><b>Multistream and vertical canvas</b><span>From Aitum Stream Suite {AITUM_VER}, built from its source code together with Floppa Studio, with its online parts, ads and update checks taken out and Floppa Studio's own changes added (the one-page setup, the default outputs, a request that lets <a href="{STREAMCHAT}" rel="noopener">Floppa StreamChat</a> start Instagram Live).</span></li>
<li><b>Input overlay</b><span>Floppa Input Overlay, Floppa Studio's own: keyboard, mouse and controller on stream.</span></li>
<li><b>Spout2 output</b><span>The official Off World Live plugin {SPOUT_VER}, signed by them and checked during every build.</span></li>
<li><b>Updater</b><span>Floppa Studio's own: asks UPDATE NOW or SKIP VERSION at start, shows a progress window with speed and time left, checks every download's SHA-256 and starts the new version by itself.</span></li>
<li><b>Import from OBS</b><span>For people who used OBS with Aitum Stream Suite: scenes, profiles and every output with its stream key come over in one step (Tools menu).</span></li>
<li><b>Installer</b><span>{size} for your Windows user, no admin prompt, with a Start menu entry and an uninstaller.</span></li>
</ul>
<p>Chat isn't built in on purpose: chat from every platform in one window, with its own stream overlay, is <a href="{STREAMCHAT}" rel="noopener">Floppa StreamChat</a>'s job.</p>
<h2 id="taken-out">Taken out, and why</h2>
<p>These are removed from the code, not just hidden.</p>
{groups}
<h2 id="defaults">Different defaults</h2>
<ul class="ticks">
<li><b>60 FPS</b></li><li><b>Audio 48 kHz, 320 kbps</b></li><li><b>Lanczos downscaling</b><span>The sharpest filter.</span></li>
<li><b>Settings next to the app</b><span>Your OBS install and its scenes stay exactly as they are; both can be installed side by side.</span></li>
</ul>
<h2 id="kept">What stays the same</h2>
<ul class="ticks">{kept}</ul>
<h2 id="table">Everything in one table</h2>
{diff_table()}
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
<p class="lede">No cookies, no tracking, no ads, no accounts, and Floppa Studio sends nothing to me. Last updated 14 December 2026.</p>
<h2>1. Who is responsible</h2>
<p>KianFloppa, with address and email in the <a href="{IMPRINT}" rel="noopener">legal imprint</a>. You can also write through the <a href="/contact/">contact page</a>.</p>
<h2>2. This website</h2>
<p>This website is hosted by Cloudflare, Inc. (San Francisco, USA) with Cloudflare Pages. To deliver a page, Cloudflare processes your IP address, the date and time, the requested address and your browser name. Legal basis: Art. 6(1)(f) GDPR (a working, secure website). Transfers to the USA rely on the EU-US Data Privacy Framework and standard contractual clauses.</p>
<h2>3. The download</h2>
<p>The zip file is too big for this website, so it is delivered by GitHub, Inc. (San Francisco, USA) from the project's GitHub releases. GitHub then processes your IP address and request in the same way, under its own privacy statement.</p>
<h2>4. The app</h2>
<p>Floppa Studio runs on your PC and keeps its settings, scenes, stream keys and logs in its own folder. The built-in input overlay reads your keyboard, mouse and controller only on your PC, to draw them on your stream; nothing of it leaves your PC except in the picture you stream. It has no telemetry and no crash or log uploads. Once per start it reads the newest version number from this website (the file release.json), sends nothing about you, and tells you when a new version is out. Otherwise it connects to the internet only for what you set up: the streaming services you send to, browser sources and docks you add, and the bandwidth test if you run it. When you open <b>Help &gt; About</b>, it loads the list of OBS supporters from obsproject.com, like OBS Studio does.</p>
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
    write("llms.txt", f"# Floppa Studio\n\n> {SHORT}\n\nVersion {VER}, built from OBS Studio {OBS_VER} and Aitum Stream Suite {AITUM_VER}. Free, GPL-2.0, Windows 10 and 11. "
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
