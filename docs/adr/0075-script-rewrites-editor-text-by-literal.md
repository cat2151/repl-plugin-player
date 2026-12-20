# ADR 0075: script からのエディタの書き換えは、最後に実行した所かエディタ全体にちょうど1か所ある文字列の置き換えだけにし、エディタは次の frame で同じ置き換えをする

- 状態: 採用
- 決定者: user（Step Sequencer で編集した drum pattern を、エディタに貼られた cell の `mml:` に書き戻すこと・snippet の file は書き換えないこと・編集ごとに書き換えて作り直すこと・`repl.editor.replace(old, new)` を足すこと・最後に実行した cell の中を先に探すこと）。渡し方と undo の積み方は AI の設計
- 関連: [0074](0074-pane-browses-through-script-handler.md)（pane から script の handler へ）、[0051](0051-step-sequencer-write-path.md)（Step Sequencer の編集）

## 決定

1. `repl.editor.replace(old, new)` は、最後に実行した所（cell・snippet・選択など）の中に `old` がちょうど1か所にあればそれを、無ければエディタ全体でちょうど1か所にある `old` を、1回の undo step で置き換える。どちらでもなければ error にし、エディタは変えない。GUI が無ければ error。`old` は候補の配列でもよく、最後に実行した所で全部の候補を順に探してから、エディタ全体を探す。
2. script が走る間 `Editor` は engine を貸しているので、script はエディタの文字列の写しを書き換え、`Editor` が次の frame の頭で同じ置き換えを自分の文字列に当てる。間に打たれて見つからなくなったら、その置き換えは当てずに error を出す。最後に実行した所の範囲は、文字列が変わるたびに前後の一致から付け直す。
3. 置き換えは focus・scroll・折りたたみを変えず、caret は元の文字に付いていく。undo には置き換える前の文字列だけを積む。
4. どこを書き換えるかは script が literal の文字列で持つ（`builtin/lib/cell-literal.js`）。最後に書いた literal、前に書いた literal（新しい順）を候補として渡す。
5. cell を再実行したら、前の実行が track に置いた pattern の clip と開いている Step Sequencer をそのまま引き継ぐ。cell の `mml:` がその clip の物でなければ、cell の方で clip を置き直す。

## 理由

- Step Sequencer を key で操作している最中に書き戻すので、focus を移すとその key が奪われる。
- egui の undo は文字列と caret の組で比べる。置き換えた後の文字列まで積むと、エディタをクリックして caret が動いた後の最初の `Ctrl+Z` は caret を戻すだけで、文字列が戻らない。
- エディタの `Ctrl+Z` は cell だけを戻すので、次の編集が探す literal は最後に書いた物とは限らない。
- 1: 同じ snippet を2回選ぶと同じ literal が2つの cell に並び、動いているのは後から実行した方である。候補を1つずつ渡すと、エディタの `Ctrl+Z` の後に、最後に書いた literal を持つもう一方の cell の方が先に見つかって書き換わる。
- 5: 引き継がないと、開いたままの Step Sequencer の編集が、error も無く cell にも音にも入らない。食い違うときに cell を正とするのは、user が実行したのがその文字列だから。

## 却下した案

- **cell を番号や marker で指して中身を丸ごと渡す。** 書き換えのたびに user が cell の他の所へ打った文字を消し得るうえ、script が cell の全文を持つことになる。
- **script に、自分を実行した cell の範囲を渡して指させる。** 編集で動く範囲を script ごとに持つことになる。最後に実行した所はエディタが1つだけ持てば済む。
- **既にある `ScriptEditor::write_cell`・`replace_code` を使う。** どちらもエディタへ focus を移す。
- **再実行のたびに clip を置き直す。** 同じ pattern でも、Step Sequencer の `Ctrl+Z` が打ち込みでなく置き直しから戻す。

## 結果

- 同じ literal を持つ cell が2つあり、その後で別の cell を実行していると書き戻さない。error を task から出し、音の作り直しは続ける。
- 置き換えの後、エディタに focus を戻してから1秒以内に打ち始めた文字は、置き換えと同じ undo step にまとまる。
