# UAPMDの実行中ジョブをJSに返す

UAPMDの `MutationJob` は実行中の結果をJSONの `null` として保持する。`mutationJobValue` がオブジェクトと配列専用の `choc::json::parse` で読み取るため、プラグインを復元するRedoなど、完了前にJSへ返る操作で例外になる。スカラーも読める `parseValue` を使うと、結果が空でもジョブIDと状態を返せる。

CMakeは `script-api` と `parameter-metadata` が適用された生成ソースを読み、対象の1行を差し替えたコピーを `target/shim/mutation-job-json` に置く。依存checkoutと既存の生成ソースはそのまま使う。再cloneと既存キャッシュで同じ処理が走る。

確認対象の上流revisionは `277aa85468795267d6cf64953af587ea18c7f653`。変換に失敗したら、ログが示す生成ソースの `mutationJobValue` と依存checkoutの同じ関数を比較する。上流で実行中のジョブIDと状態を受け取れるようになったら、このディレクトリとCMakeの `include` を外し、下記のE2Eを再実行する。

- 変換の検査は `python -B patches/uapmd/mutation-job-json/test_generate.py`。
- 実際のJS応答の検査は `python scripts/e2e.py scale-snap`。プラグイン付きトラックを適用、Undo、Redoし、プラグインとクリップの復元を確認する。
- 上流への報告は未送信。[報告文](upstream-report.md)
