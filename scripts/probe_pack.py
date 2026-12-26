"""What is in the archive, without building the programs: something small goes in the place of each one."""
import importlib.util, json, pathlib, subprocess, sys, tarfile
spec = importlib.util.spec_from_file_location("package", "scripts/package.py")
package = importlib.util.module_from_spec(spec); spec.loader.exec_module(package)
target = pathlib.Path(json.loads(package.run("cargo", "metadata", "--format-version", "1", "--no-deps"))["target_directory"]) / "release"
names = subprocess.run([sys.executable, "scripts/package.py", "--list"], stdout=subprocess.PIPE, text=True).stdout.split()
kept = {}
real = subprocess.run
def fake(command, **more):
    if command[:2] == ["cargo", "build"]:
        target.mkdir(parents=True, exist_ok=True)
        for name in names:
            (target / name).write_bytes(b"x")
        return None
    return real(command, **more)
subprocess.run = fake
sys.argv = ["package.py", "/tmp/dist"]
print("ends with", package.main())
for path in pathlib.Path("/tmp/dist").glob("*.tar.gz"):
    with tarfile.open(path) as archive:
        print([(one.name.split("/")[-1], one.size, oct(one.mode)) for one in archive.getmembers() if "cc-" not in one.name.split("/")[-1]], len(archive.getmembers()))
        inside = [one for one in archive.getmembers() if one.name.endswith("prices.toml")][0]
        print("the same prices:", archive.extractfile(inside).read() == pathlib.Path("crates/cc-past/prices.toml").read_bytes())
