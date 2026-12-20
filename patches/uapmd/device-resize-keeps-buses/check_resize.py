"""Play after each of several device size changes, in fresh CLI processes, on the real engine."""
import argparse
from pathlib import Path
import runpy

ROOT = Path(__file__).resolve().parents[3]


def play(cells, Session):
    session = Session(100)
    try:
        session.evaluate(cells['setup'])
        left = 1
        while left:
            result = session.evaluate(cells['round'])
            assert result['rendered'] == result['requested'], result
            left = result['left']
        session.finish()
    finally:
        try:
            session.kill()
        except OSError:
            pass  # the pipes of a crashed child cannot be flushed


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--runs', type=int, default=4)
    runs = parser.parse_args().runs
    cells = dict(cell.split('\n', 1) for cell in
                 Path(__file__).with_name('resize.js').read_text(encoding='utf-8').split('// %% ')[1:])
    Session = runpy.run_path(str(ROOT / 'scripts/cli-test.py'))['Session']
    failed = 0
    for run in range(runs):
        try:
            play(cells, Session)
        except (AssertionError, OSError) as error:
            failed += 1
            print(f'run {run + 1}: {error!r}')
    assert not failed, f'{failed} of {runs} runs failed'
    print(f'PASS device resize: {runs} runs')


if __name__ == '__main__':
    main()
