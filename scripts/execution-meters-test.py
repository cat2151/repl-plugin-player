"""Verify timing telemetry for the load meter on the real engine, with and without late batches."""
import runpy
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
POLL = .1
LIGHT, HEAVY = 0, 1
# Both tracks grow: while the callback thread is busy with the lighter one, a worker has to
# take the heavier one, and only a track on a worker makes the engine discard the batch.
STEP = {LIGHT: 2, HEAVY: 6}
MAX_HEAVY = 160


def poll(observe, count):
    observations = []
    for _ in range(count):
        time.sleep(POLL)
        observations.append(observe())
    return observations


def stages(observation, stage):
    return [t for t in observation['processingTimings'] if t['stage'] == stage]


def late_block(observation):
    return observation.get('lateBatch', {}).get('block')


def late_tracks(batch):
    return [t['track'] for t in batch['tracks'] if t['late']]


def check_on_time(observations, track_count):
    for observation in observations:
        assert {'deadlineMisses', 'droppedTimings'} <= observation.keys(), observation
        assert any(t['frames'] > 0 and t['sampleRate'] > 0 for t in stages(observation, 5)), observation
        assert {t['track'] for t in stages(observation, 1)} == set(range(track_count)), observation
    assert len({late_block(o) for o in observations}) == 1, 'A batch was late without load'


def overload(add_effects, observe):
    """Adds effects until the engine discards every batch; returns the heavy track's count."""
    heavy = 0
    while True:
        assert heavy < MAX_HEAVY, f'{heavy} effects do not make every batch late'
        for track, count in STEP.items():
            add_effects(track, count)
        heavy += STEP[HEAVY]
        observe()  # Drop the records from before and during the change.
        observations = poll(observe, 5)
        if all(stages(o, 5) and not stages(o, 1) for o in observations):
            break
    # Past the deadline by a margin, so that the completed duration is clearly over it too.
    for track, count in STEP.items():
        add_effects(track, count)
    observe()
    return heavy + STEP[HEAVY]


def check_late(observations, previous):
    fresh, completed, running = 0, [], 0
    for observation in observations:
        batch = observation.get('lateBatch')
        assert batch, observation
        fresh += batch['block'] != previous
        previous = batch['block']
        budget = batch['frames'] * 1000 / batch['sampleRate']
        load = {t['track']: t['durationMs'] / budget for t in batch['tracks']}
        assert late_tracks(batch) == [HEAVY], batch
        if batch['completed']:
            assert max(load, key=load.get) == HEAVY and load[HEAVY] >= .8, (load, batch)
            completed.append(load[HEAVY])
        else:
            assert 0 < load[HEAVY] <= .9, (load, batch)
            running += 1
    assert fresh >= .9 * len(observations), f'{fresh} new late batches in {len(observations)} polls'
    assert completed and running, (completed, running)
    return f'{fresh}/{len(observations)} polls new, {len(completed)} completed at ' \
           f'{min(completed):.0%}-{max(completed):.0%}, {running} still running'


def main():
    cells = dict(cell.split('\n', 1) for cell in
                 (ROOT / 'tests/e2e/execution-meters.js').read_text(encoding='utf-8').split('// %% ')[1:])
    session = runpy.run_path(str(ROOT / 'scripts/cli-test.py'))['Session']()
    try:
        def observe():
            return session.evaluate(cells['observe'])

        def add_effects(track, count):
            session.evaluate(f"({cells['addEffects']})({track}, {count})")

        session.evaluate(cells['setup'])
        track_count = int(session.evaluate(cells['trackCount']))
        time.sleep(1)
        observe()
        check_on_time(poll(observe, 20), track_count)
        print('PASS execution meters: every track has timings, no late batch')

        effects = overload(add_effects, observe)
        previous = late_block(observe())
        print(f'PASS execution meters: {effects} effects,', check_late(poll(observe, 30), previous))

        session.evaluate(cells['stop'])
        session.finish()
    finally:
        session.kill()


if __name__ == '__main__':
    main()
