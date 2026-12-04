# ADR 0050: Event List の編集は UAPMD の履歴に載せ、Undo は UAPMD に任せる

- 状態: 採用
- 決定者: user（Event List で event を削除・書き換え・挿入し、Undo できること。依存への補修が要るときは止めること）。書き換えの経路と Undo の持ち方は AI の設計
- 関連: [0048](0048-event-list-rows-in-clip-pane.md)、[0049](0049-event-list-requests-in-clip-pane.md)

## 決定

1つの `Edit` 依頼を、UAPMD の `sequencer.beginCompound` と `endCompound` で囲んだ `timeline.removeUmpEvent`（添字の大きい順）と `timeline.addUmpEvent` にする。途中で失敗したら `cancelCompound` する。Undo は `sequencer.undo()` を呼ぶ。C++ の shim も `patches/uapmd/` も足さない。

## 理由

この経路は uapmd-app の編集と同じ `replaceMidiClipContent` を履歴に載る origin で呼ぶ。compound で囲むと、複数の event の書き換えが1回の `undo` で戻る。UAPMD の履歴をそのまま使うので、pane の中に編集前の event 列を控える必要が無い。

Undo は project 全体の履歴なので、pane の編集の後に cell が project を変えていれば、そちらが戻る。uapmd-app と同じ振る舞いとして受け入れた。

## 却下した案

- 既存の shim `timeline.replaceMidiClip` で clip を丸ごと置き換える。履歴に載らない origin で書くので、続く `undo` が置き換えより前の状態へ戻り、置き換えが消える。
- pane の中に編集前の event 列を控えて戻す。UAPMD の Undo と別の履歴ができ、cell の変更と順序が食い違う。
- `repl.pianoRoll` の編集を使う。note 単位で、CC や program change を扱えない。

## 結果

`replaceMidiClipContent` は clip の長さを content に合わせるので、末尾の event を消すと clip が縮み、clip の外へ足すと伸びる。Undo で戻る。
