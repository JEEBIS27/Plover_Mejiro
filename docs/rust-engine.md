# Rustエンジンとの接続

Plover版は Mejiro_Engine の Rust コアで変換します。Pythonの役割は辞書検索、Ploverの確定履歴への状態保存、キー出力です。
母音・例外かな・活用・助詞・ローマ字/JIS変換はRust側だけで管理します。

## インストール

Windows x64、Linux x86_64、macOS（Apple Silicon、Intel）向けのwheelには、各環境用のネイティブライブラリが含まれます。対応するwheelを使う場合、利用者側でRust/CargoやCリンカーを用意する必要はありません。

1. [READMEの導入法](../README.md#導入法installation)に従い、OSとCPUに合うwheelをPloverの環境へインストールして再起動します。
2. Configure → Pluginsで `mejiro_engine` 拡張を有効にします。
3. SystemでMejiroを選択します。既存の `mejiro.py` 辞書はそのまま使えます。
4. 過去の `mejiro_commands.json` をコピーして独自管理している場合は、標準コマンドをRust側で扱うためそのコピーを無効にします。配布する同名JSONは空です。

拡張が無効なら、日本語変換を黙ってPythonへ戻さず、拡張を有効にするようエラーで案内します。

## wheelのビルド・配布

`.github/workflows/wheels.yml` はWindows、Linux、macOSの4環境でRustエンジンをビルドし、各環境のネイティブライブラリを同梱したwheelを生成します。ctypesで呼び出すため、タグは `py3-none-<プラットフォーム>` です。

- 手動ビルドはGitHubのActions → Platform wheels → Run workflowでブランチを選びます。成功した実行のArtifactsから対象環境の `mejiro-wheel-*` をダウンロードし、ZIPを展開して中の `.whl` を使います。
- `setup.cfg` のバージョンと一致するタグ（例 `v2.10.1`）のGitHub Releaseを公開すると、全環境のビルドと検証に成功した後にwheelがAssetsへ追加されます。
- パッケージ本体や同梱エンジン、ビルド関連ファイルを変更するPull Requestでも、各環境でビルドと検証を実行します。

ワークフローではwheel内のライブラリを確認し、一時ディレクトリにwheelをインストールして、同梱ライブラリのロード、ABIと `KI-` → `き` などの変換を検証します。Plover GUIや実機での入力確認は別途必要です。

## ソースからのインストール（開発者向け）

Rust 1.88以上とCargo、対応するCリンカーが必要です。WindowsではMSVCおよびWindows SDKを含むVisual Studio Build Toolsが必要です。Plugin Managerの「GIT」もこのソースビルドに該当します。

## エンジンの編集・同期

編集元は Mejiro_Engine です。ここの `vendor/mejiro-engine` はビルド用の生成コピーなので直接編集しません。

```sh
cd /path/to/Mejiro_Engine
python tools/sync_plover_engine.py ../Plover_Mejiro
cd ../Plover_Mejiro
python -m pip wheel --no-deps .
```

生成されたwheelをPloverのPython環境へインストールし、Ploverを再起動します。
同梱ソースからCargoがライブラリをビルドし、wheel内の `Mejiro/_native/` に格納します。
必要な変更はRustの1か所だけで、Pythonの定義表を更新する必要はありません。

開発時は `MEJIRO_ENGINE_SOURCE=/path/to/Mejiro_Engine` を指定してwheelをビルドできます。
ソースからのテストでは `MEJIRO_ENGINE_LIBRARY=/path/to/Mejiro_Engine/target/debug/libmejiro_native.so` を指定できます。
macOSではdylib、WindowsではDLLを指定します。

## 辞書照会と確定出力

辞書検索はRustの純粋なプレビューで入力の妥当性だけ確認し、状態を変更しません。
有効な入力は未解決のマーカーを返します。拡張が確定出力の直前に直前の履歴スナップショットをRustへ渡し、出力と次の状態を取得します。
取り消しや複数ストロークのユーザー辞書による置換では、Plover自身の履歴に従って状態も復元されます。
出力モードや片手モードの切り替えでRust側が保留中の「っ」を出力した場合、Ploverの履歴にはかな1文字として記録し、切り替え前の方式で送信します。

旧Pythonルールのファイルはソースチェックアウトで移行比較用に残していますが、実行経路から参照せずwheelにも含めません。
