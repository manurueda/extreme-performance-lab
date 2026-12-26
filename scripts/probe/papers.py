"""Prints pages with Chrome, on Letter and on A4, and says how each sheet begins and ends: papers.py FOLDER PAGE..."""
import base64
import os
import subprocess
import sys

from shots import Browser

PAPERS = {"letter": (8.5, 11), "a4": (8.27, 11.69)}

folder, pages = sys.argv[1], sys.argv[2:]
os.makedirs(folder, exist_ok=True)
browser = Browser()
for page in pages:
    name = os.path.splitext(os.path.basename(page))[0]
    browser.look(page, 1280, "light", script=False)
    for paper, (wide, high) in PAPERS.items():
        path = os.path.join(folder, "%s-%s.pdf" % (name, paper))
        got = browser.ask("Page.printToPDF", preferCSSPageSize=True, printBackground=False, paperWidth=wide, paperHeight=high)
        with open(path, "wb") as out:
            out.write(base64.b64decode(got["data"]))
        text = subprocess.run(["pdftotext", "-layout", path, "-"], capture_output=True, text=True, check=True).stdout
        sheets = [[" ".join(line.split()) for line in sheet.split("\n") if line.strip()] for sheet in text.split("\f")]
        sheets = [sheet for sheet in sheets if sheet]
        print("--- %s on %s: %d sheets" % (name, paper, len(sheets)))
        for nth, sheet in enumerate(sheets[:12]):
            print("  %d begins %-50s ends %s" % (nth + 1, repr(sheet[0][:46]), repr(sheet[-1][:60])))
browser.child.kill()
