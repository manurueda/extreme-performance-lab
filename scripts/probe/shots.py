"""Opens pages in Chrome, through a pipe: what it asks for, what it complains about, whether it moves sideways, and pictures.

shots.py FOLDER PAGE... leaves FOLDER/NAME-WIDTH-SCHEME.jpg, and says what it saw.
"""
import base64
import json
import os
import subprocess
import sys
import tempfile


class Browser:
    def __init__(self):
        to_read, self.to = os.pipe()
        self.out, from_write = os.pipe()
        self.profile = tempfile.mkdtemp()
        def place():
            # Chrome wants them at 3 and 4.
            a, b = os.dup(to_read), os.dup(from_write)
            a, b = (a if a > 4 else os.dup(a)), (b if b > 4 else os.dup(b))
            a, b = (a if a > 4 else os.dup(a)), (b if b > 4 else os.dup(b))
            os.dup2(a, 3)
            os.dup2(b, 4)
        self.child = subprocess.Popen([os.environ.get("CHROME", "google-chrome"), "--headless=new", "--remote-debugging-pipe", "--no-sandbox", "--disable-gpu", "--no-first-run",
                                       "--disable-dev-shm-usage", "--disable-background-networking", "--hide-scrollbars", "--user-data-dir=" + self.profile, "about:blank"],
                                      stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, close_fds=False, preexec_fn=place)
        os.close(to_read)
        os.close(from_write)
        self.rest, self.number, self.session, self.events = b"", 0, None, []
        target = self.ask("Target.createTarget", url="about:blank")["targetId"]
        self.session = self.ask("Target.attachToTarget", targetId=target, flatten=True)["sessionId"]
        for domain in ("Page", "Runtime", "Log", "Network"):
            self.ask(domain + ".enable")

    def ask(self, method, **parameters):
        self.number += 1
        message = dict(id=self.number, method=method, params=parameters)
        if self.session:
            message["sessionId"] = self.session
        os.write(self.to, json.dumps(message).encode() + b"\0")
        while True:
            one = self.next()
            if one.get("id") == self.number:
                if "error" in one:
                    raise RuntimeError(method + ": " + json.dumps(one["error"]))
                return one["result"]
            self.events.append(one)

    def next(self):
        while b"\0" not in self.rest:
            more = os.read(self.out, 1 << 20)
            if not more:
                raise RuntimeError("the browser went away")
            self.rest += more
        one, self.rest = self.rest.split(b"\0", 1)
        return json.loads(one)

    def run(self, script):
        return self.ask("Runtime.evaluate", expression=script, returnByValue=True, awaitPromise=True)["result"].get("value")

    def look(self, page, width, scheme, script=True, print_=False):
        self.ask("Emulation.setScriptExecutionDisabled", value=not script)
        self.ask("Emulation.setDeviceMetricsOverride", width=width, height=900, deviceScaleFactor=1, mobile=width < 500)
        self.ask("Emulation.setEmulatedMedia", media="print" if print_ else "", features=[dict(name="prefers-color-scheme", value=scheme)])
        self.events = []
        self.ask("Page.navigate", url="file://" + os.path.abspath(page))
        while not any(event.get("method") == "Page.loadEventFired" for event in self.events):
            self.events.append(self.next())
        self.ask("Emulation.setScriptExecutionDisabled", value=False)
        size = self.run("[document.documentElement.scrollWidth, document.documentElement.clientWidth, document.documentElement.scrollHeight]")
        asked = [event["params"]["request"]["url"][:80] for event in self.events if event.get("method") == "Network.requestWillBeSent"]
        said = [json.dumps(event["params"])[:300] for event in self.events if event.get("method") in ("Log.entryAdded", "Runtime.exceptionThrown", "Runtime.consoleAPICalled")]
        return size, [url for url in asked if not url.startswith(("file:", "data:"))], said

    def picture(self, path, height, width, top=0):
        got = self.ask("Page.captureScreenshot", format="jpeg", quality=62, captureBeyondViewport=True, clip=dict(x=0, y=top, width=width, height=height, scale=1))
        open(path, "wb").write(base64.b64decode(got["data"]))


def main():
    folder, pages = sys.argv[1], sys.argv[2:]
    os.makedirs(folder, exist_ok=True)
    browser = Browser()
    for page in pages:
        name = os.path.splitext(os.path.basename(page))[0]
        for width, scheme in ((1280, "light"), (1280, "dark"), (360, "light"), (360, "dark"), (768, "light")):
            size, asked, said = browser.look(page, width, scheme, script=False)
            moves = "MOVES SIDEWAYS " if size[0] > size[1] else ""
            print("%s %d %s: %s%s, asks for %s, says %s" % (name, width, scheme, moves, size, asked, said))
            browser.picture(os.path.join(folder, "%s-%d-%s.jpg" % (name, width, scheme)), min(size[2], 5000), width)
        size, asked, said = browser.look(page, 800, "light", script=False, print_=True)
        got = browser.ask("Page.printToPDF", preferCSSPageSize=True, printBackground=False, pageRanges="1-4")
        open(os.path.join(folder, "%s.pdf" % name), "wb").write(base64.b64decode(got["data"]))
    browser.child.kill()


if __name__ == "__main__":
    main()
