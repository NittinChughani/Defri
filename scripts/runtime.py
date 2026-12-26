"""Build-only Windows x64 resources. No download code ships in Defri."""
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
from zipfile import ZipFile

ROOT = Path(__file__).resolve().parents[1]
DEST = ROOT / "src-tauri/runtime"
CACHE = Path(os.environ.get("DEFRI_CACHE", Path.home() / ".defri-build"))
GH = "https://github.com/ggml-org"
HF = "https://huggingface.co"
VISION = HF + "/unsloth/Qwen3.5-0.8B-GGUF/resolve/6ab461498e2023f6e3c1baea90a8f0fe38ab64d0/"
FILES = {
    "speech.zip": (GH + "/whisper.cpp/releases/download/v1.9.2/whisper-bin-x64.zip",
                   "49dcc16de826f20bd53d44f947a1ae49dfa81f86cad67a64d80820cb192d674a"),
    "vision.zip": (GH + "/llama.cpp/releases/download/b13718/llama-b13718-bin-win-cpu-x64.zip",
                   "ca89c205048e38ec40f2408b8b9d1b5092db20c12e1ad4c71596c2c6f96a5c78"),
    "speech/multi.bin": (HF + "/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-small-q5_1.bin",
                           "ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb"),
    "vision/model.gguf": (VISION + "Qwen3.5-0.8B-Q4_K_M.gguf",
                          "bd258782e35f7f458f8aced1adc053e6e92e89bc735ba3be89d38a06121dc517"),
    "vision/projector.gguf": (VISION + "mmproj-F16.gguf",
                              "56e4c6cfe73b0c82e3e82bc518d7591997e61d81f723fc41a586f4fa69ea2453"),
}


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


def build():
    CACHE.mkdir(exist_ok=True, parents=True)
    for folder in ("speech", "vision"):
        (DEST / folder).mkdir(exist_ok=True, parents=True)
    for name, (url, expected) in FILES.items():
        print("Checking", name, flush=True)
        source = fetch(url, expected)
        if name.endswith(".zip"):
            with ZipFile(source) as archive:
                for item in archive.namelist():
                    f = Path(item).name
                    if f.startswith("ggml-cpu-") and f.endswith(".dll") or f in {
                        "ggml-base.dll", "ggml.dll", "libomp.dll", "LICENSE-LLVM-OpenMP",
                        "whisper.dll", "whisper-cli.exe", "llama.dll", "llama-common.dll",
                        "llama-server-impl.dll", "llama-server.exe", "mtmd.dll"
                    }:
                        (DEST / Path(name).stem / f).write_bytes(archive.read(item))
        else:
            shutil.copyfile(source, DEST / name)
    if os.name == "nt":
        redist()
    shutil.copyfile(ROOT / "docs/Runtime.txt", DEST / "Notices.txt")
    shutil.copyfile(ROOT / "docs/Inter-LICENSE.txt", DEST / "Inter.txt")


if __name__ == "__main__":
    build()
