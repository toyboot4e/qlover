## Profiles

profile-name = プロファイル名
profile-new-name = 新しいプロファイル名
profile-name-first = 先に新しいプロファイルに名前を付けてください
profile-new = 新規…
profile-new-hint = 既定の設定でプロファイルを追加します
profile-clone = 複製
profile-clone-hint = { $name }のコピーを追加します
profile-copy-name = { $name }のコピー
profile-remove = 削除…
profile-remove-hint = { $name }を削除します
profile-remove-only = 唯一のプロファイルは削除できません
profile-make-default = 既定にする
profile-make-default-hint = Qloverを{ $name }で起動します
profile-is-default = すでに既定です: { $name }
profile-rename = 名前を変更…
profile-name-blank = プロファイルには名前が必要です
profile-name-taken = { $name }という名前のプロファイルはすでにあります
profile-removal-title = { $name }を削除しますか?
profile-removal-text = このプロファイルの設定は失われます。
profile-removal-confirm = 削除

## New versions of Qlover

update-title = アップデート
update-available = Qlover { $version }が利用できます
update-current-version = 現在のバージョンは{ $version }です
update-news = 変更点
update-later = 後で
update-later-hint = 「設定 > アプリ」からいつでも更新できます
update-install = 更新して再起動
update-install-hint = ダウンロードしてこのバージョンと置き換え、起動します
update-installing = 更新中…
update-retry = 再試行
update-busy = インストール中です
update-downloading = ダウンロード中… { $percent }%
update-failed = 更新できませんでした: { $reason }
update-check = 今すぐ確認
update-check-hint = GitHubで新しいバージョンを確認します
update-check-busy = 確認中です
update-checking = 確認中…
update-is-latest = 最新のバージョンです
update-check-failed = 確認できませんでした: { $reason }

## Feedback

feedback-kind = 内容
feedback-bug = うまく動かない
feedback-idea = 要望・アイデア
feedback-name = お名前
feedback-name-note = ニックネームでもかまいません
feedback-message = メッセージ
feedback-bug-hint = 何をして、どうなるはずが、実際にはどうなったか
feedback-idea-hint = やりたいことと、今はどうしているか
feedback-email = メールアドレス
feedback-email-note = 任意。返信が必要な場合のみ
feedback-diagnostics = 診断情報
feedback-attach = このコンピューター、デバイス、設定の情報も送る
feedback-diagnostics-reading = 診断情報を読み込み中…
feedback-diagnostics-failed = 読み込めないため送られません: { $reason }
feedback-send-title = 送信
feedback-privacy = ここに表示されている内容とQloverのバージョンがQloverの開発者に送られ、180日後に削除されます。
feedback-public = 代わりにGitHubで公開して報告
feedback-send = 送信する
feedback-sending = 送信中…
feedback-copy = メッセージをコピー
feedback-copy-hint = あとで、または別の方法で送るために残します
feedback-name-first = 先にお名前を入力してください
feedback-message-first = 先にメッセージを入力してください
feedback-too-long = { $bytes }バイト超過しています
feedback-sent = ありがとうございます。届きました。
feedback-too-many = 送信できませんでした: 短時間に送りすぎです。1分後にもう一度お試しください。
feedback-full = 送信できませんでした: 今日はこれ以上受け付けられません。明日もう一度お試しください。
feedback-failed = 送信できませんでした: { $reason }

## Tray icon

tray-show = Qloverを表示
tray-steno = 速記を有効にする
tray-reconnect = 再接続
tray-quit = Qloverを終了
tray-typing = Qlover: 入力中
tray-disabled = Qlover: 速記は無効です

## Bar at the top of the window

bar-settings = 設定
bar-settings-show = 設定を表示します ({ $shortcut })
bar-settings-close = 設定を閉じます ({ $shortcut })
bar-layout = レイアウト
bar-layout-hint =
    レイアウトを選びます
    { $shortcut }で横並びと縦並びを切り替えます
