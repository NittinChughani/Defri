"""Verify all Windows resources for integration tests and offline packaging."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import sys
from zipfile import ZipFile

ROOT = Path(__file__).resolve().parents[1]
DEST = ROOT / "src-tauri/runtime"
CACHE = Path(os.environ.get("DEFRI_CACHE", Path.home() / ".defri-build"))
GH = "https://github.com/ggml-org"
FILES = {
    "vision.zip": (GH + "/llama.cpp/releases/download/b13718/llama-b13718-bin-win-cpu-x64.zip",
                   "ca89c205048e38ec40f2408b8b9d1b5092db20c12e1ad4c71596c2c6f96a5c78"),
    "english.whl": ("https://files.pythonhosted.org/packages/c0/4c/deb0861f7da9696f8a255f1731bb73e9412cca29c4b3888a3fcb2a930a59/vosk-0.3.45-py3-none-win_amd64.whl",
                    "6994ddc68556c7e5730c3b6f6bad13320e3519b13ce3ed2aa25a86724e7c10ac"),
    "english.zip": ("https://alphacephei.com/vosk/models/vosk-model-small-en-us-0.15.zip",
                    "30f26242c4eb449f948e42cb302dd7a686cb29a3423a8367f99ff41780942498"),
}
for pack in json.loads((ROOT / "src-tauri/packs.json").read_text()):
    FILES[pack["name"]] = (pack["url"], pack["sha256"])


def english(source, wheel):
    with ZipFile(source) as archive:
        for item in archive.namelist():
            rel = Path(item)
            if item.endswith("/") or ".." in rel.parts or rel.is_absolute():
                continue
            if wheel:
                if rel.suffix != ".dll":
                    continue
                destination = DEST / "english" / rel.name
            else:
                destination = DEST / "english/model" / Path(*rel.parts[1:])
            destination.parent.mkdir(parents=True, exist_ok=True)
            destination.write_bytes(archive.read(item))


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def fetch(url, expected):
    path = CACHE / expected
    if path.exists() and digest(path) == expected:
        return path
    with tempfile.TemporaryDirectory(dir=CACHE) as tmp:
        download = Path(tmp) / "download"
        subprocess.run(["curl", "-fsSL", "--proto", "=https", "--retry", "3",
                        "--max-time", "1200", "-o", str(download), url], check=True)
        if digest(download) != expected:
            raise ValueError("Invalid runtime asset digest for " + url)
        download.replace(path)
    return path


def redist():
    # Use app-local copies from the Visual Studio redistributable directory.
    tool = Path(os.environ["ProgramFiles(x86)"]) / "Microsoft Visual Studio/Installer/vswhere.exe"
    vs = subprocess.check_output([tool, "-latest", "-products", "*", "-requires",
        "Microsoft.VisualStudio.Component.VC.Tools.x86.x64", "-property", "installationPath"],
        text=True).strip()
    for lib in ("msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll", "vcomp140.dll"):
        path = sorted((Path(vs) / "VC/Redist/MSVC").glob("*/x64/Microsoft.VC*/" + lib))[-1]
        for folder in ("speech", "vision"):
            shutil.copyfile(path, DEST / folder / lib)


def speech():
    # Keep the interpreter isolated. No pip, PATH edits or model hub access at run time.
    target = DEST / "speech"
    source = fetch("https://www.python.org/ftp/python/3.12.10/python-3.12.10-embed-amd64.zip",
                   "4acbed6dd1c744b0376e3b1cf57ce906f9dc9e95e68824584c8099a63025a3c3")
    with ZipFile(source) as archive:
        archive.extractall(target)
    (target / "python312._pth").write_text("python312.zip\n.\npackages\n", encoding="ascii")
    packages = target / "packages"
    if packages.exists():
        shutil.rmtree(packages)
    subprocess.run([sys.executable, "-m", "pip", "install", "--disable-pip-version-check",
                    "--require-hashes", "--only-binary=:all:", "--no-deps", "--no-compile",
                    "--platform", "win_amd64", "--implementation", "cp", "--python-version", "3.12",
                    "--abi", "cp312", "--target", str(packages), "-r", str(ROOT / "scripts/speech.lock")],
                   check=True)
    shutil.rmtree(packages / "bin", ignore_errors=True)
    for path in list(packages.rglob("tests")):
        if path.is_dir():
            shutil.rmtree(path)
    shutil.copyfile(ROOT / "scripts/recognize.py", target / "recognize.py")
    model = target / "model"
    model.mkdir(exist_ok=True)
    base = FILES["speech/model/model.bin"][0].rsplit("/", 1)[0]
    support = {
        "config.json": "b0253ea6c0d3bea6b1e19e91a02acfd3b53f4467362efcb5a3e6b16c9b3a9b7e",
        "preprocessor_config.json": "7ccc62c6f2765af1f3b46c00c9b5894426835a05021c8b9c01eecb6dfb542711",
        "tokenizer.json": "297b13372ac43916285644fb9687add3cc62ee2a1adb60da3dc25cc94c1871fd",
        "vocabulary.json": "c69260f2ab26d659b7c398f9a2b2b48ed0df16c3b47d7326782fd9cba71690c1"
    }
    for name, sha in support.items():
        shutil.copyfile(fetch(base + "/" + name, sha), model / name)


def build():
    CACHE.mkdir(exist_ok=True, parents=True)
    for folder in ("speech", "vision"):
        (DEST / folder).mkdir(exist_ok=True, parents=True)
    speech()
    for name, (url, expected) in FILES.items():
        print("Checking", name, flush=True)
        source = fetch(url, expected)
        if name.startswith("english."):
            english(source, name.endswith(".whl"))
        elif name.endswith(".zip"):
            with ZipFile(source) as archive:
                for item in archive.namelist():
                    f = Path(item).name
                    if f.startswith("ggml-cpu-") and f.endswith(".dll") or f in {
                        "ggml-base.dll", "ggml.dll", "libomp.dll", "LICENSE-LLVM-OpenMP",
                        "llama.dll", "llama-common.dll",
                        "llama-server-impl.dll", "llama-server.exe", "mtmd.dll"
                    }:
                        (DEST / Path(name).stem / f).write_bytes(archive.read(item))
        else:
            shutil.copyfile(source, DEST / name)
    # The upstream GNU C++ DLL includes over 20 MiB of debug sections.
    # Never edit the cached wheel. Run recognition tests on the staged DLL.
    strip = shutil.which("strip")
    if strip and "GNU" in subprocess.check_output([strip, "--version"], text=True):
        subprocess.run([strip, "--strip-debug", DEST / "english/libstdc++-6.dll"], check=True)
    if os.name == "nt":
        redist()
        subprocess.run([str(DEST / "speech/python.exe"), "-IB", "recognize.py", "--check"],
                       cwd=DEST / "speech", check=True, timeout=60)
    shutil.copyfile(ROOT / "docs/Runtime.txt", DEST / "Notices.txt")
    shutil.copyfile(ROOT / "docs/Inter-LICENSE.txt", DEST / "Inter.txt")


if __name__ == "__main__":
    build()
