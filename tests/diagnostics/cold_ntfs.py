"""Exercise the private Windows CLI on a disposable synthetic NTFS tree without an app."""
import json
import os
from pathlib import Path
import re
import runpy
import stat
import subprocess
import sys
import tempfile

HERE = Path(__file__).absolute().parent
TEST = runpy.run_path(str(HERE / "cold_tests.py"))
V, IMAGE = TEST["module"], TEST["image"]
require = V["require"]
BOOT = V["digest"](b"synthetic next boot")
# The disposable collector sees an unreserved synthetic event. No System log access.
EVENT = r"""
$ErrorActionPreference = 'Stop'
if ([IO.DriveInfo]::new($PWD.Drive.Name).DriveFormat -cne 'NTFS') { exit 9 }
function Get-WinEvent {
    [pscustomobject]@{
        Properties=@([pscustomobject]@{Value=[uint32]0}); Version=1; RecordId=1
        TimeCreated=[DateTime]::UtcNow.AddMilliseconds(-[Environment]::TickCount64)
    } | Add-Member -MemberType ScriptMethod -Name Dispose -Value {} -PassThru
}
"""


def exercise(root, pwsh):
    scripts = root / "tests/diagnostics"
    scripts.mkdir(parents=True)
    for name in ("cold_validate.py", "cold_import.py", "cold_windows.ps1"):
        (scripts / name).write_bytes(V["read_private"](HERE / name))
    data = root / "target/phase1-diag"
    series, shared, sources = data / ("cold-" + IMAGE), data / "cold-boots", data / ("cold-evidence-" + IMAGE)
    witness = series / "witness.json"

    def command(mode, code=0, stage="read-only series check"):
        if mode.startswith("--"):
            script = "cold_import.py" if mode in ("--check", "--publish-reviewed") else "cold_validate.py"
            argv = [sys.executable, "-I", "-B", scripts / script, mode, "--sha256", IMAGE]
        else:
            require(mode in ("-Preflight", "-Observe") and not (root / "target/release").exists())
            ps = EVENT + f"& ./tests/diagnostics/cold_windows.ps1 {mode} -ExpectedSha256 {IMAGE}\nexit $LASTEXITCODE"
            argv = [pwsh, "-NoProfile", "-NonInteractive", "-Command", ps]
        result = subprocess.run(argv, cwd=root, timeout=20, capture_output=True, input=(BOOT + "\n").encode())
        require(result.returncode == code, f"Unexpected synthetic exit for {mode}")
        if code == 1 and mode != "--preflight":
            expected = {
                "-Observe": f"No observation accepted ({stage}).",
                "--reviewed": "Cold evidence missing, incomplete or inconsistent. No result.",
                "--publish-reviewed": "Incomplete, unsafe, changed or conflicting cold evidence. Nothing published.",
            }
            require(not result.stdout and result.stderr.strip() == expected[mode].encode())
            return None
        require(BOOT.encode() not in result.stdout)
        return json.loads(result.stdout)

    require(command("--preflight", 2)["state"] == "missing-calibration")
    require(not data.exists())
    series.mkdir(parents=True)
    shared.mkdir()
    files, evidence = TEST["independent"](20)
    warm = json.loads(files["calibration.json"])["boot"]
    (shared / (warm + ".claim")).write_bytes(b'{"observed":false}')
    last = json.loads(evidence["20.json"])["boot"]
    for name, raw in files.items():
        if not name.startswith(last):
            (series / name).write_bytes(raw)
            if name.endswith(".claim"):
                (shared / name).write_bytes(b'{"observed":true}')
    ready = command("-Preflight")
    require(ready["candidates"] == 19 and ready["preflight"] == "local-checks-passed" and not sources.exists())
    command("-Observe", 1, "trusted release tree")  # Passed the guard. No release directory exists.
    (shared / (last + ".claim")).write_bytes(b'{"observed":true}')
    (series / (last + ".claim")).write_bytes(files[last + ".claim"])
    require(command("--preflight", 1)["state"] == "invalid-setup-or-series")
    command("-Observe", 1)  # Unpaired claim.
    (series / (last + ".json")).write_bytes(files[last + ".json"])
    require(command("-Preflight", 2)["state"] == "awaiting-witness")
    command("-Observe", 1)  # Trial 21.
    require(len(list(shared.iterdir())) == 21 and {p.name for p in series.iterdir()} == files.keys())

    sources.mkdir()
    for name, raw in evidence.items():
        if isinstance(raw, str):
            n, kind = name.split(".")
            raw = f"synthetic-{int(n)}-{kind}".encode()
            require(V["digest"](raw) == evidence[name])
        (sources / name).write_bytes(raw)
    require(command("--check")["matched"] == 20 and not witness.exists())
    command("--reviewed", 1)
    require(command("--publish-reviewed")["published"])
    original = witness.read_bytes()
    command("--publish-reviewed", 1)
    require(command("--reviewed")["originals_rechecked"] == 20)
    for name in ("setup.bin", "01.cold", "10.display", "20.json"):
        path = sources / name
        raw = path.read_bytes()
        path.write_bytes(raw + b" ")
        command("--reviewed", 1)
        path.write_bytes(raw)
    alias = root / "alias"
    alias.hardlink_to(sources / "01.cold")
    command("--reviewed", 1)
    alias.unlink()
    proof = sources / "20.display"
    proof.rename(alias)
    command("--reviewed", 1)
    alias.rename(proof)
    require(witness.read_bytes() == original and not list(data.glob("cold-import-*")))
    require(command("--reviewed")["p95_us"] == [299_899, 300_000])


if __name__ == "__main__":
    require(os.name == "nt" and "CI" not in os.environ and len(sys.argv) == 2)
    shell = Path(sys.argv[1])
    require(shell.name.lower() == "pwsh.exe" and shell.is_absolute() and re.fullmatch("[a-zA-Z]:", shell.drive))
    require(V["directory_present"](shell.parent))
    info = shell.lstat()
    require(stat.S_ISREG(info.st_mode) and not info.st_file_attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT)
    target = HERE.parents[1] / "target"
    require(re.fullmatch("[a-zA-Z]:", target.drive))
    require(V["directory_present"](target.parent) and V["directory_present"](target))
    with tempfile.TemporaryDirectory(prefix="qa-cold-synthetic-", dir=target) as folder:
        exercise(Path(folder), shell)
    print("PASS synthetic NTFS preflight, automatic refusal, publish-once and independent revalidation.")