bar-steno = 速記
bar-steno-hint =
    オン: ストロークで文字を入力します。オフ: このウィンドウに表示するだけです。
    { $shortcut }で切り替えます
bar-profile = プロファイル
bar-profile-hint = 使用中のプロファイル
bar-profile-edit = プロファイルを編集
bar-devices = デバイスを表示します

## Devices

devices-searching = デバイスを探しています
devices-none-on = 有効なプロトコルがありません
device-connected = 接続済み
device-missing = 未接続
device-silent = まだストロークがありません
device-failed = 使用できません
machine-keyboard = キーボード

## Permissions that Qlover lacks

permission-missing = 権限がありません
permission-allow = 許可…
permission-show = 権限を与える方法を表示します
permission-copy = コマンドをコピー
permission-settings = システム設定を開く
permission-hide = 隠す
permission-guide = ドキュメント
permission-accessibility = ほかのアプリケーションを操作する権限がありません
permission-uinput = /dev/uinputに書き込む権限がありません
permission-input-devices = /dev/inputのキーボードを読み取る権限がありません
permission-hidraw = HIDデバイス{ $id }にアクセスする権限がありません
permission-serial-port = シリアルポート{ $port }にアクセスする権限がありません
permission-accessibility-advice = システム設定 → プライバシーとセキュリティ → System & App Protection Overrideで、プラスボタンからQlover(または実行しているターミナル)を追加し、Override System Protectionsを選んでください。macOS 27より前では、同じ画面の「アクセシビリティ」で有効にしてください
permission-rule-advice = udevルールを追加すると解決する可能性があります(環境によっては適さない場合があります):
permission-group-advice = グループに参加し、ログアウトしてから再度ログインすると解決する可能性があります(環境によっては適さない場合があります):

## Tabs and their contents

tab-lookup = 検索
tab-dictionaries = 辞書
tab-strokes = ストローク
tab-messages = メッセージ
tab-messages-unread = メッセージ ({ $count })
drop-target = ドロップして「{ $profile }」プロファイルの辞書に追加
loading = { $what }を読み込んでいます
strokes-paper-tape = ペーパーテープ
strokes-save = 保存
strokes-save-hint = ストロークをファイルに保存します
strokes-none = まだストロークがありません
strokes-count = { $count }ストローク
strokes-empty = ここにストロークが表示されます
messages-empty = まだメッセージはありません

## Steno machine

board-system = プロファイルの速記システム: { $system }
board-system-problem = { $system } ({ $status })
board-empty = 何かストロークしてください
suggestions-title = 候補
suggestions-empty = ここに直前の単語のアウトラインが表示されます
suggestion-none = アウトラインなし

## Names of choices

choice-default = { $name } (既定)
layout-auto = 自動
layout-columns = 横並び
layout-rows = 縦並び
appearance-system = システムに合わせる
appearance-light = ライト
appearance-dark = ダーク

## Dictionaries

