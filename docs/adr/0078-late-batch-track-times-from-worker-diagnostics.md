# ADR 0078: 期限切れで捨てられた block の track 別の時間は、UAPMD を直さず worker の診断から拾う

- 状態: 採用
- 決定者: user（重い track を絞り込めること、1つの track が buffer の長さを超えると音が途切れると目で分かること）。診断から拾うこと・`late` を渡すことは AI の設計で、`late` は仮決め
- 関連: [ADR 0033](0033-play-loop-retrigger-by-stop-start.md)（同じ診断を JS から読む）

## 決定

- `repl.test.observe()` と GUI の定期観測に `lateBatch` を足す。engine が期限（並列 worker では buffer の 80%）で捨てた最後の block について、track ごとの処理時間と、期限の時点で処理中だったか（`late`）を渡す。元は `engine->audioWorkers().diagnostic()`。
- 全 track の処理が終わる前の観測でも渡す。そのときの `late` の track の時間は、期限までに経った分だけの下限になるので、`completed` で見分ける。
- host は値を渡すだけにする。同じ block が次の block に替わるまで返り続けるので、2度数えない判定と集計は Rust が持つ。

## 理由

engine は捨てた block に `Track` の計測記録を出さない。`processingTimings` だけを集計すると、音が途切れた瞬間の、原因の track の値が抜ける。診断には track ごとの開始と終了の時刻が既にあり、読むのは 100 ms ごとに1回、0.1 ms 以下で済む。audio thread に処理は足さない。

## 却下した案

- **UAPMD への補修で、期限切れの枝にも `Track` の記録を出させる。** 期限切れの時点では重い track の処理が終わっていないので、時間が決まらない。上流の変更に追従する補修も1つ増える。
- **全 track の処理が終わった診断だけを渡す。** 期限切れが続くと、次の期限切れの診断が前の完了を上書きし、完了を観測できない時間が 0.5〜2 秒続く。途切れ続けている間に負荷の表示が消える。
- **GUI から `__remidy_audio_worker_diagnostics()` を呼ぶ。** 使わない worker 別の値まで、100 ms ごとに JS で組み立てることになる。

## 結果と制限

- 観測の間に捨てられた block が複数あっても、届くのは最後の1件だけで、捨てられた回数は分からない。
- callback 自身の thread が重い track を受け持つと、期限を過ぎても block は捨てられず、`processingTimings` に 80% を超えた値が載る。重い track を見分けるには両方を見る。
- 短い track も、始まるのが遅れて期限の時点で処理中なら `late` になる。
