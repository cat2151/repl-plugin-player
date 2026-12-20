"""Installed-Surge regression for the public script API and native editor lifecycle.

Run after python scripts/build.py. Briefly opens editors; never starts audio. Test data and native
diagnostics live in a temporary directory outside the repository.
"""
import ctypes as c
from ctypes import wintypes as w

from plugin_ui_host import Host, report, run, user32, windows

# Test-owned scripts; built-in snippets may change freely.
CREATE_SURGE = ("globalThis.uiInstrumentId = uapmd.instancing.create('CLAP', 'org.surge-synth-team.surge-xt', "
                "uapmd.sequencer.getTrackInfos()[0].trackId)")
SHOW_SURGE = 'uapmd.instance(uiInstrumentId).showUI()'
EFFECT = ("globalThis.uiEffectId = uapmd.instancing.create('CLAP', 'michaelwillis.dragonfly.hall', "
          "uapmd.sequencer.getTrackInfos()[0].trackId);"
          "if (uiEffectId < 0) throw new Error('effect creation failed')")
SHOW_EFFECT = 'uapmd.instance(uiEffectId).showUI()'


def main(data):
    host = Host(data)
    call, evaluate, pump = host.call, host.evaluate, host.pump
    try:
        host.open()
        instance_id = evaluate(CREATE_SURGE)
        assert instance_id >= 0, 'Creation failed'
        parameters = evaluate(f'uapmd.instance({instance_id}).getParameters()')
        parameter = next(p for p in parameters if not p['isReadonly'] and not p['isDiscrete'])
        safety = call('parameter-safety', instanceId=instance_id, parameterId=parameter['id'])
        assert safety['epoch'] > 0 and safety['stableId'].isdigit(), safety
        assert safety['readonly'] == bool(safety['flags'] & (1 << 3)), safety
        assert safety['discrete'] == bool(safety['flags'] & 1), safety
        assert safety['min'] == parameter['minValue'] and safety['max'] == parameter['maxValue'], safety
        for target, index in [(2147483647, parameter['id']), (instance_id, 2147483647), (instance_id, -1)]:
            try:
                call('parameter-safety', instanceId=target, parameterId=index)
            except RuntimeError:
                pass
            else:
                raise AssertionError(f'Invalid parameter binding accepted: {target}, {index}')
        snippet = SHOW_SURGE
        evaluate(snippet)
        pump(.5)
        assert len(windows()) == 1, windows()
        hwnd = windows()[0]
        assert user32.IsWindowVisible(hwnd), 'Editor did not stay visible'
        child = user32.FindWindowExW(hwnd, None, None, None)
        assert child and user32.IsWindowVisible(child), 'No visible embedded editor'
        client, editor = w.RECT(), w.RECT()
        assert user32.GetClientRect(hwnd, c.byref(client))
        assert user32.GetWindowRect(child, c.byref(editor))
        assert client.right == editor.right - editor.left > 0, (client.right, editor.right - editor.left)
        assert client.bottom == editor.bottom - editor.top > 0
        try:
            evaluate('uapmd.instance(2147483647).showUI()')
            raise AssertionError('Invalid instance was accepted')
        except RuntimeError as error:
            assert 'Plugin instance not found' in str(error)
        evaluate(snippet)
        assert windows() == [hwnd], 'Repeated show recreated the container'
        evaluate('uapmd.instance(uiInstrumentId).hideUI()')
        assert not user32.IsWindowVisible(hwnd)
        evaluate(snippet)
        assert windows() == [hwnd] and user32.IsWindowVisible(hwnd)
        user32.PostMessageW(hwnd, 0x10, 0, 0)  # WM_CLOSE follows the user close-button path.
        pump()
        assert not user32.IsWindowVisible(hwnd), 'Close did not hide the editor'
        evaluate(snippet)
        assert windows() == [hwnd] and user32.IsWindowVisible(hwnd)
        # An effect editor uses the same API.
        evaluate(EFFECT)
        effect_snippet = SHOW_EFFECT
        evaluate(effect_snippet)
        pump()
        assert len(windows()) == 2 and all(user32.IsWindowVisible(h) for h in windows())
        evaluate(effect_snippet)
        assert len(windows()) == 2, 'Repeated effect show recreated the container'
        evaluate('uapmd.instance(uiEffectId).dispose()')
        pump()
        assert windows() == [hwnd], 'Effect disposal affected the instrument window'
        assert evaluate('uapmd.audio.isEngineEnabled()') is False
        evaluate('uapmd.instance(uiInstrumentId).dispose()')
        pump()
        assert not windows(), 'Disposed instance retained its container'
        try:
            evaluate(snippet)
            raise AssertionError('Missing instance was accepted')
        except RuntimeError as error:
            assert 'Plugin instance not found' in str(error)
        # Exit with a visible editor as well as testing explicit disposal.
        evaluate(CREATE_SURGE)
        evaluate(snippet)
        assert len(windows()) == 1
    finally:
        call('close')
    assert not windows(), 'Session shutdown retained its container'
    report('PASS plugin UI: embedded size, repeated show, hide, close, reopen, dispose, shutdown; audio inactive')


if __name__ == '__main__':
    raise SystemExit(run(__file__, main))
