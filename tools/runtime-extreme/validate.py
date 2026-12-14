"""Run a command against committed source and preserve an immutable result."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import time


def run(source, output, command, environment=None):
    source = Path(source).resolve()
    output = Path(output).resolve()
    output.mkdir(parents=True, exist_ok=False)
    def git(*args):
        return subprocess.check_output(['git', '-C', str(source), *args], text=True).strip()
    if git('status', '--porcelain=v1', '--untracked-files=all'):
        raise ValueError('Commit source before validation')
    commit, tree = git('rev-parse', 'HEAD'), git('rev-parse', 'HEAD^{tree}')
    env = os.environ.copy()
    env.update(environment or {})
    started = time.time()
    with (output / 'run.log').open('xb') as log:
        result = subprocess.run(command, cwd=source, env=env, stdout=log, stderr=subprocess.STDOUT)
    unchanged = git('rev-parse', 'HEAD') == commit and not git('status', '--porcelain=v1', '--untracked-files=all')
    record = dict(source=str(source), source_commit=commit, source_tree=tree, command=command,
                  environment=environment or {}, exit_code=result.returncode, source_unchanged=unchanged,
                  seconds=time.time()-started, log_sha256=hashlib.sha256((output/'run.log').read_bytes()).hexdigest(),
                  status='TESTED' if result.returncode == 0 and unchanged else 'BLOCKED')
    (output/'result.json').write_text(json.dumps(record, indent=2)+'\n', encoding='utf-8')
    print(json.dumps(record))
    return 0 if record['status'] == 'TESTED' else 1


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--source', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--environment', type=Path)
    parser.add_argument('command', nargs=argparse.REMAINDER)
    args = parser.parse_args()
    command = args.command[1:] if args.command[:1] == ['--'] else args.command
    raise SystemExit(run(args.source, args.output, command,
                         json.loads(args.environment.read_text(encoding='utf-8-sig')) if args.environment else None))
