"""Pages in a real Chrome, without scripts, by its own protocol: narrow and wide, light and dark, closed and open.

    t_chrome.py [--shots FOLDER] PAGE.html...
"""

import base64
import json
import os
import select
import shutil
import subprocess
import sys
import tempfile
import time

LOOK = r"""(() => {
  const wide = document.documentElement.clientWidth, found = {};
  const say = (what, one) => { (found[what] ||= []).push(one); };
  const name = (one) => `${one.tagName.toLowerCase()}.${one.className.baseVal ?? one.className} “${(one.textContent || "").trim().slice(0, 40)}”`;
  if (document.documentElement.scrollWidth > wide) say("the page moves to a side", document.documentElement.scrollWidth);
  for (const one of document.querySelectorAll("main *")) {
    const box = one.getBoundingClientRect();
    if (!box.width || !box.height) continue;
    if (!one.closest(".scroll") && !one.closest(".who span") && !one.closest("summary bdi") && (box.right > wide + 1 || box.left < -1)) say("gets out of the screen", `${name(one)} ${box.left | 0}..${box.right | 0}`);
  }
  for (const one of document.querySelectorAll(".scroll")) if (one.scrollWidth > one.clientWidth + 1) say("a table that moves inside of its box", `${one.scrollWidth} in ${one.clientWidth}: ${name(one.querySelector("thead"))}`);
  for (const track of document.querySelectorAll(".track")) {
    const all = [...track.querySelectorAll(":scope > span")].map((one) => one.getBoundingClientRect()).filter((one) => one.width);
    all.sort((a, b) => a.left - b.left);
    all.forEach((one, at) => { if (at && one.left < all[at - 1].right - 1) say("words over words", track.textContent.slice(0, 60)); });
  }
  // How much each text differs from what is behind it, by WCAG.
  const part = (c) => { c /= 255; return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4; };
  const light = ([r, g, b]) => 0.2126 * part(r) + 0.7152 * part(g) + 0.0722 * part(b);
  const read = (text) => { const all = text.match(/[\d.]+/g).map(Number); return all.length < 4 ? [...all, 1] : all; };
  const over = (top, below) => [0, 1, 2].map((at) => top[at] * top[3] + below[at] * (1 - top[3]));
  let least = 99, who = "", texts = 0;
  const walk = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  while (walk.nextNode()) {
    const one = walk.currentNode.parentElement;
    if (!walk.currentNode.data.trim() || !one.getClientRects().length || one.closest("style,title")) continue;
    const layers = [];
    for (let at = one; at; at = at.parentElement) layers.push(read(getComputedStyle(at).backgroundColor));
    const behind = layers.reverse().reduce((below, top) => over(top, below), [255, 255, 255]);
    const ink = over(read(getComputedStyle(one).color), behind);
    const [a, b] = [light(ink), light(behind)].sort((x, y) => y - x);
    const much = (a + 0.05) / (b + 0.05);
    texts++;
    if (much < least) { least = much; who = name(one); }
  }
  const small = [...document.querySelectorAll("main *")].filter((one) => one.childNodes.length && [...one.childNodes].some((n) => n.nodeType === 3 && n.data.trim()) && one.getClientRects().length).reduce((least, one) => Math.min(least, parseFloat(getComputedStyle(one).fontSize)), 99);
  for (const key in found) found[key] = { many: found[key].length, some: found[key].slice(0, 3) };
  return JSON.stringify({ wide, tall: document.documentElement.scrollHeight, found, least: +least.toFixed(2), who, texts, small, ink: getComputedStyle(document.documentElement).color, paper: getComputedStyle(document.documentElement).backgroundColor, details: document.querySelectorAll("details").length, font: getComputedStyle(document.body).fontFamily.slice(0, 40) });
})()"""


def browser():
    if os.environ.get("CHROME"):
        return os.environ["CHROME"]
    for name in ("google-chrome", "google-chrome-stable", "chromium", "chromium-browser"):
        if shutil.which(name):
            return shutil.which(name)
    mac = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
    return mac if os.path.exists(mac) else None