dictionaries-title = { $profile }プロファイルの辞書
dictionaries-loading = { $profile }プロファイルの辞書を読み込んでいます…
dictionaries-order = 最も長いアウトラインを持つ、最も上の辞書が優先されます
dictionaries-none = 辞書がありません
dictionaries-busy = ファイルの読み込みが終わるまでお待ちください
dictionaries-new = 新しいユーザー辞書
dictionaries-new-hint = 自分の翻訳を登録する空の辞書を作成します
dictionaries-folder = 辞書フォルダーを開く
dictionaries-folder-short = フォルダー
dictionaries-folder-hint = 辞書のフォルダーをファイルマネージャーで表示します
dictionaries-add = 追加
dictionaries-add-hint = 既存の辞書をこのプロファイルに追加します
dictionaries-open = 開く…
dictionaries-open-hint = 辞書ファイルを選びます
dictionary-read-only = 読み取り専用
dictionary-read-only-hint = 読み取り専用: この辞書のエントリーは追加・変更・削除できません
dictionary-name = 辞書名
dictionary-empty = 空
dictionary-remove = 削除
dictionary-remove-label = { $name }を削除
dictionary-remove-hint = ファイルを残してリストから削除します
dictionary-view = 表示
dictionary-view-hint = エントリーを一覧表示します
dictionary-view-entries = エントリーを表示
dictionary-rename = 名前を変更…
dictionary-rename-label = { $name }の名前を変更
dictionary-rename-hint = ファイル名を変更します
dictionary-insert-above = 上に挿入
dictionary-insert-below = 下に挿入
dictionary-enable = 有効にする
dictionary-disable = 無効にする
dictionary-move-up = 上へ移動
dictionary-move-down = 下へ移動
dictionary-at-end = これ以上移動できません
edit-last = 最後の編集: { $edit }
edit-none = 元に戻す編集なし
edit-undo = 元に戻す
edit-undo-hint = 元に戻す ({ $shortcut }): { $edit }
edit-undo-none = 元に戻す編集はありません
edit-redo = やり直す
edit-redo-hint = やり直す ({ $shortcut }): { $edit }
edit-redo-none = やり直す編集はありません

## Lookup and entries

lookup-start = テキストかアウトラインの先頭を入力してください
lookup-no-dictionaries = このプロファイルには検索する辞書がありません
lookup-first = { $count }件中、最初の{ $shown }件
lookup-text = テキストの先頭
lookup-outline = アウトラインの先頭
entries-count = { $count }件
entries-of = エントリー:
entries-of-dictionary = { $name }のエントリー
entries-reading = 読み込み中…
entries-none = エントリーがありません
entry-text = テキスト
entry-outline = アウトライン
entry-in = 辞書: { $name }
entry-back = 戻る
entry-save = 保存
entry-read-only = { $name }は読み取り専用です
entry-remove-label = { $outline } → { $text }を削除
entry-remove-hint = ファイルから削除します
entry-edit = 編集…
entry-off = 無効:
translation-add = 翻訳を追加…
translation-title = 翻訳を追加
translation-target = 追加先
translation-confirm = 追加
translation-read-only = 内蔵の辞書と速記システムの辞書は読み取り専用です。ファイルを追加するか、有効にしてください
translation-no-target = エントリーを追加できる辞書がありません

## Dialogs

dialog-cancel = キャンセル
dialog-close = ウィンドウを閉じる
dialog-close-hint = 閉じる (Esc)
dialog-final = この操作は取り消せません。

## Dialogs of the system that pick files

pick-filter = 辞書
pick-dictionaries = 辞書を追加
pick-dictionary = 辞書を選択
pick-folder = 設定フォルダーを選択

## Settings of a profile

