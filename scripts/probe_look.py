"""The page as Chrome shows it: wide and as on a phone, in light and dark. Prints the picture as text."""
import base64, pathlib, re, subprocess, sys, tempfile
folder = pathlib.Path(tempfile.mkdtemp())
name, page = sys.argv[1], pathlib.Path(sys.argv[2]).read_text()
tall = int(sys.argv[3])
page = re.sub(r'<meta http-equiv="Content-Security-Policy"[^>]*>', "", page)
measure = """<script>addEventListener('load', () => { const d = document.documentElement; const wide = [...document.querySelectorAll('body *')].filter(e => !e.closest('.wide') && !e.closest('svg') && e.getBoundingClientRect().right > innerWidth + 1).map(e => e.tagName + '.' + e.className); parent.postMessage(location.hash + ' inner ' + innerWidth + ' scroll ' + d.scrollWidth + ' tall ' + d.scrollHeight + ' out ' + JSON.stringify(wide.slice(0, 5)), '*'); });</script>"""
(folder / "light.html").write_text(page.replace("(prefers-color-scheme: dark)", "(width < 1px)").replace("color-scheme: light dark", "color-scheme: light") + measure)
(folder / "dark.html").write_text(page.replace("(prefers-color-scheme: dark)", "all").replace("color-scheme: light dark", "color-scheme: dark") + measure)
frames = [("light", 1100), ("light", 390), ("dark", 390)]
body = "".join(f'<iframe src="{f}.html#{f}{w}" style="width:{w}px;height:{tall}px;border:1px solid red;margin:4px"></iframe>' for f, w in frames)
(folder / "all.html").write_text(f"<body style='margin:0;white-space:nowrap'>{body}<pre id=said></pre><script>addEventListener('message', e => said.textContent += e.data + '\\n')</script>")
chrome = ["google-chrome", "--headless=new", "--no-sandbox", "--disable-gpu", "--hide-scrollbars", "--allow-file-access-from-files", f"--user-data-dir={folder}/profile", "--virtual-time-budget=4000"]
dom = subprocess.run([*chrome, "--dump-dom", f"file://{folder}/all.html"], capture_output=True, timeout=120).stdout.decode()
print(name, re.findall(r"<pre id=\"?said\"?>(.*?)</pre>", dom, re.S))
subprocess.run([*chrome, f"--screenshot={folder}/all.png", f"--window-size=1920,{tall + 20}", f"file://{folder}/all.html"], capture_output=True, timeout=120)
picture = folder / "all.png"
subprocess.run(["python3", "-m", "pip", "install", "-q", "--break-system-packages", "pillow"], capture_output=True)
try:
    from PIL import Image
    Image.open(picture).convert("P", palette=Image.ADAPTIVE, colors=64).save(folder / "small.png", optimize=True); picture = folder / "small.png"
except ImportError as problem:
    print("no pillow", problem)
data = base64.b64encode(picture.read_bytes()).decode()
print(f"PICTURE {name} {len(data)}")
for at in range(0, len(data), 4000):
    print(f"PIC {name} {data[at:at + 4000]}")
