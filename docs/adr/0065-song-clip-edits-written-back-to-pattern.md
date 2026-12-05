# ADR 0065: Song の clip の編集も pattern へ書き戻し、同じ pattern の他の配置の clip へ写す

- 状態: 採用
- 決定者: user（Song の clip を Event List・step sequencer で編集したら pattern に書き戻し、同じ pattern の他の配置にも反映する、という AI 提案を承認）。書き戻しの検出、写し方、undo の扱いは AI の設計
- 関連: [0062](0062-pattern-song-in-memory-rendered-to-timeline.md)（決定7を Song の clip へ広げる）、[0048](0048-event-list-rows-in-clip-pane.md)、[0057](0057-timeline-heavy-part-read-by-changed-clip.md)

## 決定

1. 書き戻しの対象を、試聴 clip に加えて Song が書いた clip へ広げる。Song の clip ごとに、その配置の pattern を控えておく。
2. きっかけは 0062 決定7と同じく timeline の読み込みで、`Arc<ClipData>` が前回と `ptr_eq` で違う clip だけ中身を作り直し、pattern と違うときだけ差し替える。
3. 差し替えた pattern の他の配置の clip は、ID を変えずに中身だけを `timeline.replaceMidiClip` で置き換える。編集された clip 自身は書き直さない。
4. 1回の読み込みで同じ pattern の clip が2つ以上変わっていたら、配置の順で最初の clip を採り、残りはそれで上書きする。

## 理由

- 配置の左クリックと再生中の追従で Event List に Song の clip が映るので、そこで編集すると、次の `▶` で Song を書き直したときに編集が消えていた。
- 全体の読み直しでは変わっていない clip の `Arc` も作り直されるので、`ptr_eq` だけでは編集された clip を特定できない。pattern との中身の比較で、写した先の clip（pattern と同じ中身）を編集と取り違えない。
- 3: Song 全体を書き直すと clip の ID が全部変わり、編集中の clip も作り直される。`replaceMidiClip` は ID を保ち、`Internal` の変更として UAPMD の履歴に入らないので、undo 1回で Event List の編集だけが戻り、戻った中身が同じ経路で他の配置へ写る。

## 却下した案

- **書き戻しの後に Song 全体を書き直す。** 編集した clip の ID が変わり、書き直すたびに clip の作成が履歴に積まれて undo が clip の作成を取り消すようになる。
- **Song の clip を読み取り専用にする。** Event List は track の clip を全部出す作り（0048）で、Song の clip だけを編集できなくする仕組みが新しく要る。

## 結果

- 他の配置へ写すとき、`replaceMidiClip` がその track を flush するので、再生中はその track で鳴っている音がそこで切れる。
- 同じ pattern の2つの配置を1回の読み込みの間に別々に編集すると、片方の編集は残らない。