page-profiles = プロファイル
page-keymaps = キーマップ
page-plugins = プラグイン
page-application = アプリ
page-feedback = フィードバック
section-devices = デバイス
section-system = 速記システム
section-dictionaries = 辞書
section-output = 出力
section-log-files = ログファイル
group-repeat = リピート
group-first-word = 最初の単語
group-typing = 入力
setting-not-for-serial = Plover HIDと通常のキーボードのみ
setting-system = 速記システム
setting-protocol = { $protocol }キーボードを使う
setting-keyboard = 通常のキーボードを使う
setting-baud-rate = シリアルポートの速度 (baud)
setting-board = キーボードの表示
setting-board-short = キーボード
setting-chord-mode = コードモード
setting-space-placement = スペースの位置
setting-start-capitalized = 最初の単語を大文字で始める
setting-start-attached = 最初の単語の前にスペースを入れない
setting-double-tap-repeat = コードを2回目に長押しするとリピートする
setting-repeat-delay = リピート開始までの時間 (ms)
setting-repeat-interval = リピートの間隔 (ms)
setting-undo-levels = 元に戻せるストローク数
setting-key-delay = キー入力ごとの待ち時間 (ms)
setting-keyboard-layout = キーボードレイアウト
setting-unicode-input = Ctrl+Shift+UでUnicodeを入力する
setting-log-strokes = ストロークをファイルに記録する
setting-log-translations = 翻訳をファイルに記録する
setting-layout-of-session = セッションのレイアウト
setting-speed-of-protocol = プロトコルの既定値
setting-board-steno-machine = Steno machine
setting-before-words = 単語の前
setting-after-words = 単語の後
setting-first-up = 最初に離したとき
setting-first-up-hint = いずれかのキーを離すとストロークが終わります
setting-all-keys-up = すべて離したとき
setting-all-keys-up-hint = すべてのキーを離すとストロークが終わります
setting-arpeggiate = アルペジオ (通常のキーボード)
setting-arpeggiate-hint = キーを1つずつ押し、スペースでストロークを終えます
setting-reset = { $value }に戻す
setting-reset-label = { $setting }を元に戻す
dictionaries-count = { $count }個の辞書
dictionaries-count-off = { $count }個の辞書 (無効: { $off }個)
dictionaries-edit = 辞書を編集
dictionaries-edit-hint = 辞書のタブで表示します
log-file = ログファイル

## Settings of the application

app-language = 言語
app-appearance = 外観
app-layout = レイアウト
app-window = ウィンドウ
app-always-on-top = 常に手前に表示する
app-start-minimized = 最小化して起動する
app-keep-running = ウィンドウを閉じても実行を続ける
app-keep-running-menu-bar = 画面右上のメニューバーにこのアイコンがあります
app-keep-running-tray = 時計の横のシステムトレイにこのアイコンがあります
app-check-updates = 起動時と1日1回、新しいバージョンを確認する
app-start-at-login = ログイン時に起動する
config-folder = 設定フォルダー
config-in-use = 使用中
config-reload = 再読み込み
config-reload-label = 設定を再読み込み
config-reload-hint = 設定と辞書を読み込み直します
config-portable = ポータブル: 設定はQloverの横の{ $folder }/に保存されます
config-other = 別のフォルダーのパス
config-path = 設定フォルダーのパス
config-choose = 選択…
config-choose-hint = 使用する別のフォルダーを選びます
config-load = 読み込む
config-path-first = 先にパスを入力してください
folder-open = フォルダーを開く
folder-open-hint = ファイルマネージャーで表示します

## Keymaps

keymap-protocol = プロトコル
keymap-system = 速記システム
keymap-in-use = { $system } (使用中)
keymap-in-use-problem = { $system } (使用中、{ $status })
keymap-no-system = プロファイルの速記システムが必要です
keymap-title = { $system }での{ $machine }のキーマップ
keymap-reset = キーマップをリセット…
keymap-reset-hint = 速記システムの割り当てに戻します
keymap-unchanged = このプロトコルのキーは変更されていません
keymap-nothing = なし
keymap-key = { $name }は{ $pressed }を押します
keymap-key-changed = { $name }は{ $default }の代わりに{ $pressed }を押します
keymap-pick = { $machine }のキー{ $name }が押すキー
keymap-pick-nothing = なし
keymap-pick-default = 既定
keymap-reset-title = { $machine }のキーマップをリセットしますか?
keymap-reset-text = 速記システム{ $system }を使うすべてのプロファイルで、変更が失われます。
keymap-reset-confirm = リセット

## Welcome

