# UAPMDの実行中ジョブをJSに返す

UAPMDの `MutationJob` は実行中の結果をJSONの `null` として保持する。`mutationJobValue` がオブジェクトと配列専用の `choc::json::parse` で読み取るため、プラグインを復元するRedoなど、完了前にJSへ返る操作で例外になる。スカラーも読める `parseValue` を使うと、結果が空でもジョブIDと状態を返せる。

CMakeは `script-api` と `parameter-metadata` が適用された生成ソースを読み、`target/shim/mutation-job-json` にコピーを置く。元の `parse` が1箇所なら `parseValue` に差し替え、上流の `parseValue` が1箇所ならそのままコピーする。対象が見つからない場合や、両方を含めて複数見つかった場合は停止する。再cloneと既存キャッシュで同じ処理が走り、依存checkoutへの書き込みはない。

元のパーサーは上流 `277aa85468795267d6cf64953af587ea18c7f653` にあり、上流 `08223e4c` で `parseValue` に修正された。Release で失敗した `53db741392ef5585e0ccc5eb7b84eace0de898e7` と `277f1ae53583831e51aacf894635d031ddc619c5` は修正済みのパーサーを持つ。適用に失敗したら、ログが示す生成ソースの `mutationJobValue` と依存checkoutの同じ関数を比較する。手元と Release の両方で修正済みの上流revisionを使うようになったら、このディレクトリとCMakeの `include` を外し、下記のE2Eを再実行する。

- 変換の検査は `python -B patches/uapmd/mutation-job-json/test_generate.py`。
- 実際のJS応答の検査は `python scripts/e2e.py scale-snap`。プラグイン付きトラックを適用、Undo、Redoし、プラグインとクリップの復元を確認する。
- 上流への報告は未送信。上流では修正済み。[報告文](upstream-report.md)