class Chrome:
    def __init__(self, program, own):
        (self_in, to), (back, self_out) = os.pipe(), os.pipe()
        for fd in (self_in, self_out):
            os.set_inheritable(fd, True)

        def ready():
            a, b = os.dup(self_in), os.dup(self_out)
            os.dup2(a, 3)
            os.dup2(b, 4)

        self.child = subprocess.Popen([program, "--headless=new", "--remote-debugging-pipe", f"--user-data-dir={own}", "--no-first-run", "--no-sandbox", "--disable-gpu", "--disable-dev-shm-usage",
                                       "--disable-background-networking", "--disable-component-update", "--disable-sync", "--no-default-browser-check", "--use-mock-keychain", "about:blank"],
                                      stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, preexec_fn=ready, close_fds=False)
        os.close(self_in)
        os.close(self_out)
        self.to, self.back, self.n, self.left, self.events, self.session = to, back, 0, b"", [], None
        target = self.ask("Target.createTarget", url="about:blank")["targetId"]
        self.session = self.ask("Target.attachToTarget", targetId=target, flatten=True)["sessionId"]

    def message(self, until):
        while b"\0" not in self.left:
            ready, _, _ = select.select([self.back], [], [], max(0, until - time.time()))
            if not ready:
                raise TimeoutError("Chrome does not answer")
            more = os.read(self.back, 1 << 20)
            if not more:
                raise EOFError("Chrome has gone")
            self.left += more
        one, self.left = self.left.split(b"\0", 1)
        return json.loads(one)

    def ask(self, method, **params):
        self.n += 1
        call = {"id": self.n, "method": method, "params": params}
        if self.session:
            call["sessionId"] = self.session
        said = json.dumps(call).encode() + b"\0"
        while said:
            said = said[os.write(self.to, said) :]
        until = time.time() + 60
        while True:
            one = self.message(until)
            if one.get("id") == self.n:
                if "error" in one:
                    raise RuntimeError(f"{method}: {one['error']}")
                return one["result"]
            self.events.append(one)

    def wait(self, method):
        until = time.time() + 60
        while not any(one.get("method") == method for one in self.events):
            self.events.append(self.message(until))

    def close(self):
        try:
            self.session = None
            self.ask("Browser.close")
        except (OSError, EOFError, TimeoutError, RuntimeError):
            pass
        try:
            self.child.wait(10)
        except subprocess.TimeoutExpired:
            self.child.kill()


def main():
    words = sys.argv[1:]
    shots = None
    if words and words[0] == "--shots":
        shots, words = words[1], words[2:]
        os.makedirs(shots, exist_ok=True)
    program = browser()
    if not program:
        print("there is no Chrome here")
        return
    with tempfile.TemporaryDirectory(prefix="chrome-", ignore_cleanup_errors=True) as own:
        chrome = Chrome(program, own)
        print("  ", chrome.ask("Browser.getVersion")["product"] if chrome.session is None else "Chrome is ready")
        for method in ("Page.enable", "Network.enable", "Log.enable", "Runtime.enable"):
            chrome.ask(method)
        chrome.ask("Emulation.setScriptExecutionDisabled", value=True)
        for page in words:
            for wide in (360, 1200):
                for look in ("light", "dark"):
                    chrome.ask("Emulation.setDeviceMetricsOverride", width=wide, height=800, deviceScaleFactor=2 if wide == 360 else 1, mobile=wide == 360)
                    chrome.ask("Emulation.setEmulatedMedia", features=[{"name": "prefers-color-scheme", "value": look}])
                    chrome.events.clear()
                    chrome.ask("Page.navigate", url="file://" + os.path.abspath(page))
                    chrome.wait("Page.loadEventFired")
                    see = lambda: json.loads(chrome.ask("Runtime.evaluate", expression=LOOK, returnByValue=True)["result"]["value"])
                    closed = see()
                    if shots:
                        size = {"x": 0, "y": 0, "width": wide, "height": min(closed["tall"], 9000), "scale": 1}
                        shot = chrome.ask("Page.captureScreenshot", format="png", captureBeyondViewport=True, clip=size)["data"]
                        with open(os.path.join(shots, f"{os.path.basename(page)[:-5]}-{wide}-{look}.png"), "wb") as out:
                            out.write(base64.b64decode(shot))
                    chrome.ask("Runtime.evaluate", expression="document.querySelectorAll('details').forEach((one) => { one.open = true; })")
                    opened = see()
                    asked = sorted({one["params"]["request"]["url"][:60].replace(os.path.dirname(os.path.abspath(page)), "…") for one in chrome.events if one.get("method") == "Network.requestWillBeSent"})
                    said = [one["params"]["entry"]["text"][:150] for one in chrome.events if one.get("method") == "Log.entryAdded"]
                    print(f"  {os.path.basename(page)} {wide} {look}: tall {closed['tall']} (open {opened['tall']}), least contrast {opened['least']} at {opened['who']}, smallest letter {opened['small']}, ink {closed['ink']} on {closed['paper']}")
                    print(f"      asked for {asked}; said {said}")
                    for how, one in (("closed", closed), ("open", opened)):
                        for what, some in one["found"].items():
                            print(f"      {how}: {what}: {some['many']} times: {some['some']}")
        chrome.close()


if __name__ == "__main__":
    main()