welcome-title = Qloverへようこそ!
welcome-dismiss = 閉じる
welcome-dismiss-hint = 後で「設定 > プラグイン」からインストールできます
welcome-text = ストロークの翻訳には速記システムが必要です。{ $plugin }にはすぐに使えるものが含まれています。
welcome-source = 配布元: { $source }
welcome-place = { $plugin }をインストール
welcome-user = ユーザーフォルダー
welcome-user-hint = コンピューターのユーザーごとに用意されます。設定もここに保存されます。
welcome-portable = Qloverの横 (ポータブル)
welcome-portable-hint = プログラムの横の{ $folder }に置き、一緒に持ち運べます。設定もここに保存されます。
place-new-settings = 新しい設定で始まります
place-in-portable = 設定はポータブルフォルダーにあります
place-other-config = Qloverは別の設定で起動されています
place-not-writable = Qloverはプログラムの横に書き込めません
welcome-folders-and = { $first }と{ $second }
welcome-done = { $plugin }をインストールしました
welcome-done-text = ストロークの準備ができました。ほかの速記システムは設定から選べます。
welcome-close = 閉じる

## Plugins

plugins-title = インストール済み
plugins-reload = 再読み込み
plugins-reload-hint = プラグインを読み込み直します
plugins-update = すべて更新
plugins-update-hint = 既定のフォルダーのプラグインを更新します
plugins-update-none = 更新するプラグインがないか、処理中です
plugins-none = プラグインがありません
plugins-busy = プラグインを処理中です
plugin-uninstall = アンインストール…
plugin-uninstall-label = { $name }をアンインストール
plugin-reinstall = 再インストール…
plugin-reinstall-hint = 新しいコピーに置き換えます
plugin-update = 更新
plugin-update-hint = `qlover plugin update { $name }`を実行して、このプラグインを更新します
plugin-loaded-from = 読み込み元: { $folder }
plugin-sources = 追加ソース{ $count }個、ダウンロード済み{ $fetched }個
plugin-source-remove = ファイルを削除します
plugin-source-fetch = ダウンロードします
plugin-source-fixed = 変更できるのは既定のフォルダーのプラグインだけです
plugin-source-fetching = ダウンロード中…
plugin-source-removing = 削除中…
plugin-folders = プラグインのフォルダー
plugin-folder-variable = 環境変数で設定されています
plugin-folder-user = 既定
plugin-folder-user-hint = `qlover plugin install`はここにプラグインを置きます
plugin-folder-program = 内蔵
plugin-folder-program-hint = Qloverに付属しています
plugin-folder-missing = フォルダーがありません
plugin-install-title = プラグインをインストール
plugin-install-url = GitリポジトリのURL
plugin-install-url-label = プラグインのURL
plugin-install = インストール
plugin-installing = インストール中…
plugin-updating = 更新中…
plugin-install-hint = `qlover plugin install`を実行して、既定のフォルダーにインストールします
plugin-install-url-first = 先にURLを入力してください
plugin-install-defaults = { $plugin }を入力
plugin-install-defaults-note = すぐに使える速記システム
plugin-replace-title = { $name }を置き換えますか?
plugin-replace-text = 新しいコピーに置き換えられ、次のフォルダーの変更は失われます:
plugin-replace-confirm = 置き換える
plugin-uninstall-title = { $name }をアンインストールしますか?
plugin-uninstall-system = 使用中の速記システム{ $system }はこのプラグインのものです。
plugin-uninstall-text = 次のフォルダーは削除され、変更は失われます:
plugin-uninstall-confirm = アンインストール
plugin-updated = { $name }を更新しました
plugin-uninstalled = { $name }をアンインストールしました
plugin-downloaded = { $name }をダウンロードしました
plugin-removed = { $name }を削除しました
plugin-installed = { $name }をインストールしました
plugin-all = すべてのプラグイン
plugin-failed = { $done }できませんでした: { $error }
plugin-failed-source = { $what }を{ $done }できませんでした: { $error }
plugin-reload-failed = { $name }を{ $done }しましたが、プラグインを読み込めません: { $problem }
plugin-git-missing = gitが必要ですが、見つかりません。
plugin-git-command = ターミナルで次のコマンドを実行してから、もう一度お試しください:
plugin-git-download = 次のページから入手し、Qloverを起動し直してください:
plugin-git-package = システムのgitパッケージをインストールしてから、もう一度お試しください。
done-updated = 更新
done-uninstalled = アンインストール
done-downloaded = ダウンロード
done-removed = 削除
done-installed = インストール

