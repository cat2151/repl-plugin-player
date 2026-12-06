# ADR 0069: 拡張は毎 frame の `update` と終了時の `exit` を受け、全 track を `Frame.tracks` で読む

- 状態: 採用
- 決定者: user（track-scales 専用の集計を本体から消し、全 track を読むだけの汎用の field に替えて mascot もそれを読むこと・channel 10 を打楽器とみなす規則が本体と DLL の2か所に分かれるのを受け入れ、`extension-api` に共通の関数を置かないこと・終了時に1回呼ぶ口を `Extension` に足すこと・表示中を知らせる event は描画 process の振る舞いが変わるなら本体に残すこと・voicevox の「cell を書き換えて再実行する」指示を Rust の型で返すこと）。毎 frame の口・DLL を読む時刻・`Frame.tracks` の中身・DLL の検査を本体の test から probe で呼ぶ形は AI の設計
- 関連: [0011](0011-extensions-cloned-into-workspace.md)（DLL を読む時刻をこの ADR が変える）、[0058](0058-mascot-window-follows-pane.md)（event）、[0060](0060-mascot-uses-audio-clip-singing-intervals.md)（歌の区間）、[0067](0067-pane-code-in-pane-dir-behind-thin-entries.md)（test を持つ crate を増やさない）、[0068](0068-dll-data-model-boundary-json-on-second-layer.md)（方針）

## 決定

1. `Extension` に `update: Option<fn(bool, Option<&tracks::Tracks>)>` と `exit: Option<fn()>` を持たせる。本体は毎 frame、pane を描く前に、読んである DLL の `update` を全部呼ぶ。1つめの引数は「その pane が layout にあり（背面のタブ・浮いた窓も含む）、本体が閉じかけていない」。`exit` は本体の終了時か `Extensions` の drop で、読んである DLL にだけ1回呼ぶ。
2. pane が layout にある拡張の DLL は、描く前でも `update` のために読む（0011 の「最初に描くとき」を「layout にあるとき、または描くとき」に変える）。
3. `Frame.tracks`（`Extension.tracks` で求める）は全 track の clip を、本体の解釈を挟まずに渡す: track の id・名前・mix に入るか、clip の範囲（beat）・mute・MIDI の note（pitch・channel・開始・終わり）・audio の path と読んだ時点の音源の秒、transport の tempo・再生中か・loop。再生位置は、frame の時刻まで進めた `playhead` と、読んだ時点の `read_playhead`・`read_at` の両方を渡す。
4. 表示中を知らせる event（`Local\mascot-render-repl-running-v1`）は本体が起動から終了まで持つ（0058）。
5. DLL は `test = false` のまま、DLL の中の検査は本体の test が DLL の `#[no_mangle]` の probe を `crate::extension::probe` で引いて行う。期待値は本体の test が持つ。DLL の static を経る検査は単独 process の E2E に置く。

## 理由

- 1: mascot は pane が layout にあるだけで歌に合わせて動き、pane を閉じた frame で停止を送る（0058）。`show` は描かれる pane にしか呼ばれないので、背面のタブでは口が止まり、閉じたことも分からない。描画 process を止める worker の join と kill は、毎 frame の `false` では行えない。
- 2: 1 のために、pane が描かれる前から DLL が要る。
- 3: 集計済みの値を pane ごとに渡すと、本体が層の中身を解釈する（0068）。進めた再生位置は track-scales の鳴っている和音に、読んだ時点の値は mascot の送る拍（E2E が snapshot の値と 0.001 拍以内で比べる）に要る。DLL の側で進めると `View::playhead_after` の規則が2か所になる。
- 4: 描画 process は 100 ms ごとにこの event の有無を見て、有る間は自分の窓の描画を止める。作る時刻を pane を最初に描いたときにすると、pane を開かない間は描画 process の窓が DAW の上に出たままになり、0058 の「アプリが起動している間は抑える」が崩れる。
- 5: DLL を rlib にもする案と test を持つ crate を足す案は、0007・0067（user）の「DLL の package は test を持たない」「test を持つ crate を増やさない」に反する。`cargo test` では多くの harness が同じ DLL の static の `update` を並行して呼ぶので、static を経る検査は取り合って揺れる。

## 却下した案

- **`show` の中だけで mascot を動かす。** 理由1。背面のタブで口パクが止まり、閉じても停止が届かない。
- **track-scales の集計済みの数（`Frame.track_pitches`）を残し、mascot 用に別の field を足す。** 理由3。
- **MIDI clip だけを渡し、歌の区間は別の口にする。** 歌の区間は audio clip から出る（0060）ので、同じ「全 track を読む口」で足りる。
- **event を DLL が持つ。** 理由4。

## 結果

- 同じ規則・形式を読む code が本体と DLL に1つずつある: channel 10 の打楽器の判定（本体の `is_drum_track` と track-scales）、`.singing.json`（本体が書き、mascot が読む）、cat-smf-editor の `settings.toml` の `voicevox_port`（本体の合成と voicevox の pane の一覧の取得）と `status.json`（mascot の描画 process の自動起動）。値や形式の正本は file 1つ。
- voicevox の pane の歌手一覧は、取れた後は本体を再起動するまで取り直さない。合成の `/singers` の取得は pane の一覧を入れ替えない。
- `extension-api` の型を変えたら `LIST` の symbol の版を上げる。古い `builtin.dll` を読むと `GetProcAddress failed` か access violation で落ちるので、DLL を直したら `-p` を付けずに workspace 全体で build してから test する。
