"""Assemble an isolated engineering runtime for validation; never a release archive."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import shutil
import subprocess

UPSTREAM = '88d765f726927340520885a15d95ec960cc3e2ce'
PATCH = '181ada1b6893b5457e3820b719612a6767b2fd78470e5437c73d964ccc5160f6'


def sha(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def shader_members(source, compiled):
    text = (source/'crates/larp-gpu/src/shader_replace.rs').read_text(encoding='utf-8')
    retired = set(re.findall(r'"([0-9a-f]{16}\.(?:compute|pixel|vertex|mesh))"',
        re.search(r'const RETIRED:\s*&\[&str\]\s*=\s*&\[(.*?)\];', text, re.S).group(1)))
    members = []
    for file in sorted((source/'shaders/replace').iterdir()):
        if file.suffix not in {'.hlsl', '.views', '.interface'} or file.stem in retired:
            continue
        if not re.fullmatch(r'[0-9a-f]{16}\.(compute|pixel|vertex|mesh)', file.stem):
            raise ValueError('Invalid replacement source: '+file.name)
        output = compiled/(file.stem+'.dxil' if file.suffix == '.hlsl' else file.name)
        if not output.is_file():
            raise ValueError('Missing compiled replacement: '+str(output))
        members.append(output)
    if not members:
        raise ValueError('No matching compiled shaders')
    return members


def assemble(source, executable, dependencies, compiled, output):
    source, executable, dependencies, compiled, output = [p.resolve() for p in (source, executable, dependencies, compiled, output)]
    def git(*args):
        return subprocess.check_output(['git', '-C', str(source), *args], text=True).strip()
    if git('status', '--porcelain=v1', '--untracked-files=all'):
        raise ValueError('Runtime source must be committed')
    commit, tree = git('rev-parse', 'HEAD'), git('rev-parse', 'HEAD^{tree}')
    data = executable.read_bytes()
    for marker in [f'ARGENLARP-PERFORMANCE:{commit};', f'ARGENLARP-INTEGRATION:{PATCH};', f'VODKA-BUILD-ID:argenlarp-{commit[:12]};']:
        if marker.encode() not in data:
            raise ValueError('Executable does not identify this exact source: '+marker)
    baseline = commit == '727a66869af3d928bceea976643f4b651062d127'
    runtime_version = '0.5.4' if baseline else '0.6.0'
    upstream = '901ec6ca149c3440dbd732abfc98f64d00438ffe' if baseline else UPSTREAM
    version = subprocess.check_output([str(executable), '--version'], text=True).strip()
    if version != f'argenlarp {runtime_version}+argenlarp.perf-dev':
        raise ValueError('Unexpected CLI identity: '+version)
    if output.exists() or output.is_relative_to(source):
        raise ValueError('Use a new staging directory outside source')
    shaders = shader_members(source, compiled)
    pins = {(name.lower(), digest.lower()) for name, digest in re.findall(
        r"New-RuntimeFile '([^']+)' '([0-9a-fA-F]{64})'", (source/'scripts/get-runtimes.ps1').read_text(encoding='utf-8-sig'))}
    required = ['D3D12', 'fsr', 'SDL3.dll', 'sdl3-license.txt']
    for name in required:
        member = dependencies/name
        if not member.exists():
            raise ValueError('Missing runtime dependency: '+name)
        for file in member.rglob('*') if member.is_dir() else [member]:
            if file.is_file() and (file.name.lower(), sha(file)) not in pins:
                raise ValueError('Dependency differs from upstream publisher pin: '+str(file))
    output.mkdir(parents=True)
    shutil.copy2(executable, output/'argenlarp.exe')
    for name in required:
        member = dependencies/name
        if member.is_dir():
            shutil.copytree(member, output/name)
        else:
            shutil.copy2(member, output/name)
    (output/'shader-replace').mkdir()
    for file in shaders:
        shutil.copy2(file, output/'shader-replace'/file.name)
    manifest = dict(configuration_schema=1, runtime_provider='vodka', runtime_version=runtime_version,
        runtime_commit=upstream, runtime_tag='v'+runtime_version, source_commit=commit, source_tree=tree,
        runtime_executable='argenlarp.exe', runtime_sha256=sha(output/'argenlarp.exe'), cli_version=version,
        target_architecture='x86_64-pc-windows-msvc', origin='derived-source-build',
        build_id='argenlarp-'+commit[:12], integration_patch_sha256=PATCH, f10_integration=True,
        runtime_binary_is_pristine=False, verification_timestamp=__import__('datetime').datetime.now(__import__('datetime').timezone.utc).isoformat(),
        validation_status='PARTIALLY IMPLEMENTED', gameplay_status='BLOCKED', release_status='BLOCKED',
        dependency_manifest=[dict(path=f.relative_to(output).as_posix(), bytes=f.stat().st_size, sha256=sha(f), required=True)
            for f in sorted(output.rglob('*')) if f.is_file()])
    (output/'runtime-manifest.json').write_text(json.dumps(manifest, indent=2)+'\n', encoding='utf-8')
    print(json.dumps(manifest, indent=2))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ['source', 'executable', 'dependencies', 'compiled', 'output']:
        parser.add_argument('--'+name, type=Path, required=True)
    args = parser.parse_args()
    assemble(args.source, args.executable, args.dependencies, args.compiled, args.output)