## Messages

log-started = { $name }を起動しました
log-profile-problem = プロファイルの一部を読み込めませんでした
log-settings-not-opened = 設定を開けませんでした: { $error }
log-crashed = { $what }を読み込めませんでした: クラッシュしました
log-not-in-use = 実行できませんでした ({ $what }): プロファイル{ $profile }は使用中ではありません
log-connected = { $device }に接続しました
log-disconnected = { $device }が切断されました
log-cannot-type = Qloverは文字を入力できません: { $reason }
log-can-type = Qloverが文字を入力できるようになりました
log-steno-enabled = 速記を有効にしました
log-steno-disabled = 速記を無効にしました
log-not-updated = Qloverを更新できませんでした: { $reason }
log-state-not-saved = 状態を保存できませんでした
log-engine-stopped = エンジンが停止しました: { $reason }
log-settings-not-changed = 設定を変更できませんでした
log-not-changed = 変更できませんでした
log-not-changed-setting = 変更できませんでした ({ $what })
log-not-removed = 削除できませんでした
log-not-added = 追加できませんでした
log-place-not-changed = 設定の保存場所を変更できませんでした
log-not-saved = { $what } (保存できませんでした)
log-setting = { $setting }: { $value }
log-system-not-read = 速記システム{ $system }を読み込めません
log-in-system = { $what } ({ $system })
log-key = { $machine }のキー{ $name }は{ $pressed }を押します
log-keymap-reset = { $machine }のキーマップをリセットしました
log-login-on = Qloverはログイン時に起動します
log-login-off = Qloverはログイン時に起動しません
log-login-not-changed = ログイン時の起動を変更できませんでした
log-cloning = 複製
log-removing = 削除
log-making-default = 既定に設定
log-adding = { $path }の追加
log-profile-added = プロファイル{ $name }を追加しました
log-profile-not-added = プロファイル{ $name }を追加できませんでした
log-profile-renamed = プロファイル{ $old }の名前を{ $new }に変更しました
log-profile-not-moved = プロファイル{ $name }を移動できませんでした
log-profile-removed = プロファイル{ $name }を削除しました
log-profile-not-removed = プロファイル{ $name }を削除できませんでした
log-profile-default = 既定のプロファイル: { $name }
log-profile-default-not-saved = 既定のプロファイルを保存できませんでした
log-strokes-not-saved = ストロークを保存できませんでした
log-rename-failed = { $old }の名前を{ $new }に変更できませんでした
log-rename-empty = { $old }の名前を変更できませんでした
log-dictionary-enabled = { $name }を有効にしました
log-dictionary-disabled = { $name }を無効にしました
log-dictionary-removed = { $name }を削除しました
log-dictionary-moved = { $name }を移動しました
log-dictionary-renamed = { $old }の名前を{ $new }に変更しました
log-dictionary-added = { $name }を追加しました
log-dictionary-not-added = { $path }を追加できませんでした
log-dictionary-not-created = 辞書を作成できませんでした
log-undone = 元に戻しました: { $edit }
log-not-undone = 元に戻せませんでした: { $edit }
log-redone = やり直しました: { $edit }
log-not-redone = やり直せませんでした: { $edit }
log-dictionary-folder-not-opened = 辞書フォルダーを開けませんでした
log-config-folder-not-opened = 設定フォルダーを開けませんでした
log-plugin-folder-not-opened = プラグインのフォルダーを開けませんでした
log-log-folder-not-opened = ログのフォルダーを開けませんでした
log-loaded = { $what }を読み込みました
log-not-loaded = { $what }を読み込めませんでした
reading-profile = プロファイル{ $name }
reading-other-profile = 別のプロファイル
reading-config = 設定
reading-dictionaries = 辞書
reading-plugins = プラグイン
reading-plugin = プラグイン
