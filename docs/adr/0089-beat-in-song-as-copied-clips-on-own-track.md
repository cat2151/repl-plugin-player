# ADR 0089: 曲に置くビートは result の写しの clip を専用の track に並べ、作り直した result の試聴中は mute する

- 状態: 採用
- 決定者: user（Breakbeat pane のボタンで result を timeline に置き、他の音と一緒に鳴らすこと。別名の wav に写して専用の track に置き、作り直しても残すこと。曲の長さまで繰り返すこと。テンポを整数に揃えること）。track の選び方・mute・pattern の扱いは AI の設計
- 関連: [0074](0074-pane-browses-through-script-handler.md)（pane は key だけを返す）、[0076](0076-edits-cancel-render-results-outside-history.md)（result の clip は undo の履歴に残さない）

## 決定

1. `to timeline` ボタンは key `arrange` を返し、handler が `builtin/lib/breakbeat.js` の `arrange` で result を曲に置く。作り直しと、編集した小節の演奏の間は、終わるのを待ってから置く。
2. result の buffer を押すたびに別名の buffer（`placed-beat-<時刻>.wav`）へ写し、その file の audio clip を先頭から曲の終わりまで並べる。置いた clip は file 名で見分け、もう一度押すと前の clip と置き換える。
3. track は末尾に新しく足す。既に置いてあれば、その track を使い続ける。
4. 置くときに試聴用の result の clip を外す。作り直した result が試聴用の track で loop する間は、置いた track を mute し、次に押したときに戻す。
5. drum pattern の clip は曲の後ろへ置き直す。置き直すときは、前の clip が master track に残したテンポも消す。
6. result のテンポは `tempoScale` を掛けて整数に丸める。曲に MIDI file のテンポが無く、drum pattern も開いていなければ、timeline のテンポもそれにする。

## 理由

- 2: `result.wav` は作り直しのたびに上書きされるので、同じ file を指す clip は作り直しで中身が変わる。
- 3: 空の track には snippet が instrument を載せる。instrument のある track では audio clip の音が instrument に置き換わる。
- 4: 同じ範囲を loop するので、両方を鳴らすと2つのビートが重なる。mute なら、曲のほかの音と合わせて新しい result を聴き比べられる。
- 5: SMF から置いた clip のテンポは、clip を消しても master track に残り、そこを通る曲の MIDI のテンポを変える。
- 6: MML の `t` は整数なので、175.5 のままでは 2 小節で約 8ms ずれる。

## 却下した案

- **試聴用の clip をそのまま繰り返す。** 作り直しがその track の clip を全部外す。
- **作り直したら、置いたビートも自動で置き換える。** 残しておいたビートが、選び直しの途中の物に変わる。
- **drum pattern を loop のテンポで置き、timeline のテンポと揃える。** 編集した小節を試聴する速さが変わる。

## 結果

- 曲を伸ばしても、置いたビートは伸びない。もう一度押すと、伸びた長さで並べ直す。
- 写した file は自動では消えない（2 小節で約 1 MB）。
- drum pattern を開いている間、MIDI の無い曲の timeline のテンポは 120 のままになる。
