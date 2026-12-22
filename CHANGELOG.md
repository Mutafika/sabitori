# Changelog

このプロジェクトの注目すべき変更点を記録する。
書式は [Keep a Changelog](https://keepachangelog.com/ja/1.1.0/) に準拠し、
バージョニングは [Semantic Versioning](https://semver.org/lang/ja/) に従う。

> **0.x の方針:** 1.0.0 までは API が動く可能性がある。
> 機能追加・破壊的変更は **minor** を、修正のみは **patch** を上げる。
> リリース手順は [RELEASING.md](./RELEASING.md) を参照。

> **補記 (2026-07-27):** `0.1.4` / `0.2.1` / `0.2.3`〜`0.2.10` / `0.2.14`〜`0.2.20`
> の 17 版は、リリース当時に記載を落としていたものを `git log` から後追いで
> 復元した ([#24](https://github.com/Mutafika/sabitori/issues/24))。commit 件名が
> 元になっているため、当時の背景や設計意図の記述は他の版より薄い。

## [Unreleased]

## [0.67.0] - 2026-12-22

### Added

- **コンパイルは通るのに何も起きない書き間違いを、debug ビルドで知らせる。** 拾うのは 3 つ:
  - `.click(ctx, id, |x: &mut X| ..)` の `X` がアプリの型と違う (押しても何も起きなかった)。
  - 同じ id の要素が 2 つある (どちらを押しても後に書いた方の処理が鳴り、ホバーの見た目やスクロールの位置も
    混ざった)。
  - id で見分ける物 (`.hover` / `.active` / `.focusable` / `.droppable` / `.animate_presence` /
    `.window_action`) を、id の無い要素に書いた。id の無い `button()` も押せないので知らせる。

  押さなくても、その要素が画面に出た時点でログに 1 回出る。要素の居場所も添える。release ビルドでは何もしない。
- `Harness::mistakes()`: 上の書き間違いをテストから読む。落ちたテストの出力にも同じ内容が出る。
- 別窓 (`view_for`) の中で `.click(ctx, id, ..)` が鳴る。これまでは黙って何も起きず、
  `on_extra_input` の `ExtraInput::Click` を id で見分けるしかなかった (そちらも今までどおり、処理の後に届く)。
- `StyleAnimator::update_in` と `PresenceAnimator::update_presence_in`: 1 枚の画面を成す木 (地と重ね物) をまとめて
  渡す版。`ScrollMeasure` に欄 `elements` が増えた。

### Changed

- **色を指定しない `text()` と `button()` が、テーマの文字色で描かれるようになった。** これまではテーマに関係なく
  白で、明るいテーマでは白い地に白で描かれて見えなかった。下の地でテーマの色が読めない所 (`.accent()` のボタン
  など) は今までどおり白、白も見えない所 (黄色や白で塗った札) は黒にする。暗いテーマでも、真っ白だった字は
  テーマの文字色 (既定のテーマなら `#e8e8f0`) に変わる。画像の上の字は、地の色が場所で違うので白のまま。
  `.color(..)` を書いた字と、テーマを持たない `offscreen` / `sabitori-reel` は変わらない。
- `ViewContext` に欄 `checks` が増えた。`ViewContext { .. }` を手で組んでいるテストは
  `checks: Default::default()` を足すこと。`ElementStyle` にも `color_set` が増えた。

### Deprecated

- `Element::on_click(|| ..)` と `Element::on_hover(|| ..)`。渡した処理は、これまでも一度も呼ばれていなかった。
  押したときの処理は `.click(ctx, id, |app: &mut App| ..)`、ホバーの見た目は `.hover(|s| ..)`、乗った・外れたの
  知らせは `DeclarativeApp::on_hover_change` に書く。`DeclarativeApp::on_click(&mut self, id)` は今までどおり使える。

### Fixed

- **`overlay_view` に置いた要素が、触っても見た目を変えなかった。** `.hover` / `.active` / 無効の薄さ /
  `.transition` / `.animate_presence` と、`button()` の既定の塗りが、どれも効いていなかった。地の木と同じ手順を
  通すようにした。
- **重ね物の中のスクロールバーが掴めなかった。** `modal` など組み込みの部品が中身に付ける帯も、見えていて
  (`.overlay()` なら光りもして) 掴めなかった。menu が上に開いている間、その下の帯を掴まないのは今までどおり。
- 別窓の中で、`button()` など `transition` を持つ要素の色が変わらず、`modal` などばねで開く部品が開かなかった。
- 押すと閉じるボタンが、次に開いたとき、押した時の色で出てきて褪せていった。画面から消えた要素の色は忘れる。
- 指で選んだ範囲のつまみのすぐ近くに置いたボタンが、押せずにつまみを引いてしまうことがあった。ボタンを先にする
  判定が、呼ばれない `Element::on_click(|| ..)` を付けた要素しか見ておらず、`.click(..)` で書いたボタンにも
  `button()` にも効いていなかった。
- `.click(..)` を付けた要素が、文字もラベルも無いと支援技術に出ていなかった (アイコンだけのボタンなど)。
- `MenuBar` を開いている間、見出しと、その上に重ねた見えない写しが同じ id を名乗っていた。写しの id を
  `__menubar-over:` で始まる別の物にした。`handle_click` と `handle_hover` はどちらの id も同じ見出しとして受ける。
- 説明が逆だった 2 か所: `Element::click` の「間違った型を書けばコンパイルエラーになる」(ならない) と、モジュールの
  最初の見本が呼ばれない `on_click(|| ..)` を使っていたこと。README と同梱の例も `.click(..)` に揃えた。

## [0.66.2] - 2026-12-19

### Fixed

- **線・パスの線・アーク、不透明な塗りの縁が、高い倍率でぼけていた。** 縁のぼかしを論理 px で ±0.75 と
  決めていたので、物理 px では倍率に比例して広がり、倍率 2.125 (Galaxy Tab S8) では縁ごとに約 3px ぼけた。
  太さ 2 の線 (約 4 物理 px) は色が出きる芯が真ん中の 1px しかなく、アイコンが文字より眠く見えた。
  ぼかしを物理 px で決め、線とアークはどの倍率でも約 1px にする (箱の縁・文字と同じ。等倍でも 1.5px から
  1px に締まる)。塗りの縁は斜めが階段にならないよう ±0.75 物理 px のままで、等倍では前と同じ、高い倍率では
  狭くなる。`LineInstance::params` の 2 つ目 (縁のぼかし) は、論理 px ではなく物理 px で読むようになった。

## [0.66.1] - 2026-12-17

### Fixed

- Android で、マウスの「進む」ボタン (横のボタンの前側) が `on_navigate_forward` を呼ばなかった。Android は横の
  ボタンを「戻る」「進む」の鍵に直して送ってくるが、拾っていたのは「戻る」だけだった。どちらもデスクトップの
  マウスの戻る・進むボタンと同じに届く。押しっぱなしで繰り返す鍵は、2 回目からは見ない。

## [0.66.0] - 2026-12-14

### Added

- **Android でマウスとトラックパッドを、指ではなくマウスとして扱えるようにした** (`android_pointer`)。winit の
  Android はマウスも全部タッチとして渡し、ホイール・右ボタン・ホバーを捨てている。アプリの Activity が
  `processMotionEvent` で受けたマウスのイベントを `android_pointer::push` に渡すと、ホバー・左/中/右ボタン・
  引きずり・ホイール・トラックパッドの 2 本指スクロールが、デスクトップと同じ道を通る。外付けキーボードが
  無いときは、マウスのクリックでもソフトキーボードが出る。
- **Android の外付けキーボードで、かな漢字変換ができるようにした** (`android_keyboard::set_hardware`)。GameActivity は
  ソフトキーボードを出している間しか IME に入力欄を渡さないので、外付けキーボードだけで打つとローマ字のまま
  届いていた。アプリの Activity が入力欄を渡してそのことを知らせると、変換中の文字は `ImePreedit`、確定した
  文字だけが `ImeCommit` で届く (デスクトップの IME と同じ)。ソフトキーボードの動きは変わらない。
- `android_keyboard::key_meta`: Android の打鍵の修飾キー。winit は Android で `ModifiersChanged` を出さず、
  Ctrl・Shift・Alt・Meta がどれも押されていないことになっていた。アプリの Activity が `onKeyDown` / `onKeyUp`
  で知らせると、その打鍵の修飾キーになる。
- `ClickCounter::last()`: 最後に数えたクリックの位置と回数。

## [0.65.1] - 2026-12-14

### Fixed

- 焦点のある `text_area` がホイールでスクロールできなかった。キャレットを見える位置に保つ処理が毎フレーム
  走っていて、中身が溢れた欄でホイールを回しても、次のフレームでキャレットの所へ引き戻されていた (長い引用の
  付いた返信を開いた直後、キャレットが先頭にある状態がちょうどこれ)。キャレットが動いたとき (打つ・消す・
  矢印・クリック・折り返しの変化) と焦点が来たときだけ追う。
- 改行を含む文字列で、2 行目以降の選択の塗り・リンク・ハイライト・字の色 (`ColorSpan`) の位置がずれていた。
  字ごとのバイト位置 (`GlyphHit` と字の色の範囲) が cosmic-text の「その行の中での位置」のままで、2 行目以降も
  1 行目と同じ番号を持っていた。先頭から数十バイトを選ぶと、どの行も行頭から同じバイト数だけ塗られた。
  行の始まりを足して、本文全体のバイト位置にする (テキスト入力の側と同じ数え方)。

### Security

- 依存の serde_json を、脆弱性 (RUSTSEC-2026-0649 / 0650 / 0659) の直った 1.0.157 へ上げた。0649 / 0650 は
  `raw_value` 機能が要り、sabitori は有効にしていない。0659 は、`sabitori-net` の `json` でキーが `bool` の map に
  読むときだけ起きる。**利用側のアプリは自分の `Cargo.lock` で版が決まる**ので、`cargo update -p serde_json` を流すこと。

## [0.65.0] - 2026-12-14

### Added

- **`DeclarativeApp::tap_raises_keyboard(click_count)`** (Android)。焦点を受ける所のタップでソフトキーボードを
  出すかを、アプリが決める。既定は `true` (今までどおり 1 回で出る)。端末の本体のように読むことの多い所で
  「タップは選ぶだけ、ダブルタップで出す」にできる。`false` でも、出ているキーボードはしまわない。iOS では
  聞かない (キーボードを持つ隠しの欄が、外付けキーボードの打鍵も受けるため)。
- `ScrollView::end_drag_after(still)`: 最後の動きから `still` 秒たって指を離したときの `end_drag`。

### Fixed

- **指で弾いたスクロールの滑る距離が、同じ弾き方でも毎回違っていた。** 離したときの速さを、ほぼ最後の動き
  1 回の間隔だけで決めていた。描画の間にたまった動きがまとめて届くと間隔がほぼ 0 になり、速さが上限まで跳ねる。
  直前 0.1 秒の平均で測るようにした。引いてから指を止めて離しても、止める前の速さで滑り出していたのも直した。

## [0.64.4] - 2026-12-14

### Fixed

- **iOS: しばらく裏に置いてから戻すと固まり、長いと落ちていた。** 裏に回っても 0.25 秒ごとの見回りを
  予約し続けていた。winit の iOS の予約は間隔 0.1µs の繰り返しタイマーなので、予約したままアプリが
  止められると、戻った瞬間に CoreFoundation が止まっていた時間を 0.1µs ずつ数え直し、その間
  メインスレッドが動かない (iPad で、止まっていた 10 分につき約 2 秒)。10 秒を超えると iPadOS に
  終了させられる (0x8BADF00D)。裏にいるあいだは時刻を予約せず、`sabitori::wake` で起こされるまで
  寝る (Android と同じ)。

## [0.64.3] - 2026-12-11

### Fixed

- **macOS: ボタンを押していないのに、つかんだ物を窓の外へ持ち出すことがあった。** ファイラでファイルを
  ダブルクリックして開くと、開いたアプリが前に出て、離しが窓に戻ってこないことがある。つかみかけ
  (`DragManager` の pending) が残り、ボタンを押さずに 5px 動かしただけでつかんだことになっていた。
  そのまま窓の外へ出ると `on_drag_out` が走る。アプリが始めた OS のドラッグはボタンが上がっているので
  その場で落ち、デスクトップの上なら Finder がファイルを移していた。次の3か所で止める。
  - 窓が手前でなくなったら、つかみかけ・つかんでいる物を放す
  - 窓の外へ出たとき、OS に聞いて左のボタンが上がっていれば `on_drag_out` を呼ばずに放す
  - `start_file_drag*` も、左のボタンが上がっていれば始めずに `false` を返す

## [0.64.2] - 2026-12-10

### Fixed

- **macOS: v0.64.1 の「システムの切替通知で IME を張り直す」を取り消した。** 張り直すと IME 自身が同じ
  通知を出すため、キーを打つたびに張り直し続けるループになっていた。しかも、もともと直したかった症状は
  直っていなかった。表示は A/あ と切り替わるのに入力が前のモードのまま、という症状のこと。調べ直すと、
  原因は sabitori ではなかった。別マシンからキーやマウスを注入するツールのクリックでアプリを
  前面にしたとき、macOS 側で IME へモードが届かなくなる (テキストエディットでも同じように起きる)。
  張り直しは v0.28.0 と同じ、自分の `NSTextInputContext` の入力ソースが変わったときだけに戻した。

## [0.64.1] - 2026-12-09

### Fixed

- **macOS: 入力ソースの切替 (Ctrl+Space など) に入力が付いてこない状態から抜けられなかった。**
  メニューバーの表示は「あ」なのに英字のまま打ち続け、本体キーボードで切り替え直しても戻らない。
  v0.28.0 の張り直しは、自分の `NSTextInputContext` の入力ソースが変わったときにしか走らない。
  そのため、コンテキスト側の値が古いまま固まると一度も走らなかった。別マシンからキーを注入するツール
  経由で操作していると入りやすい。システム全体の切替を知らせる分散通知
  (`TISNotifySelectedKeyboardInputSourceChanged`) を受けたときも、次の打鍵の直前に張り直すようにした。
  入力モードの切替 (ことえりの日本語 ⇄ 英字) でもこの通知は来る。

## [0.64.0] - 2026-11-30

### Added

- `sabitori::wake()`: よそのスレッドからランタイムを起こし、次の周回で `poll_dirty` を聞かせる。携帯
  (iOS / Android) は描くものが無いとループを寝かせる (下の Changed) ので、UI スレッドの外でアプリの状態を
  変えたら、変えた側で呼ぶ。何度呼んでもよい (汲まれる前の 2 度目からは何もしない)。ランタイムが立って
  いなければ (テスト・ヘッドレス) 何もしない。
- `DeclarativeApp::on_long_press(id, x, y) -> bool`: 指で長押し (0.5 秒) して、動かさずに離した。`id` は
  右クリックと同じ解決 (空白なら `""`)。長押しは挙動だけで、何にするかはアプリが決める ── iPad / Android の
  長押しのメニューなら、ここで右クリックのメニューを開いて `true` を返す。`true` なら受けたものとして
  クリックにしない。既定は `false` で、今までどおり離したときのクリックになる。文字の上で語を選んだときと、
  長押しの後に指を動かしたとき (ドラッグ) は鳴らない。つかめる要素は長押しで浮き、動かさずに離すとここを
  聞く: `true` なら落とさずに放す、`false` なら今までどおり離した所に落とす。

### Changed

- **携帯 (iOS / Android) は描くものが無いとループを寝かせ、`poll_dirty` を聞くのは 0.25 秒に 1 回**。前は
  デスクトップと同じく 16ms ごとに聞き続け、描かなくても iPad で CPU を 6% 使っていた (0.6% に下がった)。
  別スレッドで状態を変えて `poll_dirty` で知らせるアプリは、変えた側で `sabitori::wake()` を呼ぶこと
  ── 呼ばないと、画面に出るのが最大 0.25 秒遅れる。`Tasks` の結果は、届いたときにランタイムが自分で起こす。
- **iOS のソフトキーボードを出す・しまう決まり**。出すのは次の 2 つ:
  - 焦点を受ける要素をタップしたとき。
  - 利用者の入力 (指を離した・クリック・キー) の直後 (0.5 秒以内) に、焦点が別の要素へ移ったとき。ボタンで
    開いた検索欄、メニューの「名前を変更」で出た欄など、焦点が 1 回の組み直しの後で来る物。

  起動時から決まっている焦点、入力と関係なく移った焦点 (よそからの出来事でペインが閉じた、など)、同じ要素の
  まま利用者がキーボードを閉じた後には出さない。焦点が無いか、`ime_allowed()` が `false` ならしまう。
  文字の欄でない要素 (矢印キーで動く一覧など) に焦点が来るアプリは、`ime_allowed()` を上書きして、文字の欄に
  焦点があるときだけ `true` を返すこと ── 既定の `true` のままだと、そこを押してもキーボードが出る。

### Fixed

- iOS でシステムのフォントが 1 つも読み込まれていなかった (fontdb に iOS の分岐が無い)。フォントを自前で
  積まないアプリは起動時に panic し (「フォントが 1 つも読み込まれていない」)、積むアプリでも日本語が □ に
  なっていた。`/System/Library/Fonts` を読み、総称を Hiragino Sans / Hiragino Mincho ProN / Menlo に向ける。
  シミュレータでは Mac のフォントではなく iOS の物 (`IPHONE_SIMULATOR_ROOT` の下) を読む。
- iOS の文字入力を作り直した:
  - 日本語の変換中の文字を preedit、確定した文字を commit で渡す (前は確定前の文字が打った文字として届き、
    確定したものと見分けられなかった)。
  - 外付けキーボードの Esc・矢印・Tab・Ctrl+… が届く。
  - 変換の候補が、欄のキャレットの位置に出る (前は画面の左上の端で切れていた)。
  - 予測の帯は日本語キーボードのときだけ (英字では自動修正が打った文字を書き換えるため)。
  - 変換中の Return は確定だけで、送らない。
  - 外付けキーボードの Return で確定した直後に、日本語入力が同じ文字をもう一度変換中に入れ直すことが
    あり (15 回に 1 回ほど)、次の Return で文字がダブって行が送られていた。その入れ直しを取り消す。
  - 変換中に焦点を外したとき、UIKit が確定した文字が、次に焦点の来た所へ流れていた。
  - 環境変数 `SABITORI_KB_TRACE=1` で、キーボードまわりの呼び出しを時刻付きで stderr に出す (調べる用)。
- iOS の 120Hz の iPad で、スクロールが 60fps で止まっていた。描画先を 3 枚にし
  (`desired_maximum_frame_latency` 2)、108〜115fps に。`CADisplayLink` で画面の速さを頼み、フレームを
  その合図で始める (描くものがある間だけ)。
- iOS のシミュレータ (デバッグビルド) で、起動した直後に落ちていた。ソフトキーボードの隠し欄に
  `setAutocapitalizationType:` などを送ると、`UITextField` はそれをメッセージ転送で受けるので、objc2 の
  デバッグ時の検査が "method not found" で止めていた。
- iOS で、`Tasks` の結果が届いても、次に画面に触るまで画面に当たらなかった (ループが寝たままだった)。
- iPad につないだマウス・トラックパッドが、指として扱われていた (winit の iOS の view はタッチしか渡さず、
  何が押したかを言わない)。クリックはタップ、押したまま動かすとスクロール、右ボタンも左と同じで、
  ホイールとトラックパッドの 2 本指スクロールはどこにも届いていなかった。view にジェスチャの認識器を足し、
  デスクトップのマウスと同じ道で配る:
  - マウス・トラックパッドが押したタッチ (`UITouchType::IndirectPointer`) は、押したボタンごとに
    デスクトップの押下・移動・解放として (`PointerKind::Mouse`)。押したまま動かせば選択、右ボタンは
    右クリック (`on_right_click`)。文字の欄をクリックすると、指のタップと同じくキーボードを出す。
    **アプリの `Info.plist` に `UIApplicationSupportsIndirectInputEvents` (true) が要る**。無いと iPadOS が
    クリックを指のタッチとして渡すので、今までどおり指の扱いになる。
  - ホイールは `precise: false`、トラックパッドは `true` で `InputEvent::Wheel` → 管理スクロール →
    `on_scroll`。指のタッチは今までどおり通る。
  - ボタンを押していない間のポインタの位置 (ホバー) を、デスクトップの `CursorMoved` として。
  - キーボードの修飾キー (winit は iOS では知らせてこない) を、押下・ホバー・スクロールのたびに UIKit が
    見た物で取り直す。⌘ クリックが押下の `PointerPressed { modifiers }` と `ViewContext::cmd_held` に出る。

## [0.63.0] - 2026-11-18

### Added

- **Android で動く** (`aarch64-linux-android`)。`android_main` で `sabitori::android::init(app)` を呼んでから
  `run_declarative` / `run_scene` / `run`。feature `android-native-activity` か `android-game-activity` の
  **どちらか 1 つ**を立てる (winit の要求)。日本語を打つなら GameActivity (IME の文字列が取れる)。
  - 入口とログ: `sabitori::android` (`init` / `app` / `AndroidApp`)。ログと panic は logcat に出る。
  - 描画面: 裏に回ると描くのをやめて面を手放し (`GpuRenderer::release_surface`)、戻ると新しい面に張り替える
    (`GpuRenderer::recreate_surface`)。裏にいるあいだはループを寝かせる。古い面を残したまま張り替えると、
    Android の窓には面を 1 つしかつなげないので新しい面が「失われた」扱いになり、`configure` が panic した。
  - ソフトキーボード: 何かに焦点があるあいだだけ出せる。実際に出すのは、焦点を受ける要素 (その中の子も) を
    タップしたとき ── 利用者の操作に結び付かない表示の頼み (起動時など) は Android に黙って無視される。
    焦点が移っただけでは出さない (しまうのは焦点が外れたとき)。ポップアップの上のタップでは出さない。GameActivity では IME の文字列の差分を打鍵に直して流す
    (`android_keyboard`、iOS と同じ方式で preedit は無い)。改行で 1 行を送ったら、変換中でも IME の文字列を
    空に戻す。空に戻す頼みは Java の UI スレッドで後から行われるので、届くまでに読んだ文字列は前の続きとして
    読む (`Reader`)。届いたものとして読んでいたため、送った 1 行がもう一度送られ、起動直後には消すキーが
    数十回押されていた。
  - 鍵: Android は Enter・Tab・Esc を制御文字の `Character` (`"\n"` `"\t"` `"\x1b"`) で送るので、
    `Key::Enter` / `Tab` / `Escape` に直す。
  - 戻るボタン / ジェスチャは `on_navigate_back` に届く。
  - セーフエリア (`ctx.safe_area`) は content rect から出す。ただし GameActivity では content rect が面全体で
    0 になる。システムの帯とキーボードを避けるには、アプリの Activity で content に inset の余白を付けて
    面ごと縮める (GameTextInput が窓を帯の下まで広げるため)。
  - クリップボードは JNI で `ClipboardManager` を呼ぶ。フォントは `/system/fonts` を読む。
  - 別窓 (`extra_windows`) は開かない (Activity の面は 1 枚)。
  - 実機 (Galaxy Tab S8 / Android 14、GameActivity) で打鍵・ソフトキーボード・日本語の変換・裏から戻ったときの
    描き直しを確認。クリップボードと、外部キーボードでの日本語は未確認。
- `DragManager::start_active`: 動かすのを待たずにつかむ。
- `DeclarativeApp::on_window_focus(focused)`: 窓が前に出た / 外れた (Android ではアプリが前に戻った / 裏に回った)
  ときに呼ばれる。利用者がこの端末に向き直った合図に使える。既定は何もしない。

### Changed

- **`GpuRenderer::surface` は `Option<wgpu::Surface>`** (破壊的)。Android で裏に回っているあいだは無い。
- **スクロールする欄の中のつかめる要素 (`.draggable()`) は、指では長押ししてからつかむ** (iOS / Android の
  決まり)。なぞればスクロールする。前は動かした瞬間にドラッグになり、つかめる行が並ぶ欄を指でスクロール
  できなかった。マウスと、スクロールしない所の要素は今までどおり。

### Fixed

- 指でスクロールする欄を、中身が収まっている向きにも引っぱれていた。縦にしか流れない一覧を横に引くと、
  ゴムのように伸びて左右にぐらついた。収まっている向きは動かさない (iOS の既定と同じ)。
- ドラッグを 5 秒以上続けると取り消されていた。離しを取りこぼしたときの保険が、動かしている最中にも効いて
  いた。動いているあいだは数え直す。

## [0.62.0] - 2026-11-17

### Changed（破壊的）

- **wgpu を 24 から 30 に上げた**。macOS の描画の層が古い `block` (0.1.6) を引いていて、ビルドのたびに
  「将来の Rust で通らなくなる」と警告が出ていた。wgpu 30 で Metal の層が `objc2-metal` に替わり、普通の
  ビルドからこの警告が消えた。
  - **`SceneApp` で自分で描くアプリ** (`SceneRenderContext` の `device` / `encoder` を使う所) は wgpu 30 の
    書き方に直す。よく出るのは:
    - `RenderPassColorAttachment` に `depth_slice: None`、`RenderPassDescriptor` に `multiview_mask: None`
    - `RenderPipelineDescriptor` の `multiview` → `multiview_mask`
    - `PipelineLayoutDescriptor` の `push_constant_ranges: &[]` → `immediate_size: 0`
    - `bind_group_layouts: &[&a]` → `&[Some(&a)]`、頂点の `buffers: &[L]` → `&[Some(L)]`
    - `device.poll(wgpu::Maintain::Wait)` → `device.poll(wgpu::PollType::wait_indefinitely())` (`Result` を返す)
    - `slice.get_mapped_range()` が `Result` を返す
    - `wgpu::Instance::new` は記述子を値で受け、`InstanceDescriptor` に `Default` は無い
      (`..wgpu::InstanceDescriptor::new_without_display_handle()`)。`request_adapter` は `Result` を返し、
      `request_device` は引数 1 つ
  - **`GpuRenderer::render` / `render_frame` などは `sabitori::SurfaceError` を返す** (前は
    `wgpu::SurfaceError`)。wgpu 30 で描き先の 1 枚を取る口がエラー型を持たなくなったため。`Timeout` /
    `Occluded` (窓が隠れている、新設) / `Outdated` / `Lost` / `Validation`。`OutOfMemory` は無くなった。
  - **`sabitori-reel` の `three-d` は、`seimei` が wgpu 30 に上がるまで使えない** (seimei v0.4.1 は wgpu 24 で、
    型を混ぜられない)。付けると理由を書いたコンパイルエラーになる。`three-d` で動画を作るなら v0.61.0 以前の
    タグで。
  - GPU に求める下限のうち、段の間で渡す値の数は単位が変わった (wgpu 30 は `@location` の数で数える)。
    `rect.wgsl` の 15 個で、WebGL2 の既定 15 にちょうど収まる。足りない環境では
    `max_inter_stage_shader_variables` の名前で知らせる。

## [0.61.0] - 2026-11-12

### Fixed

- **テキスト欄 (`text_input` / `text_area`) をマウスで選べるようにした**。押した所にキャレットを置くだけで、
  ドラッグしても選べず、⇧+矢印と ⌘A でしか選べなかった。ドラッグで範囲、ダブルクリックで語 (⌥← と同じ
  文字種の区切り)、トリプルクリックで行 (`\n` で区切った段落、改行は含めない)。クリックの手のぶれ (4px 以内)
  は選択にせず、語・行を選んだ後のぶれでも選択は崩れない。伏字の欄はダブルクリックでも全体を選ぶ (語の区切りを
  見せない)。マウスだけ (指は今までどおり)。

### Changed（破壊的）

- **`PendingMove` に `Span` / `Word` / `Line` を足した** (上の選択の予約)。`PendingMove` を網羅で `match` して
  いる所は腕を足す。

## [0.60.0] - 2026-11-11

### Added

- **`PickOptions::paths_only()`** — 選ばれたファイルの中身を読まず、場所だけ受け取る (`bytes` は空、`path` に場所)。
  0.59 で場所を返すようになったが、場所だけ欲しいときも丸ごとメモリに読んでいた (ファイラで大きな動画を選ぶ、
  など)。web は場所を渡せないので効かない (今までどおり中身を読む)。
- **`Key::Semicolon` / `Quote` / `Backquote` / `Backslash`** (`;` `'` `` ` `` `\`)。`Key::Other` に落ちていたので
  ショートカットにできず (⌘; ⌃` など)、`shortcut_field` で押しても何も起きなかった。⇧ 付きの形 (`:` `"` `~` `|`)
  も同じキー。`Chord` は `cmd+;` / `ctrl+backquote` などを読む。

### Changed（破壊的）

- **`SaveResult::Failed(String)` を足した**。`save_as` は、保存先を選んだあと書けなかったとき (権限が無い・空きが
  無いなど) も `Cancelled` を返していて、アプリは「保存できませんでした」と出せなかった。`SaveResult` を網羅で
  `match` している所は腕を足す。`save` (`bool`) は今までどおり `false`。
- **`PickOptions` に `paths_only` を足した**。`PickOptions { .. }` と全部書いて組んでいる所は欄を足す
  (`PickOptions::new()` からなら要らない)。
- **`Key` に 4 つ足した** (上)。`Key` を網羅で `match` している所は腕を足す。これらの鍵は `KeyInput` で
  `Key::Other` ではなく自分の名前で届く。

## [0.59.0] - 2026-11-11

### Added

- **ショートカットの表 (`Keymap` / `Chord` / `KeyCommand`、`sabitori-input`・`sabitori::*` から)**。lustar・mearie・
  bamiri・matcha が同じものを手で書いていた (合わせて約 2,000 行)。
  - `Chord` — 鍵 1 つと修飾キー。設定から `cmd+shift+t` / `⇧⌘T` / `mod+,` (`mod` は macOS で ⌘・他で Ctrl) を読み、
    `to_config()` で同じ形に書き戻し、`label()` で `⇧⌘T` (macOS) / `Ctrl+Shift+T` (他) と出す。`from_event` で
    押された鍵から作る (修飾キーだけの押下は `None`)。`is_plain()` は文字を打つのと同じ押し方か
  - `Keymap<C: KeyCommand>` — 既定の表と、利用者が変えた分 (`overrides()`、これだけを保存する) を分けて持つ。
    `lookup_event` で `on_input` からそのまま引ける。`assign` は同じ鍵を持っていた他の操作から外し、外れた操作を
    返す (「⌘F は検索から外れました」)。`reset` / `reset_all`、既定と同じにしたら設定から消える。`reserve` で
    割り当てさせない鍵 (⌘Q など)。設定の読めない行・知らない操作は飛ばして残りは効かせる
    1 つの鍵は 1 つの操作にだけ付く — 取り合いになったら利用者が変えた操作が既定のままの操作に勝ち、負けた方
    からは外す (`is_default` は既定の鍵を取られていれば `false`、`reset` で取り返せる)
- **ショートカットを押して登録する欄 `shortcut_field` (`ShortcutFieldState` / `ShortcutFieldStyle` / `Recorded`)**。
  押すと待ち受けになり、次に押した組み合わせを捕まえて `take_recorded()` で渡す。待ち受けの間はキーを全部吸う
  (他のショートカットが鳴らない)。修飾キーだけでは決まらず、⌫ / ⌦ は「外す」、Esc と他を押すとやめる。
  決めた鍵を離すまで、その鍵の繰り返しと出る文字も吸う (同じ押下の `j` が下の一覧を動かさず、長めに押しても
  いま割り当てた操作が鳴らない)。ランタイムがテキスト欄と同じく焦点のある
  欄へキーを回すので、アプリの配線は `tick` で受け取るだけ。
- **ファイル選択が場所 (パス) を返す、フォルダを選べる、最初に開く場所を決められる、保存先を返す**。
  - `PickedFile::path` — native では選ばれたファイルの場所 (web は `None`、ブラウザが渡さない)。csvmac は場所が
    無く、開いたファイルを ⌘S で書き戻せずに毎回保存先を聞いていた
  - `PickOptions::folders()` — ファイルではなくフォルダを選ばせる (中身は読まず、`path` に場所。web は
    `Unsupported`)。mearie は osascript で、zunou は `rfd` で選んでいた
  - `PickOptions::start_in(dir)` / `SaveOptions::start_in(dir)` — 最初に開く場所
  - `files::save_as(name, bytes, SaveOptions) -> SaveResult` — 保存先を選ばせて書き、書いた場所を返す
    (`Saved(Some(path))`、web は `Saved(None)`)。`save` は今までどおり `bool`
  - `PickedFile::new(name, bytes)` / `.with_path(path)` (テストで結果を差し込む用)
- `Harness::key_with_text(key, modifiers, text)` — 押下とその文字を 1 つの出来事で送る (実機と同じ)。
- `tui_gallery` に Shortcuts (56 種目)。表の鍵で鳴り、欄で付け替え、取られた鍵は移り、修飾キー無しは断る。

- `ToastManager::to_overlay_themed(w, h, &AppTheme)`。地・文字・枠と、種類の印 (Info / Success / Warning /
  Error) の色をテーマから取る。`to_overlay` は種類の印が Material の色の決め打ちだった (そのまま残してある)。
- `Harness::tap_at(x, y)` — 指でタップする (iPad などの指の道を通る)。
- `Key` / `Modifiers` / `MouseButton` / `PointerKind` / `WheelPhase` などの入力の型に `Hash` を付けた。
  ショートカットの表を `HashMap` で持てなかった (mearie が「Key is not Hash」と書いて回避していた)。

### Fixed

- **`run_scene` (`SceneApp`) が宣言的ランタイムと同じ道を通るようになった**。`scene_app.rs` に宣言的ランタイムを
  手で写したもの (約 1,500 行・テスト 0 本) が別にあり、直しが届かずにずれていた。下はどれも `run_scene` だけで
  起きていて、今は `run_declarative` と同じに動く:
  - UI の文字が Retina で 1 倍のまま焼かれ、ぼやけていた (文字の組版に窓の倍率を渡していなかった)
  - `text_input` / `modal` / `ask_dialog` / `.click(ctx, ..)` など、登録して動く部品が黙って何もしなかった
  - `files::pick` / `dialog::ask` の答え、`tasks()` (#64)、`on_close_requested`、Tab での焦点移動が届かなかった
  - 無効 (`disabled`) なボタンが押せた (#62)、キーを離したことがアプリに届かなかった
  - 重ね物が 1 つだけのときに左上に潰れた、重ね物の中の `.scroll(id)` が動かなかった
  - `titlebar()` / `extra_windows()` / `on_open_paths` / ⌘Q の確認が効かなかった

  主窓の描く段 (シーン → UI)、作るとき (深度 + `setup`)、大きさが変わったとき (`on_resize`)、生のマウスの動き
  (`on_raw_motion`) だけを宣言的ランタイムに差し込む形にした。`SceneApp` の口と `run_scene` の呼び方は変わらない。
  `Harness` も `SceneApp` をそのまま回せる。
- **本文中のリンク (`link_ranges`) を指でタップしても鳴らなかった**。マウスで押すと `on_click(link_id)` が
  鳴るのに、タッチの道はリンクを見ていなかった。
- **テキスト欄を指でタップしても、キャレットが触れた所に来なかった** (マウスでは押した所に来る)。
- **別窓 (`extra_windows`) で、無効 (`disabled`) な要素を押すと `ExtraInput::Click` が飛んでいた**。主窓は
  鳴らさない (#62)。意味だけの領域 (role / label だけ) を透過しないのも別窓だけだった。

### Changed

- **`PickedFile` に `path` を足した**。`PickedFile { name, bytes }` と全部書いて組んでいる所 (テストの差し込みなど)
  は `PickedFile::new(name, bytes)` にする。
- **押下の判定を 1 本にした** (`runtime_shared::press_hit`)。主窓のマウス・タッチと別窓が、当たり判定 →
  焦点 → クリック → つかむ、を 3 か所に写していて、上の 3 つはその写しのずれだった。
- **ツールチップの色がアプリのテーマ (`ctx.theme`) に従う**。暗い色の決め打ちだったので、明るいテーマでも
  暗い札が出ていた。
- **`ModalStyle` に `title_color` を足した** (`from_theme` は `text_primary`)。`modal()` の見出しの色が
  `#e8e8f0` の決め打ちで、明るいテーマでは読めなかった。`ModalStyle { .. }` を全部書いて組んでいる所は
  この欄を足す必要がある (`..ModalStyle::from_theme(..)` なら要らない)。
- **使われていない `Modal` 構造体 (アプリが `tick` を回す古いモーダル) と `Panel` / `PanelSide` を消した**。
  `ModalState` + `modal()` に置き換わっていて、手元のどのアプリからも使われていなかった。
- `sabitori-widgets` の冒頭の例を `default_dark()` から `from_theme(&ctx.theme)` に (テーマに沿わない書き方を
  教えていた)。
- ROADMAP: 閉じた issue 10 件が「未着手」のままだったのを済みにし、利用側のアプリの洗い出し
  (ショートカット表・パスを返すファイル選択・タブの帯・時刻指定の起こし など) と OS ごとの抜けを足した。

## [0.58.0] - 2026-11-09

### Added

- **確かめのダイアログを窓の中に描く部品 `ask_dialog` (`sabitori-widgets`)**。`dialog::ask` に渡すのと同じ
  `Ask` (問い・補足・ボタン) を、窓の中央に重ねて描く。OS の確かめの窓と同じ振る舞いにしてある — 1 つ目の
  ボタンが既定で右端・Return で押され、`cancel_button` は Esc で押され、背景を押しても閉じない。出ている間は
  キーを全部吸い (下の欄に文字が入らない)、出している間に聞いた問いは答えた後に順に出る。見た目は
  `AskDialogStyle` (`from_theme` で `AppTheme` の色、`mono` で端末風)。状態は `AskDialogState`。
- **`dialog::ask` が web / Windows / Linux でも聞けるようになった**。これまでは `Answer::Unsupported` を返す
  だけで、「アプリが自分の画面で聞く」ことになっていた。今はランタイムが `ask_dialog` を窓の上に重ね、キーを
  回し、答えを同じ `on_dialog_answered` に届ける — アプリは何も配線しなくていい。macOS は今までどおり
  `NSAlert` で、`DeclarativeApp::native_dialogs()` を `false` にすると macOS でも窓の中に描く (見た目を
  アプリに揃えたいとき)。見た目は `DeclarativeApp::ask_dialog_style()` (既定は `ctx.theme` の色)。
  ボタンの id は `"sabitori::ask::button::{n}"` なので、`Harness` から押せる (OS の窓と違い `test_deliver`
  で答えを差し込まなくていい)。ダイアログの上の押下では、下の欄の焦点を外さない (閉じた後そのまま打てる)。

### Changed

- `dialog::Ask` は `sabitori_widgets::Ask` の再公開になった (部品と同じ型)。`sabitori::dialog::Ask` の
  書き方はそのまま通る。`Answer::Unsupported` は、メインスレッド以外から聞いたときだけになった。
- IME の変換・確定と iOS / web の文字を配る 3 か所が同じ処理を持っていたので、1 つにまとめた
  (`dispatch_text_event`)。確かめのダイアログが出ている間はここで止める。
- **`tui_gallery` のヘッダーを窓の帯にした**。OS 標準のタイトルバーの下にヘッダーを描いていたので、帯が 2 段に
  重なっていた。`Titlebar::Custom` で OS の帯を消し、ヘッダーをつかみどころ (`window_drag`) にして、窓のボタンを
  `titlebar_buttons` で並べる — Modern は左に信号の丸、TUI は右端に − □ ✕ (色は端末のテーマから)。自前のボタンを
  描くのは macOS だけ (他の OS は OS の帯が残る)。縁の外側からつかみにくくなるので `resize_handles` も付けた。
- **`tui_gallery` の Backdrop Blur に、透け具合のスライダーを 2 本付けた**。窓の地と舞台の濃さ (Ground、
  0 で素通し・1 でいつもの濃さ) と、ぼかした板に重ねる色の濃さ (Tint)。これまでは地を 12% に決め打ちしていて、
  後ろが賑やかだと何も読めなかった。一覧はこの間だけ不透明な地を敷き、後ろの窓の文字と重ならないようにした。
  ギャラリーのスライダーは 1 本専用の配線だったので、`SliderKind` で何本でも持てるようにした。
- **`tui_gallery` の Dialog を、OS の確かめの窓 (NSAlert) から窓の中に描くダイアログにした**。sabitori で描いた
  部品の見本なのに、そこだけ OS の窓 (しかも .app でないので絵がフォルダ) が出て、皮にも合っていなかった。
  `native_dialogs()` を `false` にして `dialog::ask` を呼ぶだけにし、見た目は `ask_dialog_style()` で皮に
  合わせる (TUI は等幅)。撮影用に `TUI_GALLERY_ASK=save|delete` で問いを開いた状態から始められる。

## [0.57.0] - 2026-11-08

### Fixed

- **字間 (`letter_spacing`) を付けた文を折り返すと、行が箱からはみ出していた**。cosmic-text は字間を知らない
  ので、箱の幅で折り返してから 1 字ごとに字間ずつずらすと、行は `字間 × (字数 − 1)` だけ長くなる
  (14px・字間 1.5 の長い文で、幅 320 の箱に 376px の行)。どの行も字間込みで箱に収まるまで、折り返しの幅を
  詰めて組み直す。計測・キャレットの位置・行数の切り詰め (「…」の幅の判定も)・描画が同じ道を通るので、測った
  箱と描いた行の折り返しが揃う。はみ出しのテスト (`Harness::overflows`) はレイアウトの寸法を見るので
  拾えなかった — `tui_gallery` の Modern の見た目 (説明文に字間 0.25) で、行の末尾の語が舞台の端で切れていた。

### Added

- **`SplitPaneState::on_input_in(id, event, hovered, area)`: 分割ペインを窓の中のどこに置いても、仕切りが指に
  付いてくる**。`area` は分割ペインの箱 (`split_pane` は箱に `id` を付けるので `BuildResult::region_rect(id)`
  で取れる) で、指の位置を箱の端から測る。今までの `on_input(.., total)` は箱が窓の左上から始まる前提で、
  一覧の右や帯の下に置くと、置いた所の分だけ仕切りが指からずれていた (`on_input` は今まで通りで、
  中身は `on_input_in` を窓の左上に置いた形で呼ぶ)。

### Documentation

- **`tui_gallery` を 37 種から 55 種にした**。v0.42 以降に足した要素と、それより前からあってギャラリーに
  無かった部品を入れた。新しい区分は DATA (表・木・分割ペイン・仮想リスト・複数行の入力欄)・EFFECTS
  (パスと SVG・放射グラデーションと粒子・マスク・重ね方・ぼかし/回転/ズーム・窓の後ろのぼかし)・WINDOW
  (窓のボタン)。TEXT に縦書きと 1 字ずつの動き、FORMS に日付と時刻・色、INTERACTION にメニューの色帯と
  ダイアログを足した。どれも TUI と Modern の 2 つの見た目で、はみ出しと id の重なりのテストに掛かる。

## [0.56.0] - 2026-11-07

### Added

- **`DeclarativeApp::on_close_requested(reason)`** — 利用者が窓やアプリを閉じようとしたときに聞く。
  `false` を返すと閉じない。来るのは窓の閉じるボタン (`.window_action(WindowAction::Close)` のボタンも)
  と、macOS の ⌘Q・Dock の「終了」・ログアウト (`CloseReason::Window` / `CloseReason::Quit`)。
  キー (⌘W など) はランタイムが持たないので、アプリが自分で閉じる `take_close_request` はここを通らない。
  終了は窓ごとに聞き、断った窓があれば終わるのをやめて、よいと言った窓だけ閉じる。
  macOS の終了は、winit の delegate に無い `applicationShouldTerminate:` を足して `NSTerminateLater` で待たせ、
  ループの中で聞いてから答える。既定は `true` (今までどおり閉じる)。
- **`sabitori::dialog`** — OS 標準の確かめのダイアログ。`dialog::ask(key, Ask::new(..).button(..).cancel_button(..))`
  で出し、押されたボタンが `DeclarativeApp::on_dialog_answered(key, Answer::Button(i))` に届く
  (届け方は `files::pick` と同じ)。macOS は `NSAlert`、ほかは `Answer::Unsupported`。
  テストからは `dialog::test_deliver` で答えを差し込める。
- **`Harness::request_close(reason)`** — 閉じるボタン / 終了を押したのと同じく `on_close_requested` を通す。

## [0.55.0] - 2026-11-05

### Added

- **`sabitori_gpu::UnmetLimit` を公開した**。`GpuInitError::DeviceRejected { unmet }` の型なのに crate の外から
  名前を書けなかった (`pub(crate)` だった)。

### Changed（破壊的）

- **MSRV (`rust-version`) を 1.85 から 1.88 に上げた**。let-chains (`if a && let Some(x) = ..`) を使うため。
  これまでは `[workspace.package]` に 1.85 と書いてあるだけで、各 crate が受け取っておらず
  (`rust-version.workspace = true` が無かった)、どこでも検査していなかった。今は全 crate が名乗り、CI の
  `msrv` ジョブが 1.88 で `cargo check` を通す。

### Fixed

- **`examples/filer.rs`: ⌘⌫ (ゴミ箱へ入れる) が効かなかった**。素の ⌫ (上のフォルダへ) の腕が先にあって、
  ⌘ 付きの腕に届いていなかった。

### Documentation

- **`MarkdownOptions::link_id_prefix` はまだ効かない、と書いた**。markdown のリンクは今は押せず (文字の後ろに
  URL を `(…)` で添えるだけ)、id も付かない。doc は「押すと `{prefix}{url}` の id が届く」と書いていた。

### 内部

- clippy の警告を 0 件にした (v0.54.0 時点で 270 件ほど)。CI の clippy は `-D warnings` で、版を固定し
  (`1.99.0`)、Linux・feature net・wasm の 3 通りを見る。引数の多さ (`too_many_arguments`) だけは workspace で
  止めた (描画・計測の関数は値を 1 つずつ受けるのが普通で、散らばっていた 25 個の `#[allow]` も消した)。

## [0.54.0] - 2026-11-04

### Added

- **`titlebar_buttons`: 自前で描くタイトルバー (`Titlebar::Custom`) に、窓のボタンを並べる部品**
  (sabitori-widgets)。ボタン 1 個は「名前・絵・押すと起きること」の組 (`TitlebarButton`) で、起きることは
  窓の操作 (最小化・拡大・フルスクリーン・閉じる) かアプリの操作 (`on_click("{id}:{key}")` で受ける) のどちらか。
  並びと見た目をまとめた `TitlebarButtons` にプリセットが 2 つある。
  - `TitlebarButtons::windows(theme, height)` — 帯の右端に − □ ✕ (帯の高さいっぱいの四角、閉じるは赤)
  - `TitlebarButtons::traffic_lights()` — 帯の左端に赤・黄・緑の丸 (絵は指が乗ったときだけ)

  中身はただの `Vec` で、`insert` / `push` / `remove` / `edit(key, ..)` で足す・外す・絵や機能を差し替える。
  絵は組み込みの線 (□ は拡大中に「元に戻す」へ、フルスクリーンの四隅は中で内向きに変わる)・文字・SVG の `d`
  (座標系の大きさによらず同じ太さの線) から選ぶ。フルスクリーン中に隠すかは機能で決まる (最小化・拡大・閉じるは
  OS の信号ボタンが戻る macOS でだけ隠す。フルスクリーンのボタンは隠さない)。例は `examples/custom_titlebar.rs`。
  今まではアプリごとに − □ ✕ の見た目・フルスクリーン中に隠す判定・クリックの振り分けを書き写していた。
- **`Element::window_action(WindowAction)`: 押すと窓そのものを操作する要素**。`WindowAction` は
  `Minimize` / `ToggleMaximize` / `ToggleFullscreen` / `Close`。ランタイムがクリックのその場で窓に掛けるので、
  アプリは窓のハンドルも `set_minimized` 等の振り分けも持たなくていい。閉じるは OS の閉じるボタンと同じ道
  (アプリの `Drop` も走る)。クリックは今まで通りアプリの `on_click` にも届く。`.id()` が要る。宣言的ランタイムの
  主窓と別窓で効く (別窓の閉じるは、OS の閉じるボタンと同じく主窓ごと)。
- **`ViewContext::window_state` (`WindowState { fullscreen, maximized }`)**: 窓が今フルスクリーンか・拡大して
  いるか。OS 側の操作 (帯のダブルクリック・ショートカット) で変わった分も入る。`WindowState` は
  `#[non_exhaustive]` で、外の crate では `WindowState::default()` から作って欄を書き換える。
- **`Harness::take_window_action()` / `Harness::set_window_state(state)`**: 窓の操作ボタンが頼んだことを
  取り出す・`ctx.window_state` を決める (Harness には窓が無いので)。

### Changed（破壊的）

- **`ViewContext` に `window_state: WindowState` が増えた**。全部の欄を書いて作っている所 (テスト等) は
  `window_state: Default::default()` を足す。
- **`HitRegion` に `window_action: Option<WindowAction>`、`Element` に同名の欄が増えた**。全部の欄を書いて
  作っている所は `window_action: None` を足す。

### Fixed

- **macOS: メニューバーを自動で隠す画面で、拡大した窓を帯のダブルクリックで元に戻せなかった**。その画面では
  `visibleFrame` がメニューバーの所まで含むので、拡大した窓は OS にメニューバーの下へ押し込まれ、AppKit が
  「拡大していない」と判断する (`isZoomed` が `false`)。そのため 2 回目の `zoom` はもう一度拡大するだけで、見た目は
  何も起きなかった。拡大する前の枠を覚えておき、AppKit が拡大に気付いていない時はそこへ戻す。窓のボタンの拡大
  (`WindowAction::ToggleMaximize`) も同じ道を通る。拡大しているかの判定 (`ctx.window_state.maximized`) も、
  `isZoomed` に加えて画面の使える所を埋めているかで見る。

## [0.53.1] - 2026-11-04

### Fixed

- **⌘Q で終わる時も、開いていた窓のアプリの `Drop` が走る**。macOS の「終了」(⌘Q・Dock の終了・AppleScript の
  `quit`) では、winit が窓を閉じたあと片付けずにプロセスを終えるので、アプリの `Drop` が走っていなかった (窓を
  閉じた時は走る)。終わる直前の状態 (窓の位置・大きさ、まだ書いていない設定) を書き残せるようになった。

## [0.53.0] - 2026-11-03

### Added

- **`MenuItemDef::with_swatch(color)`: メニューの行の名前の後ろに、蛍光ペンのような色の帯を敷ける**。色を選ぶ
  メニューで、それぞれの色の見え方を選ぶ前に見せるため。色は渡したまま塗る (濃さは渡す側の alpha で決める)。
  帯は名前より左右に少しはみ出し、行より低い。その余白の分だけ左へずらしてあるので、名前の位置は帯の無い行と
  同じ。右クリックメニュー (`ContextMenuState`) とメニューバー (`MenuBarState`) の両方で効く。

### Changed（破壊的）

- **`MenuItemDef` に `swatch: Option<Color>` が増えた**。全部の欄を書いて作っている所は `swatch: None` を足す。
  `action()` / `separator()` で作っている所はそのまま。

## [0.52.0] - 2026-11-02

### Added

- **`ExtraWindow::resize_handles`: 別窓にも、縁と角の内側に大きさを変える持ち手を置ける** (既定は置かない)。形と
  効き方は主窓の `DeclarativeApp::resize_handles` と同じ — 縁の内側の帯と下の 2 つの角の内側の四角でカーソルが
  大きさ変えの矢印になり、押すとアプリには渡さずにその縁から窓の大きさを変える。持ち手の上の部品はホバーも押下も
  受けない。掴める帯 (`.scrollbar_grab()`) を掴んでいる間 (掴んだまま縁を横切る) とフルスクリーン中は効かない。
  枠の無い板 (`decorations: false`。Quick Look のような) を人に伸ばし縮みさせたい時に置く。

### Changed（破壊的）

- **`ExtraInput` に `Resized { width, height }` が増えた** (別窓の大きさが変わった。論理 px)。持ち手や OS で人が
  変えた時も、`extra_windows()` の大きさを変えて変わった時も来る。人が変えた大きさを覚える、大きさに合わせて
  中身を作り直す、に使う。`ExtraInput` を `match` で受けている所は、新しい変種の腕 (か `_ => {}`) を足す。
- **`ExtraWindow` に `resize_handles` が増えた**。`..ExtraWindow::default()` を付けずに全部の欄を書いて作って
  いる所は、`resize_handles: None` を足す。

## [0.51.0] - 2026-10-31

### Added

- **`Element::backdrop_blur(material)`: 要素 1 つの箱の後ろだけをぼかす (macOS)**。窓の後ろのデスクトップや
  他の窓が、その箱の形 (位置・大きさ・角の丸み・不透明度) で磨りガラス越しのように見える。これまでは窓全体か
  上の帯 (`backdrop_blur_top_strip_height`) しかぼかせず、画面いっぱいの透明な窓に浮かべるドックやポップアップは
  不透明な板にするしかなかった。ぼかすのは OS (`NSVisualEffectView`) で、箱ごとに 1 枚を窓の描画の下に敷き、
  毎フレーム箱に合わせて動かす (スライドやフェードにも付いてくる)。要素自身の塗りはその上に描くので、透ける色にする。
  別窓 (`extra_windows`) でも効く。macOS 以外では何もしない。
- **`BuildResult::backdrops`** (`BackdropRegion` の並び): 組んだ木の中で後ろをぼかす箱。

### Changed

- **`BackdropBlur` を `sabitori-core` へ移した** (`sabitori::BackdropBlur` はそのまま使える)。要素に付ける
  ために core から見える必要があった。`PartialEq` / `Eq` も付けた。

## [0.50.0] - 2026-10-30

### Added

- **`DeclarativeApp::resize_handles`: 窓の縁と角の内側に、大きさを変える持ち手を置く** (既定は置かない)。中身を窓の
  上端まで広げた窓 (`Titlebar::Unified` / `Custom`) は、macOS で縁の外側からつかみにくい — Finder は縁に吸い付くのに、
  内側の細い所でしか効かない。macOS 26 は角のつかめる所 (角を中心にした 19 × 19 px) が丸い角に削られ、見えている
  窓の上に 4 分の 1 ほどしか残らないので、角では特に目立つ。持ち手を置くと、縁の内側の帯 (`ResizeHandles::edge`、
  既定 4px) と下の 2 つの角の内側の四角 (`corner`、既定 16px) でカーソルが大きさ変えの矢印になり、押すとアプリには
  渡さずにその縁から窓の大きさを変える。持ち手の上の部品はホバーも押下も受けない。上の角を広げないのは、帯の部品
  (閉じるボタン等) が角まで来ることが多いため。フルスクリーン中は置かない。
  - macOS は winit が大きさ変えを OS に頼めない (`drag_resize_window` が未対応) ので、押した時の窓の枠とカーソルの
    画面上の位置を覚え、動いた分だけ枠を変える (最小・最大の大きさで止まり、つかんでいない側の辺は動かさない)。
    他の OS は `drag_resize_window` で OS に渡す。
- **`Cursor::ResizeNwse` / `Cursor::ResizeNesw`** (斜めの大きさ変えの矢印)。

### Changed（破壊的）

- **`WindowGesture` に `Resize(ResizeEdge)` が増えた** (縁の持ち手を押した)。`WindowGesture` や `Cursor` を
  `match` で受けている所は、新しい変種の腕 (か `_ => {}`) を足す。

## [0.49.0] - 2026-10-29

### Changed（破壊的）

- **別窓のホイール (`ExtraInput::Wheel`) に、回した時のカーソルの位置 (`x` / `y`、別窓の論理 px) と修飾キー
  (`modifiers`) が載るようになった**。Cmd+ホイールでカーソルの所を軸に拡大する、が別窓でも書ける (主窓の
  `InputEvent::Wheel` と同じ材料)。これまでは `dx` / `dy` だけで、どこで回したか・Cmd を押していたかが
  分からなかった。`ExtraInput::Wheel { dx, dy }` と書いて受けていた所は `{ dx, dy, .. }` にする。

### Added

- **別窓の上のトラックパッドのピンチが、`ExtraInput::PinchStart` / `Pinch` / `PinchEnd` で届く**。`Pinch` の
  `scale` は主窓の `on_pinch` と同じく、つまみ始めからの累積倍率 (1.0 から)。`x` / `y` はカーソルの位置
  (トラックパッドは中心を持たないので、主窓と同じ)。これまで別窓の上のピンチは捨てていた。`ExtraInput` を
  `match` で受けている所は、新しい変種の腕 (か `_ => {}`) を足す。

## [0.48.0] - 2026-10-27

### Changed（破壊的）

- **URL の画像を取りに行くのは feature `net` を入れたときだけになった (既定は off)**。`ViewContext::image_url` /
  `image_url_max` / `image_data` に URL を渡しても、`net` が無ければ取りに行かず、読めなかった画像として扱う
  (起動して最初の 1 回だけ、書き方をログに出す)。URL の画像を使うアプリは
  `sabitori = { ..., features = ["net"] }` を足すこと。これまでは通信しないアプリにも HTTP と TLS の一式
  (reqwest / hyper / rustls) が必ずビルドされて入っていて、v0.46.3 で直した rustls の穴も一緒に配っていた。
  `net` が無ければ、native のビルドからそれらが消える。wasm も同じスイッチにしてある (web でだけ動くアプリを
  作らないため)。
  - `font_asset!` で宣言したフォント (wasm では起動時に取りに行く) は、`net` と関係なく取りに行く。アプリ自身の
    ファイルなので、`sabitori-net` を通さずブラウザの fetch を直に呼ぶ。
  - `sabitori-net` を直に依存に入れているアプリ (`sabitori_net::http` を使う業務 API など) は何も変わらない。

### Security

- **HTTPS の相手の証明書が本物かを、OS に確かめてもらうようにした** (`sabitori-net`)。reqwest を 0.13 に上げ、
  rustls-platform-verifier を使う: macOS / iOS は Security.framework、Windows は CryptoAPI、Linux はディストリの
  証明書ストア。これまでは信頼する発行元の一覧 (webpki-roots) を自前で抱えていて、v0.46.2 ではその一覧が
  古いせいで、信頼を外された中間証明書を受け入れていた (RUSTSEC-2026-0381 / 0382)。一覧は OS の更新で新しく
  なり、会社などで OS に足した証明書もそのまま通る。暗号のやり取りは今まで通り rustls (TLS 1.3) で、暗号の
  部品は ring から aws-lc-rs に替わり、量子計算機に強い鍵交換 (X25519MLKEM768) を最初に出すようにした
  (ring はこれを持たず、これまでは使えなかった)。
  - OS の TLS (`native-tls`) にしなかったのは、macOS / iOS では Apple が非推奨にした SecureTransport を使い、
    TLS 1.2 止まりになるため。

## [0.47.0] - 2026-10-27

### Added

- **`GpuRenderer::render_offscreen`: 画面と同じ描き方で、画面ではなく透明な地の画像に 1 枚描いて読み戻す**。
  大きさは画面と同じで、色は乗算済みのまま返る。下の「窓の外へ持ち出すドラッグの絵」に使っている。

### Fixed

- **窓の中で掴んだ物を窓の外へ持ち出すと、掴んだ絵が見えなくなっていた (macOS)**。`on_drag_out` で始める
  OS のドラッグ (`start_file_drag` / `start_file_drag_movable`) は透明な 1×1 の仮の絵を付けていたので、
  窓を出たところで何も見えず、Finder の上だけ Finder が自分の絵に描き替えて見え、窓へ戻すとまた消えていた。
  今は、窓の中で描いていた `drag_ghost` を窓を出る瞬間に画面と同じ描き方で画像にし、そのまま OS の
  ドラッグの絵にする — 窓の外へ出ても、戻しても、掴んだ絵が変わらない (掴んでいる所も同じ)。ゴーストを
  描かないアプリでは、ファイルそれぞれのアイコンを右下へずらして重ねる (Finder と同じ)。
- **macOS の OS のドラッグで、渡した絵 (`start_file_drag_with_preview`) が上下にずれた所から始まっていた**。
  winit の view は上下が逆 (左上が原点) なのに、窓の座標 (左下が原点) のまま絵の場所を決めていた。

## [0.46.5] - 2026-10-27

### Fixed

- **格子 (`cell_grid`) でセルより広い字形を縮めるとき、横にだけ縮めていたので形が潰れていた**。`①〜④` のように
  丸数字のすぐ後ろに字があると (0.46.4 で直したのは後ろが空いているときだけ)、`①` は縦長の楕円になり中の数字も
  読めなかった。縦も同じ割合で縮め、上下の中央に置く。縮めた大きさで字形を作り直すので、画素に揃ってにじまない。

## [0.46.4] - 2026-10-26

### Fixed

- **格子 (`cell_grid`) で、1 セルと数える字が全角幅の字形を持つと、半分の幅に潰れて読めなかった**。`①` のような
  丸数字は端末が 1 セルと数えるが、HackGen Console などの字形は全角幅で、セルに収めるため横に半分へ縮めていた。
  次のセルが空いていれば重なる字が無いので、2 セルまで縮めずに描く。次のセルに字があるときと右端の列では、
  今まで通りセルの中に縮める (`⌘→` の `→` に重ならない)。

## [0.46.3] - 2026-10-26

### Security

- **依存に、既知の脆弱性 (RustSec) を持つ版が入っていた**。`sabitori-net` が reqwest 経由で使う rustls に
  4 件 (認証前の ServerHello で、後の接続の鍵交換を古い方式へ落とされる、など)、rustls-webpki と
  webpki-roots に 1 件ずつ (信頼を外された中間証明書を受け入れる)、ほか tokio・crossbeam-epoch に 1 件ずつ。
  どれも互換の範囲の版上げで直るので、`Cargo.lock` を上げた (rustls 0.23.46 / rustls-webpki 0.103.16 /
  webpki-roots 1.0.11 / tokio 1.54.1 / crossbeam-epoch 0.9.21、あわせて yank された clipboard-win 5.4.1 →
  5.4.3)。**利用側のアプリは自分の `Cargo.lock` で版が決まるので、この版に上げても自動では直らない。**
  `cargo update -p rustls -p rustls-webpki -p webpki-roots -p tokio -p crossbeam-epoch` を流すこと。
- `deny.toml` に `[advisories]` を書いてあったのに、CI は `check licenses` しか回していなかった。
  `cargo deny check advisories` を PR ごとと毎日回す (`.github/workflows/advisories.yml`)。直せない残り
  (ビルド時だけ通る quick-xml、上流待ちの保守終了 6 件) は、届かない理由と消える条件を付けて除外した。

## [0.46.2] - 2026-10-23

### Fixed

- **伏字の欄 (`TextInputState::new_secure`) に打った打鍵が、macOS で他のアプリから見えていた**。OS の
  「セキュアな入力」(`EnableSecureEventInput`) を誰も立てていなかったので、入力監視の権限を持つアプリには
  パスワードの打鍵がそのまま流れていた (ブラウザはパスワード欄に焦点があるあいだ立てる)。伏字の欄に焦点が
  あり、窓が前にいるあいだだけ立てる。窓が後ろに回る・ふつうの欄へ移る・窓を全部閉じると下ろす。主窓が
  複数あっても状態はプロセスで 1 つなので、全部の窓を見て決める。
- **Web: 伏字の欄も、ふつうの欄と同じ隠し `<textarea>` で受けていた**。ブラウザからはただの文字欄に
  見えるので、パスワード欄としての扱いを受けなかった。伏字の欄に焦点があるあいだは、隠し
  `<input type="password">` の方で受ける (打った文字は都度消すので DOM には残らない)。macOS では、これで
  ブラウザがセキュアな入力を立てる。

## [0.46.1] - 2026-10-23

### Fixed

- **テキスト欄で、打った字が次の 1 打で消えることがあった**。空の欄で `select_all` した後や、⇧← で選んで
  ⇧→ で戻した後など、選択の起点がキャレットと重なった (幅の無い選択) まま残ると、次に入れた字・貼った字が
  選ばれた状態になり、その次の 1 打で置き換わっていた。⌫ はキャレットの前ではなく後ろの字を消していた。
  字を変える操作 (`insert_char` / `insert_str` / `backspace` / `delete` / `delete_selection`) は起点を捨てる。

## [0.46.0] - 2026-10-19

### Added

- **`DeclarativeApp::on_reopen(has_visible_windows)`: 動いている最中に、もう一度開かれたこと (macOS)**。
  Dock のアイコンを押した、Finder・Launchpad で選んだ、`open -a` を、開かれた回数だけ、最後に焦点を持った
  窓のアプリへ届ける (`on_open_paths` と同じ届け先)。`has_visible_windows` はそのとき見えている窓が
  あったか。何もしなければ見た目は今までどおり (macOS の決まりで、窓が出ていれば前に出すだけ、全部
  しまわれていれば 1 枚戻す)。新しい窓を開くなら、ここで `take_new_windows` に積む。
  winit 0.30 の delegate が `applicationShouldHandleReopen:hasVisibleWindows:` を持たないので、
  `application:openURLs:` と同じく実行時に足している。

## [0.45.0] - 2026-10-19

### Added

- **macOS では、字を Mac の文字の滑らか表示 (Core Text) と同じに描く** ([#165](https://github.com/Mutafika/sabitori/issues/165))。
  縁を sRGB の値で混ぜる描き方は字の形そのままの濃さで、Mac の他のアプリの字より 3〜4 割薄い。Core Text
  は字を太らせて描いている (この Mac で測った):
  - 縦と横に別々に広げる (一辺の正方形とのミンコフスキー和)。縦横の線は `d`、斜めの線は `d√2` 太り、
    曲線は平均で 1.27 倍太る。どの向きにも同じだけ広げる swash の `embolden` では曲線と斜めが 2〜3 割
    足りないので、外形を自前で広げる。
  - 太らせる量 `d` は `字の大きさ (物理 px) × (3 + 5 × 明るさ) / 256` px で、0.6 px で頭打ち。明るさは字の
    色の線形の値で赤 1/4・緑 3/4 (青は効かない)。地の色には依らない。14 px の白い字で 0.44 px、黒い字で
    0.16 px。
  - ヒンティングしない。
  字形はアトラスに太らせる段 (1/32 px) ごとに入る。組んだ結果の鍵には段を足すので、段が同じ色どうしは
  使い回す。`TextRenderer::set_font_smoothing(false)` で前の描き方に戻る (macOS 以外は既定で切)。

### Changed（破壊的）

- **`GlyphAtlas::get_or_insert` が `&mut SwashCache` の代わりに描き方 (`smoothing: Option<u8>`) を取る**。
  字形は sabitori が swash で描くようになったので、`TextRenderer::swash_cache` は無くなった。
- **`GlyphInstance`・`TextDraw`・`CellGridDraw` に `backdrop` (字の下に見える地の色) が増えた** ([#165](https://github.com/Mutafika/sabitori/issues/165))。
  直に組んでいる場合は足す (`GlyphInstance` は `[0.0; 4]`、ほかは `None` = 地が分からない)。字形に地を
  入れるのは `sabitori_text::fill_backdrop`。

### Fixed

- **字の輪郭がにじみ、明るい字は太く、暗い字は細く見えていた** ([#165](https://github.com/Mutafika/sabitori/issues/165))。
  画面は光の量で色を混ぜるので、字の縁 (覆い率が半端な画素) をそのまま混ぜると、暗い地の明るい字は
  縁が明るく太り、明るい地の暗い字は縁が薄くやせる。そこへ明るい字の縁をさらに持ち上げる補正
  (`pow(alpha, 0.6)`) を重ねていた。縁の濃さは、OS の文字描画と同じく「sRGB の値のまま地と混ぜた」
  濃さに揃える。そのために字は下に見える地の色 (祖先の背景を重ねた色、格子ならセルの地の色) を持って
  描く。下が分からない半透明の背景 (壁紙の上に透ける窓の地など) は、半分より濃ければその色を地と
  みなす。地が分からない字 (背景を持つ祖先が無い・グラデーションや画像の上) は、明るい字なら暗い地、
  暗い字なら明るい地の上とみなす。黒地の白い字・灰色の字は細く締まり、白地の黒い字は今より濃くなる。
- **スクロールの端数や `translate` の位置で、字がにじんでいた** ([#165](https://github.com/Mutafika/sabitori/issues/165))。
  レイアウトは整数に丸めてあっても、スクロール量・`translate`・`scale` はその後に足されるので、字形が
  画素の途中に来てアトラスが線形補間で読まれていた。格子 ([#103](https://github.com/Mutafika/sabitori/issues/103))
  と同じく、`text()` と縦書きの字も物理画素に丸めて置く (回した字は除く)。
- **隙間なく並べた四角の継ぎ目に、地の色が細い線になって透けていた** ([#163](https://github.com/Mutafika/sabitori/issues/163))。
  縁を 0.75px の幅でぼかしていたため、縁が画素の境目に乗っていても、内側の画素が塗り切られず、
  境目の両側から地が透けていた (1 段ずつ四角で組んだドット絵の横縞、敷き詰めたセルの継ぎ目)。
  縁は「画素が形に覆われる割合」で塗る。境目に乗った縁はきっちり塗り、半端な位置の縁と角丸は
  1 物理 px でなめらかにする。角を丸めた画像の縁も同じ。縁はわずかに締まって見える。

## [0.44.0] - 2026-10-15

### Removed

- **`sabitori-reel` の作例を全部外した (`examples/` ごと)。** 動画の作例はリポジトリに置かない。
  使い方はクレートの doc の最小の場面で示す。前の版の作例は git の履歴から取り出せる。

### Added

- **`sabitori_core::svg::Svg` — SVG の絵を要素の木にする。** `Svg::parse(src)?.element(幅)` で、
  指定の幅に合わせた `path()` の要素たちになる。解釈は `usvg` に任せる (グループ・変形・CSS・
  `use`・単位)。`id` の付いたグループは自分の範囲を箱にした `div` になり、
  `element_with(幅, |部品, 要素| ..)` で部品ごとに回す・ずらす・薄くするができる (`SvgPart` の
  `id` / `groups` / `index`)。塗りと線は色、グラデーションは止めの色を混ぜた 1 色で近似。模様・
  画像・文字は描かない。`sabitori-reel` も `Svg` / `SvgPart` を出す。

- **作例: 架空業者シリーズ 6 本 (`sabitori-reel`、各 22 秒・2〜4MB)。** どれも架空の店・会社で、
  素材の画像は使わない。
  - `bakery` — 小さなパン屋「Hearth & Hum」。麦とパンが線から描かれて焼き上がり、店名の字が
    生成りからきつね色に焼ける。
  - `night_radio` — 深夜ラジオ局「NIGHT LANTERN 82.4」。針が雑音の中で局に合い、波形が
    なめらかになり、ネオン管の局名がちらついて点く (`Add`)。
  - `old_books` — 古本屋「古書 鳩羽堂」。背表紙が棚に滑り込み、1 冊が開いて、縦書きの
    案内文が墨で書かれ、落款で終わる。
  - `game_studio` — インディーゲームスタジオ「BITMOSS」。緑 4 階調のドット絵、ぷにっと跳ねる
    キャラ (`goo`)、数え上がるハイスコア、点滅する PRESS START。
  - `architects` — 建築事務所「Linework Atelier No.7」。黒鉛の線で平面図が描かれ、寸法が
    数え上がり、立面の壁が立ち上がって影が伸びる。
  - `weather` — 天気アプリ「hareoto」。曇り → 雨 → 晴れで地の色と気温が変わり、週間予報の
    カードが跳ねて並ぶ。

- **作例 `studio` (22 秒)** — 架空の「studio mutafika」の紹介映像。遊び心の方向: 玉が潰れながら
  弾み、2 つがくっついて (`goo`) 名前に弾け、標語がシールのように 1 枚ずつ貼られ、架空の
  プロダクトのカードが配られて扇に開き、ウィンクする顔と紙吹雪で終わる。生成りの紙の地に
  平らな 4 色。紙の粒は止めてあり、22 秒で 2.6MB。

### Fixed

- **書体を名前で指定しても、その書体に無い太さだと別の書体に落ちていた。** ヒラギノ明朝
  (W3 / W6 だけ) を太さ無し (400) で指定すると、日本語がゴシックで描かれた。名前で指定した
  書体にある太さのうち、CSS の決まりで一番近い物に寄せる。
- **途中まで描く線 (`path().trim`) の描き始めに、小さな点が残っていた。** 長さがほぼ 0 の線の
  端の丸だけが描かれていた (モーションブラーの標本で特に出る)。0.5px より短い切れ端は描かない。
- **字ごとの色 (`color_spans`)・検索のハイライト・リンクの下線の色に、要素の不透明度が掛かって
  いなかった。** 要素を薄くしても、色を変えた字だけ濃いまま残った。文字の色と同じく掛ける。
- **`Reel::render_mp4` を並行で走らせると、動画に他の書き出しのコマが混ざっていた。** コマを
  置く作業用のフォルダが全員共通 (`$TMPDIR/sabitori-reel-encode`) で、書く前に消していたため。
  書き出しごとに別のフォルダ (プロセス番号と回の番号入り) を使い、終わったら消す。

## [0.43.0] - 2026-10-15

### Added

- **`.vertical()` — 縦書き。** 字は上から下、列は右から左へ並び、改行か箱の高さで次の列へ送る。
  句読点は升目の右上へ、括弧・ダッシュ・三点リーダー・長音記号・半角の英数字は 90° 回し、
  小さい仮名は右上へ寄せる (書体の縦書き用の字形には頼らないので、どの書体でも同じに組める)。
  列の間は `line_height` (既定 1.6 字)、字の間は `letter_spacing`。大きさは字数と升目から測る。
  `per_glyph` も効く。字の選択・検索のハイライト・リンクには対応していない。
  `sabitori_core::vertical` (升目の割り振り)、`TextRenderer::prepare_vertical`、`TextDraw::vertical`。
  作例 `hojoki` を、改行で縦に並べて句読点を手で動かしていたのをやめ、これに替えた。

- **`.zoom(k)` — 中身ごと描いた絵を中心まわりに `k` 倍する (カメラの寄り・引き)。** `.scaled(..)` は
  字や線を拡大した大きさで描き直すので、ゆっくり動かすと字が画素の刻みで 1px 前後揺れる
  (字は画素に合わせて作った画像のため)。`.zoom` は普通の大きさで 1 枚の絵に描いてから絵を
  伸び縮みさせるので、どれだけゆっくりでも滑らかに動く (大きく寄ると少しぼやける)。
  `.rotate` と同じグループの仕組みで、`GroupDraw::zoom` / `GroupInstance::effect[2]` で渡す。
  作例の `hojoki` の頁の寄りをこれに替え、字の揺れを消した。

- **作例を 3 本足した (`sabitori-reel`)。** どれも画像の素材を使わず、要素の木と画素から作る。
  - `rust_logo` (9 秒) — 錆に覆われた「sabitori」から錆が斑に剥がれ、欠片が落ち、鋼の地に
    光が走るロゴ。鋼と錆の質感は雑音から作り、字の形と錆の斑をそれぞれマスクにする
    (斑のマスクは毎コマ閾値を上げて作り直す)。光はスクリーンで重ねる。
  - `hojoki` (22 秒) — 『方丈記』(1212 年、著作権切れ) の冒頭を縦書きで 1 字ずつ、墨が紙に
    にじむように書き、書名と落款で終わる。列は改行で縦に並べた 1 つの文字に `per_glyph`、
    にじみはぼかした写し、落款は掛けて重ねる。書体はヒラギノ明朝 (macOS)。
  - `app_tour` (30 秒) — 要素で組んだファイラを操作する紹介映像: 窓がピントを合わせて現れ、
    クリックで一覧が入れ替わり、選んだ画像をプレビューし、名前を 1 字ずつ打ち直し、列表示に
    切り替え、引き出し線の説明を描いて「Built with sabitori」で終わる。カーソルは `path()`、
    カメラは窓の `.scaled(..)` / `.tx(..)`。

## [0.42.0] - 2026-10-15

### Added

- **作例 `promo` (30 秒、LP 向け)** — 使い方の説明を兼ねた紹介映像。左でコードが 1 行ずつ打たれ、
  右でそのコードが描く物が動く: 場面を書く → `.per_glyph` / `.rotate` / `.blur` / `.mask` /
  `path().trim(..)` の行が光るたびにその動き → `cargo run` で MP4 に。ウェブに載せる前提で
  `crf` を 22 にし (30 秒で 6MB 弱)、再生前に見せる静止画 (`promo-poster.png`) も書く。
  色は「錆取り」に掛けて、暖かい黒の地に錆・真鍮・緑青。

- **`sabitori_reel::Video` — 動画素材を貼る。** `Video::open(path, 幅, 高さ, fps)` で開き、
  `video.element(t)` (または `frame(t)`) で動画の時刻 `t` 秒のコマを画像の要素にする。
  `ffmpeg` (書き出しと同じ、`SABITORI_REEL_FFMPEG` で差し替え可) に生の RGBA を流させ、
  reel が頭から順に描く間は続きを読むだけ。戻ったとき・大きく飛んだときはその時刻から
  開き直す。コマの間の時刻 (モーションブラーの標本) は同じコマを返す。画面の録画や実写を
  角丸の枠に入れたり、回したり、マスクしたりできる。
- **作例 `showreel` (10 秒)** — 上の道具を全部使う: 1 字ずつ集まってピントが合う題字、光だまりと
  粒子と加算で重ねた光の玉、線から描かれて塗られるチェックと回る点線の輪、傾いて入りワイプで
  現れる角丸の動画のカード、ぼけて消える締め、全体にモーションブラー。動画は引数で渡すか、
  無ければ `ffmpeg` の試験パターンを作って使う。作例の引数の読み方 (`examples/common/out.rs`)
  は、作例が自分で読む引数を素通しできるようにした。

- **`path()` — 自由な形のパス。** 直線・2 次 / 3 次ベジェ (`move_to` / `line_to` / `quad_to` /
  `cubic_to` / `close_path`) か SVG の `d` (`.svg_path(..)`、`M L H V C S Q T A Z` と相対形) で
  輪郭を書き、`.fill(..)` で塗り (非ゼロ、`.fill_even_odd()` で偶奇)、`.stroke(色, 太さ)` で
  線を引く。`.trim(start, end)` で線を全長の一部だけ引けば「描かれていく」アニメ、
  `.dash(on, off)` で点線。`.view_box(..)` を付けるとアイコンの座標系を箱いっぱいに
  引き伸ばす (縦横比は保つ)。線は今の線の描画器 (折れ線) で、塗りは三角形に割って
  (`lyon_tessellation`) 新しい `FillRenderer` で描き、不透明な塗りの縁には細い線を重ねて
  滑らかにする。作例の `chart` の面の塗りは、細い帯を並べていたのをやめ、グラデーションの
  板をパスでマスクする形にした。`sabitori-reel` も `path` を出す。
- **`sabitori_core::path`** (`PathCmd` / `PathKind` / `flatten` / `trim` / `dash` / `parse_svg`)、
  `RenderCommand::PathFill` (`PathFillDraw`)、`sabitori_gpu::FillRenderer` / `FillVertex`、
  `DrawRun::Fills`。

- **`.glyph_motion(Vec<GlyphMotion>)` / `.per_glyph(|i, n| ..)` — 文字を 1 字ずつ動かす。** 字ごとに
  ずらす (`dx` / `dy`)・回す・拡げる (字の真ん中が中心)・薄くする。字の番号は `chars()` の順
  (日本語でも 1 字は 1 字)。並びと折り返しは動かす前のまま (見た目だけ、当たり判定も元の
  位置)。跳ねる・散る・1 字ずつ現れる文字のアニメに。作例の `intro` の小見出しが、1 字ずつ
  回りながら落ちてくる。`sabitori-reel` も `GlyphMotion` を出す。
- **`TextRenderer::last_glyph_bytes()`** — 直前に組んだ文字の、グリフごとの本文のバイト範囲。

- **`.mask(element)` — マスクの不透明な所だけを見せる。** マスクはこの要素と同じ大きさの箱の中で、
  子とは別に組む (要素の大きさも子の並びも変えない。文字に付けても字の大きさのまま)。色は
  使わず不透明度だけを見るので、丸く切り抜く・文字の形に切り抜く・`gradient` で端を消す・
  伸びる箱でワイプして現す、に使える。マスクそのものは描かれず、押せない。作例の `intro` の
  副題が、端のぼけた帯で左から現れる。
- **`.blend(BlendMode)` — 中身ごと描いた絵の重ね方 (CSS の `mix-blend-mode`)。** `Normal` /
  `Add` (足す) / `Screen` / `Multiply` (掛ける)。色は線形の光で混ぜる。
- 上の 2 つも `.rotate(..)` と同じく中身を別の絵に描いてから貼る。`RenderCommand::PushMask`、
  `GroupDraw::blend`、`GroupRun::mask`、`Element::mask` (フィールド)、`BlendMode` を足した。
  `sabitori-reel` も `BlendMode` を出す。種類ごとにまとめて描く古い経路は、マスクの中身を
  描かずに飛ばす (グループは使わない)。

- **`.blur(px)` — 要素を中身ごとぼかす。** CSS の `filter: blur()` と同じく `px` は標準偏差
  (論理 px、解像度の倍率に関係なく同じ幅)。`.rotate(..)` と同じく中身を別の絵に描いてから、
  貼る前に縦横 2 回のパスでぼかす。前乗算のまま混ぜるので、透明な所との境目が黒ずまない。
  WebGL でも動くよう、計算シェーダではなく描画のパスで掛ける。作例の `intro` の題字が、
  ぼけた所からピントが合って入る。

- **`.rotate(radians)` — 要素を中身ごと回す。** CSS の `transform: rotate()` と同じく見た目だけで、
  レイアウトは動かない。中身 (背景・枠・子・文字・画像・切り抜き・goo) を先に窓と同じ
  大きさの別の絵に描いてから、中心まわりに回して貼る。入れ子にすれば角は足され、外の
  切り抜きは回した絵に掛かる。今までの `.rotation(..)` は箱か文字 1 つだけを回していた
  (子は回らず、箱は中心・文字は原点と軸も違う)。限り: 当たり判定は回らない、回す前に窓の
  外へ出ていた部分は出てこない、上の層や上掛けへ出る子孫は回らない。作例の `intro` の
  カードが、傾いた状態から起き上がって入る。
- **`sabitori_gpu::GroupRenderer` / `GroupInstance`、`RenderCommand::PushGroup` / `PopGroup`
  (`GroupDraw`)、`bridge::DrawRun::Group` (`GroupRun`)** — 上の仕組み。ぼかしやマスクも
  この上に載せる。

- **放射グラデーション (`.radial_gradient(inner, outer)` / `.radial_gradient_at(.., cx, cy)`)**
  — 中心 (箱に対する割合) から一番遠い角へ。箱の縦横比で楕円に伸ばさず、円のまま広がる。
  光だまりや周辺減光に。
- **フィルムの粒子 (`.grain(amount)` / `.grain_seed(seed)`)** — 塗りの上で、画素ごとに明るさを
  揺らす。揺らすのは目で見た明るさなので、暗い所も明るい所も同じくらいに見える。暗い
  グラデーションの縞も消える。reel では `grain_seed(ctx.frame)` で粒子が動く。作例の
  `chart` の背景で使っている。
- **`GradientKind` / `Grain`** — 上の 2 つを持つ `ElementStyle::gradient_kind` / `grain` と、
  `RectDraw` の同名のフィールド。

- **`Reel::motion_blur` (`MotionBlur`)** — 動く物にシャッターのぶれを付ける。1 コマを
  `samples` 回、シャッターが開いている間の時刻で描き、明るさを線形に戻して平均する。
  止まっている物は 1 画素も変わらない。`ctx.t()` から作った動き (`interpolate` /
  `spring` / `Seq` も含む) がぶれる。`ctx.frame` を直に読む動きはぶれない。
  作例の `intro` と `chart` で使っている。
- **`FrameCtx::sub`** — コマの間の時刻 (コマ単位の端数)。ブラーの標本を描く間だけ 0 以外に
  なり、`t()` と `progress()` はこれを含む。

- **`Reel::mono_family`** — reel で等幅の字 (`.mono()` / `cell_grid`) を選ぶ。指定しないと
  フォントの DB の既定の等幅で、macOS では Courier になる。

- **`sabitori-reel` に作例を 3 本足した。** どれもフレーム番号だけで決まる場面で、
  `-- 0 60 120` のようにフレーム番号を渡すとそのコマだけ PNG に書く。
  - `intro` — アプリ紹介の冒頭。画素から作った写真風の背景の上に、`color_spans` で
    1 字ずつ色を変えた題字、半透明のカード、`goo` の錠剤から垂れて育つ板が重なる。
    木の順に描くので、画像や文字の上の箱に `.layer` は要らない。
  - `terminal` — 端末の操作を録った動画。`cell_grid` 1 つで、1 字ずつ打たれるコマンド・
    色付きの出力・滑らかなスクロールを描き、最後に通知のカードが字の上に滑り込む。
  - `chart` — 左から引かれる折れ線 (`polyline`)、輪 (`arc`) と数え上がる数字、
    句の下を伸びる蛍光ペン、グラフに重なる吹き出し。

### Changed

- **`sabitori-reel` の作例の書き出し先を、一時フォルダからビルドの `target/reel/` に移した。**
  一時フォルダは Finder から辿りにくかった。`--out <dir>` で好きな所に変えられる。
  動画は `target/reel/<作例名>.mp4`、コマの PNG は `target/reel/<作例名>/` に出る。

### Changed（破壊的）

- **`ElementKind` に `Path`、`RenderCommand` に `PathFill`、`DrawRun` に `Fills`、`UiRenderers` に
  `fills` を足した。** 全部の腕を書いた `match` と、`UiRenderers` のリテラルは足す必要がある
  (`fills: None` ならパスの塗りだけ描かれない)。
- **`TextDraw` と `ElementStyle` に `glyph_motion` を足した。** `sabitori_text::rotate_glyphs` は
  グリフの角を上書きせず足す (1 字ずつ回した角の上に、文字ごとの角を重ねる。今までは
  どのグリフも 0 から回していたので結果は同じ)。
- **`Element` に `mask`、`ElementStyle` に `blend`、`GroupDraw` に `blend`、`GroupRun` に `mask`
  を足し、`GroupRenderer::draw` はマスクの描き先を取る。** `RenderCommand` に `PushMask` を
  足した (全部の腕を書いた `match` は足す必要がある)。
- **`RectTarget` に `scale_factor()` を、`GroupInstance` に `effect` を、`GroupDraw` に `blur` を
  足した。** `GroupRenderer::prepare` は倍率 (`scale`) を取る。
- **`UiRenderers` に `groups: Option<&mut GroupRenderer>` を足した。** `None` なら回さずに
  その場で描く。`RectTarget` に `target_size()` (描き先の物理 px) を足した。
- **`RenderCommand` に `PushGroup` / `PopGroup`、`DrawRun` に `Group` を足した。** 全部の腕を
  書いた `match` は足す必要がある。`ElementStyle` に `rotate` を足した。
- **`RectInstance` に `paint` と `grain` を足した (144 → 176 バイト)。** 構造体リテラルで
  書いている所は `paint: [0.0; 4], grain: [0.0; 4]` が要る。0 なら今まで通りの見た目。
- **`ElementStyle` / `RectDraw` に `gradient_kind` と `grain` を足した。** 全フィールドを
  書いたリテラルは `gradient_kind: GradientKind::None, grain: Grain::NONE` が要る。
- **`FrameCtx` に `sub` を、`Reel` に `motion_blur` を足した。** 構造体リテラルで全フィールドを
  書いている所は `sub: 0.0` / `..Reel::new(..)` が要る。
- **`spring` / `spring_with` がコマの間の時刻でも動く。** 今までは時刻を一番近いコマに丸めて
  いた。整数のコマの値は変わらない。
- **`Reel` に `mono_family` を足した。** 構造体リテラルで全フィールドを書いている所は
  `..Reel::new(..)` が要る。

### Removed

- **`sabitori-reel` の作例から、別の製品の紹介映像 4 本 (`demo` / `preview` / `video` /
  `enchu_opener`) と、他社のゲームに寄せた音ゲーの譜面 (`iidx`) を外した。** reel の
  使い方の見本は `bga` / `stage3d` と、上の Added の 3 本が持つ。
  README の reel の案内は、残った作例の一覧を指す。

### Fixed

- **`.gradient(a, b, 0.0)` (左 → 右) が単色で塗られていた。** 角度 0 を「グラデーション
  無し」の印に使っていたため。`.gradient(..)` は角度に関係なくグラデーションになる。
  フィールドを直に書く古い形 (`gradient_angle` だけ 0 以外) も今まで通り効く。
- **検索のハイライト (`.highlight(..)`) とリンクの下線 (`.link_ranges(..)`) が主窓でしか
  描かれていなかった。** 文字の下に敷く矩形を主窓の描画の中だけで作っていたので、画面外の
  描画 (`offscreen::render`)・reel・別窓・3D シーン・上掛けでは黙って消えていた。
  `bridge::OrderedFrame::extract` が敷くようにしたので、どの経路でも描かれる。選択の
  塗りとつまみは、選択の状態を持つ主窓が今まで通り重ねる。
- **reel のプレビュー窓 (`Reel::preview`) が `fonts` / `family` を使っていなかった。**
  書き出しと違う字で見えていた。`mono_family` と合わせて窓へ渡す。

## [0.41.1] - 2026-10-15

### Fixed

- **主窓が別窓に完全に覆われると、タスクの結果も別窓の描き直しも止まっていた。**
  主窓より大きな別窓 (Quick Look のような板) を前に浮かせると主窓は occluded に
  なり、描かなくなる (#79)。結果を当てるのも別窓を描き直すのも主窓の描画に
  乗っていたので一緒に止まり、板の中身が替わらず固まって見えた。主窓は描かない
  まま、描く理由があれば結果を当てて別窓だけ描き直す。

## [0.41.0] - 2026-10-15

### Changed

- **木の順に描く。** 今までは層ごとに「矩形 → 画像 → リング → 線 →
  文字」と種類でまとめて描いていたので、重なると**下の要素の文字や画像が、上の要素の地の
  上に出ていた** ([#126](https://github.com/Mutafika/sabitori/issues/126))。いまは書いた
  順に、同じ種類が続く所だけをまとめて 1 つのパスで描く。画像の上に地やボタンを置く、
  後から置いた箱で下の文字を隠す、が `.layer` 無しでそのまま効く。
  - 選択・ページ内検索のハイライト・本文中のリンクの下線は、**その文字のすぐ下**に敷く
    (後から置いた箱の上には出ない)。
  - `Element::layer` で上げた層の文字も、選択・検索・リンクの対象になった。
  - 3D シーン (`run_scene`)・画面外の描画 (`offscreen::render`)・別窓・reel も同じく
    木の順に描く。層を層 0 に寄せる (`flatten_layers`) 必要も無くなった。
  - 種類が入れ替わるたびに描く呼び出しが分かれるので、地と文字が交互に並ぶ画面では
    GPU への呼び出しが増える。
- **例 `tui_gallery` を今の書き方にそろえ、v0.13 より後の機能のデモを足した** (37 部品)。
  - 足したデモ: Text Selection (`ctx.text_selection()` / `on_selection_changed` と
    `HighlightSpec` のマーカー)、Goo (`goo` の首と `goo_gradient` / `goo_border` /
    `goo_shadow`)、Overlap (重なりは書いた順で決まり、先に書いた物だけ `.layer(1)` で上げる)、
    Drag & Drop (`draggable` / `droppable` / `on_drop` の 3 列のボードと、Finder から
    持ち込むファイルの `on_file_drop_at`)。Matrix Rain は `cell_grid` 1 要素に、
    Gradient Text は `color_spans` 1 要素にした。どれも TUI / Modern の両方の見た目で出る。
  - `on_click` の文字列の突き合わせを `.click(ctx, ..)` に移した (`DropdownState` の
    `handle_click` と、浮いたメニューを閉じる後始末だけが `on_click` に残る)。
  - 本文のスクロールをランタイムに任せた (`.scroll("stage")`)。自前の `on_scroll` と
    部品ごとの高さの見積り表を外した。
  - 壊れていた所: Context Menu の右クリックが別の項目の番号を見ていてメニューが
    開かなかった、スライダーの溝の位置を決め打ちしていてつまみが指からずれた、
    ドロップダウンがマウスの位置に出ていた (`DropdownState::menu` の `anchor_to` に)、
    モーダルの開くボタンと閉じるボタンが同じ id だった、Clock のカードが横に
    はみ出していた。
  - `cargo test` で回る Harness のテストを付けた (クリック・カードのドラッグ・
    ファイルのドロップ・フォーム・モーダル、全部品の id の重複とはみ出し)。
  - `TUI_GALLERY_ITEM` / `TUI_GALLERY_SKIN` で起動時の部品と見た目を決められる
    (`SABITORI_SCREENSHOT` で撮るため)。
- **例 `sabitori_home` の Widgets の欄に打てるようにした。** 見た目だけの `div` で、
  v0.4.0 で `on_input` の配線を外して以来、打っても何も入らなかった。`text_input` に
  置き換えた。背景の光の芯は v0.17.0 の不透明度の直しでくっきりした円に見えて
  いたので、以前の見た目に戻した。

### Added

- `sabitori_gpu::RectTarget` — 矩形と goo を「1 枚ぶん上げて、範囲で描く」描画先。
  `GpuRenderer` と `UiOverlayRenderer` が持つ。`bridge::OrderedFrame` はこれを通して描く。
- `GpuRenderer::render_scene_then_frame` — 3D シーンの上に、1 つのパスで UI を描く。

- **描画器を「上げる」と「範囲を描く」に分けた。** `TextRenderer::upload_glyphs` /
  `draw_glyphs`、`ImageRenderer::upload` / `draw`、`RingRenderer::upload` / `draw`、
  `LineRenderer::upload` / `draw`。`queue.write_buffer` は 1 回の提出につき最後の書き込み
  しか効かないので、今までの `render_*` は 1 回の提出で 1 度しか呼べず、層の中は種類ごとに
  まとめて描くしかなかった (下の要素の文字や画像が上の箱に透ける、#126)。1 枚ぶんを先に
  全部上げて範囲で描けば、種類をまたいで木の順に描ける。今までの `render_*` はこの 2 つを
  続けて呼ぶだけで、描き方は変わらない。

### Deprecated

- **種類ごとにまとめて描く古い経路。** `bridge::render_list_to_gpu` / `_with_hits` /
  `_with_rings` / `_layered`、`bridge::extract_image_batches`、`bridge::UiDrawLists`、
  `bridge::draw_ui_layer`、`GpuRenderer::render_layered` / `render_layers` /
  `render_scene_then_ui_layered` / `set_goo` / `set_goo_layers`。重なると下の要素の
  文字や画像が上の箱に透ける (#126)。自前の描画ループに組み込んでいる所は
  `bridge::OrderedFrame` (+ `RectTarget`) に移す。ランタイムの中はもう使っていない。
  `Element::layer` は残す (後ろに書いた兄弟より手前に出す用途がある)。

### Fixed

- **画面外の描画 (`offscreen::render`) と reel で goo が描かれていなかった。** 窓を持たない
  描画器 (`UiOverlayRenderer`) に goo の描画器が無かった。
- **別窓と reel で `.overlay()` が描かれていなかった。** どちらも層 0 しか描いていなかった。

## [0.40.0] - 2026-10-12

### Added

- **主窓を同じプロセスで増やせる (`DeclarativeApp::take_new_windows`)。** 返したアプリは
  それぞれ自分の主窓を持ち、入力 (キー・文字・IME・ドラッグ・メニュー・ホバー・スクロール)・
  描画・別窓・`Drop` まで、最初の窓と同じに扱われる。ファイラの「新しいウインドウ」のように、
  同じ画面をもう 1 枚開く用。今までは別のプロセスを起こすしかなく、Dock に窓の数だけアイコンが
  並び、窓をまたいで物を分け合えなかった。
  - アプリどうしはランタイムがつながない。窓をまたいで分け合う物 (設定・切り取った物など) は、
    アプリが `Rc` などで新しいアプリに持たせて渡す。
  - 新しい窓は、頼んだ窓から少しずらして出る (`position()` が `Some` ならそちら)。
  - OS から渡されたパス (`on_open_paths`) は、最後に焦点を持った窓のアプリへ届く。
  - テストは `Harness::take_new_windows` で、開いた窓をそれぞれ `Harness` として受け取る。
  - web は窓を増やせないので読まない。

### Changed

- **窓を閉じても、ほかの主窓が残っていればアプリは終わらない。** OS の閉じるボタン・
  `take_close_request`・別窓の閉じるボタンは、その主窓 (と別窓) だけを閉じる。最後の窓が
  閉じたときに終わるので、窓が 1 つのアプリは今までと同じ。

## [0.39.0] - 2026-10-12

### Added

- **別窓 (`ExtraWindow`) でもホバーと管理スクロールが効く。** 今までの別窓は見るだけで、
  押した所とホイールを `on_extra_input` で受け取れるだけだった (Quick Look のような板は
  スクロールを自前で書き、✕ は指が乗っても変わらない)。主窓と同じ判断を窓ごとの状態で
  回す:
  - ホバー — `view_for` の `ctx.hovered`、`.hover()` / `.active()` の見た目、`.cursor()`。
    窓の外へ出たら外れる。
  - 管理スクロール — `.scroll(id)` をホイールで動かす (ばね、トラックパッドの 1 ジェスチャの
    間は届け先を固定、Shift + 刻みホイールは横)。`.scrollbar_grab()` の帯も掴める。
    位置は `ctx.scroll_states` に入る。id は窓ごとで、主窓のものとは別。
  - `ctx` の `mouse_x` / `mouse_y` / `shift_held` / `cmd_held`。
  - macOS: 焦点を取らない別窓 (`active: false`) にも指の動きが届く。AppKit は `mouseMoved:` を
    キーの窓にだけ送るので、窓の view に `NSTrackingActiveAlways` の tracking area を貼る。

  `.scroll(id)` の枠が受けたホイールは `ExtraInput::Wheel` に来ない (主窓の `on_scroll_xy`
  と同じ)。別窓にまだ無いもの: hover のばね (`transition`)、tooltip、ドラッグ、文字の選択。

- **sabitori-markdown: GFM の表を表として描く。** 見出しの行 (太字・地の色)、行の間の罫線、
  外枠。列は中身を 1 行に並べた幅まで広がり、入りきらなければ幅を分け合ってセルの中で
  折り返す。表も中身の幅で、横いっぱいには伸ばさない。区切り行の `:-:` / `--:` で、列ごとに
  中央・右へ揃える。見出しより短い行は空のセルで埋める。

### Fixed

- **sabitori-markdown: 表のセルの文字が、区切り無しで次の段落の頭に付いていた。** 表を
  平たい文字のまま流していたため (`| a | b |` の表と次の段落 `after` が `ab12after` の
  1 段落になる)。流れ込む先の無い文書の最後の表は、丸ごと消えていた。

## [0.38.0] - 2026-10-12

### Changed（破壊的）

- **`Element` と `HitRegion` に `right_click_through` を足した。** 構造体リテラルで組んでいる
  所はフィールドが要る (どちらもふつうはビルダーとランタイムが組む)。

### Added

- **`Element::right_click_through()` — 右クリックを下の要素へ通す。** コンテキストメニューの
  幕のための印で、`ContextMenuState` の幕には付けてある。通すのは右クリックだけで、左クリック
  とホバーは今までどおり幕が受ける (外を押したら閉じる、幕の下には触らせない)。印は付けた
  要素の領域だけで、子には移らない (メニューの項目の上の右クリックは項目に当たる)。

### Fixed

- **コンテキストメニューを開いたまま別の物を右クリックすると、幕に当たっていた。**
  `on_right_click` に届くのは `ctx-backdrop` で、右クリックした物ではなかった。ファイラ
  なら、右クリックしたファイルが選ばれないまま空白のメニューが出る。いまは幕を
  飛ばして下の物に届くので、OS のメニューと同じくその場で開き直せる。宛先の決め方は
  declarative と scene_app で 1 本 (`runtime_shared::right_click_target`)。

## [0.37.0] - 2026-10-11

### Changed（破壊的）

- **`HitRegion` に `layer`、`BuildResult` に `layer_lists` を足した** (`Element::layer` 用)。
  構造体リテラルで組んでいる所はフィールドが要る。どちらもランタイムが組む物で、
  外で組む用途は想定していない。

### Added

- **`Element::layer(n)` — 描く層を増やす。** 1 つの層の中は「矩形 → 画像 → … → 文字」の順に
  まとめて描くので、重なると**下の要素の文字が上の要素の地の上に出ていた**。層を上げた要素
  (と子孫) は層 0 (`render_list`) を描き終えてから、上掛け (`overlay`) より前に描く。
  `.overlay()` と違って位置は変えず、祖先の切り抜き (`overflow: hidden`) はその層にも効く。
  押す判定も手前の層が先。層ごとに GPU に 1 回出すので、必要なときだけ分けること。
  層 1 以上の文字は、まだ選択・ページ内検索のハイライト・本文中のリンク・読み上げの
  対象にならない。
- `BuildResult::layer_lists` (層 1 以上の描画リスト)、`BuildResult::all_commands()`
  (全部の層の命令を描く順に)、`BuildResult::flatten_layers()` (層 1 以上を層 0 に寄せる)。
- `GpuRenderer::render_layers` — 層を下から順に描く (層ごとに 1 回出す)。goo は
  `GpuRenderer::set_goo_layers` で層ごとに渡す。
- `HitRegion::layer`。

### Fixed

- **外付けの上掛けの木 (`DeclarativeApp::overlay_view`) の中に書いた `.overlay()` が描かれていなかった。**
  外付けの木を上掛けに積むとき、その木の `render_list` だけを取り込んでいた。

### Changed

- 3D シーン (`run_scene`)・画面外の描画・別窓・reel は N 層を描かないので、層 1 以上は
  層 0 に寄せて描く (中身は消えず、重なりの順だけが従来どおり)。

## [0.36.0] - 2026-10-09

### Added

- **外から持ち込まれたファイルのドラッグが drop zone に乗る。** Finder など他の
  アプリからファイルを持ってくると、窓の中の `.draggable()` と同じく `ctx.drag` に
  `sabitori::FILE_DRAG` として出て、`over_drop_zone` がカーソルの下の `.droppable()` を指す
  (入れ先を光らせる書き方がそのまま効く)。落とすと新しい
  `DeclarativeApp::on_file_drop_at(paths, target_id)` に、落とした所の drop zone と
  一緒に届く (既定は `on_file_drop` へ渡す)。winit はドラッグ中にカーソルの位置を
  送らないので、位置は macOS だけ OS に聞いて取る (他の OS では drop zone は `None`)。
- `Harness::hover_files` / `move_file_hover` / `drop_files` / `cancel_file_hover` —
  外からのファイルのドラッグをテストで流す口。

### Fixed

- **外から複数のファイルを落とすと、`on_file_drop` が 1 ファイルずつ呼ばれていた。**
  winit が `DroppedFile` を 1 件ずつ送るのをそのまま渡していたので、受けた所で
  操作を始めるアプリは 2 件目からを取りこぼしていた。いまは 1 回の
  ドロップ分を溜め、周回の終わりにまとめて 1 回で渡す。

## [0.35.0] - 2026-10-09

### Added

- **`macos_drag::start_file_drag_movable`** — 写すか移すかを受け側に任せる OS の
  ファイルドラッグ (ファイラ向け)。`start_file_drag` は受け側に写すことしか許さない
  ので、Finder に落とすと同じボリュームでも写っていた。こちらは移すことも許すので、
  Finder は自分の窓どうしと同じく決める (同じボリュームなら移し、違えば写す。⌥ で写す、
  ⌘ で移す)。`start_file_drag` / `start_file_drag_with_preview` はこれまで通り写すだけ。

### Fixed

- **主窓の題が、窓を作った時の `title()` のまま変わらなかった。** 題は窓を作る時に
  しか渡していなかったので、開いている物の名前を題に出すアプリで、ミッション
  コントロールや Dock の窓一覧が起動時の題のままだった。いまは `title()` が変われば
  付け直す (ランタイムが毎周回比べる。アプリ側の変更は不要)。

## [0.34.2] - 2026-10-08

### Fixed

- **v0.34.1 が macOS でビルドできなかった。** `mod macos_open;` と
  `DeclarativeApp::on_open_paths` の呼び出しだけが入り、`macos_open.rs` 本体が
  抜けていた。本体を足した: Finder の「このアプリで開く」・`open -a` / `open -b`・
  Dock へのドロップで渡されたファイル・フォルダが `on_open_paths` に届く
  (`.app` として起動されたときだけ。受け付ける種類は Info.plist の
  `CFBundleDocumentTypes` で宣言する)。winit 0.30 の delegate に
  `application:openURLs:` を実行時に足しているので、起動のきっかけになった分も
  取りこぼさない。
- **`on_reveal_paths` を外した。** v0.34.1 で一緒に入ったが、どのプラットフォーム
  でも呼ばれることが無かった (他のアプリの「Finder に表示」は、`NSFileViewer` を
  向けても macOS 26 ではパスが届かなかった)。上書きしていた所はその実装を消す。

## [0.34.1] - 2026-10-08

### Fixed

- **変換の途中で入力ソースが変わると、変換中の文字が浮いたまま残っていた**
  ([#124](https://github.com/Mutafika/sabitori/issues/124))。別アプリで英数に
  切り替えて戻ると、winit は確定も取り消しも送らず `Ime::Disabled` だけを送る。
  `run_declarative` と `run_scene` はこれを捨てていたので、アプリにも管理下の
  `TextInputState` にも「変換が終わった」が届かなかった。いまは 3 ランタイムとも
  空の `ImePreedit` として届ける (アプリ側の変更は不要)。winit の IME イベントの
  変換は `keymap::input_from_ime` の 1 箇所に寄せた。

## [0.34.0] - 2026-10-08

### Changed（破壊的）

- **`Key` に数字と記号のキーを足した** (`Digit0`〜`Digit9`、`Period` / `Comma` /
  `Slash` / `Minus` / `Equal` / `BracketLeft` / `BracketRight`)。網羅 `match` は
  腕が要る。今まで `Key::Other` で届いていた数字・記号のキーは、これらで届く。
- **`ExtraWindow` に `active` と `on_top` を足した。** 構造体リテラルで全フィールドを
  書いている所は `..Default::default()` が要る (既定は今まで通り `true` / `false`)。

### Added

- **⌘ + 数字・記号のショートカットが届く** (⌘1 / ⌘[ / ⇧⌘. など)。⌘ 押下中の字は
  `CharInput` に出ないので、今までは届く道が無かった (Harness は `CharInput` を直に
  流せるので、テストは通るのに実機では効かなかった)。⇧ で字が変わっても (`>` / `{`)
  同じキーで、字で決まらないとき (⇧1 の `!`、US 以外の配列) は物理キーで補う
  (`keymap::key_from_event`。3 ランタイムと web とも)。
- **別窓 (`extra_windows`) に入力を通す。** キー (と IME・修飾キー) は主窓と同じ道に
  流れ、別窓を押して焦点が移っても主窓のショートカットが効く。ホイールとクリックは
  `DeclarativeApp::on_extra_input(key, ExtraInput)` で届く (クリックには一番手前の
  `.id()` を添える)。`.window_drag()` の所を押せば別窓も掴んで動かせる。
  `ExtraWindow::active = false` で出しても焦点を奪わず、`on_top = true` でほかの窓の
  前に浮かせる (Quick Look のような板)。
- `Tasks::spawn_blocking(work, on_done)` — 止まる処理 (ファイルの読み、OS の API の
  返事待ち) を tokio の blocking 用スレッドで走らせる。`spawn` の `async` の中で
  止めると作業スレッド (2 本) を握ったままになり、画像の読み込みやほかのタスクが
  止まる。wasm では `spawn_local` でそのまま走る。
- `Tasks::is_idle()`。

### Fixed

- **入力の無い間に終わった `Tasks` の結果が、次に画面を触るまで当たらなかった。**
  結果を当てるのは描くフレームの中なのに、「結果が届いている」を描く理由に数えて
  いなかった (`images_arrived` #114 と同じ形)。一覧の読み込みや監視からの読み直しが、
  マウスを動かすまで画面に出なかった。
- **modal の幕の後ろのコンテナがホイールで動いていた。** クリックは幕が受けるのに、
  ホイールの届け先は層を見ずにカーソル下のコンテナを探していた。手前の層の押せる物が
  覆っている所では、手前の層の中のコンテナにだけ渡す (押せない toast などは覆いに
  数えない)。
- **格子 (`cell_grid`) で、セルより広い字形が隣の字に重なっていた。** 端末は `⌘` を
  1 セルの字と数えるが、HackGen などは全角幅の字形を持つ。字送りがセル (全角の
  セルなら 2 セル) を 0.5px より超える字は、横に縮めて収める (WezTerm と同じ)。
- **`Harness::run_until_idle` が、結果を当てた処理の投げた次のタスクを待たずに
  戻ることがあった。** 結果は「届いた (`pending` が減る)」と「当たった (次の
  フレームの drain)」の間に居られるので、`pending() == 0` だけを見て止まると、
  当てていない結果を 1 つ取り残す。その結果が新しいタスクを投げるもの
  (ファイル操作の Job が終わったら一覧を読み直す、など) だと、待ったつもりで
  何も待てておらず、テストが古い一覧を見ていた (利用側のファイラで発覚)。
  `Tasks::is_idle()` (走っているものも当てていない結果も無い) を足し、
  それを見て止まるようにした。回帰テストは `tests/tasks_chain.rs`。

## [0.33.0] - 2026-10-06

### Added

- **goo にパネルと同じ面の質感を付けられる。** `goo_gradient(top, bottom)` で体
  (形 `b`) の上から下へのグラデーション (首は `top`)、`goo_border(w, color)` で
  合成した輪郭の内側に縁、`goo_shadow(BoxShadow)` で合成した形の影 (`spread` は
  無視)。3 つとも smooth union と同じ距離から描くので、矩形の border / shadow と
  違い首やつぶれた形に沿う。goo をポップアップの背景そのものにしても、通常の
  パネルと見た目がそろう。

### Changed（破壊的）

- **`ElementKind::Goo` が `Box<GooKind>` を持つ。** `GooKind` に面の質感の
  フィールド (`color_end` / `border_width` / `border_color` / `shadow`) が増え、
  そのままでは `Element` が 320B の上限 (wasm のスタック、#56) を超えるため。
  `GooKind` を自前で組み立てている所と、`ElementKind::Goo` を match している所が
  影響を受ける。`goo()` と `goo_*` のビルダーを使っているだけなら変更は要らない。
- **`GooDraw` / `GooInstance` にフィールドが増えた** (`GooInstance` は 80B → 144B)。
  `GooDraw::bounds` は影の届く範囲を含む。

## [0.32.0] - 2026-10-06

### Added

- **`goo(a, b)` — 角丸矩形 2 つを SDF の smooth union で 1 つの形として塗る。**
  隙間が `goo_smooth(k)` の半分を切るとねっとりした「首」でつながり、重なると
  `k` 程度のフィレットで溶け合う。形は要素の箱の原点からの相対 (polyline と同じ)
  で、箱は 0×0 のままでよい。ポップアップがピルから垂れて出るモーフ用。
  `cargo run --example goo` で単体の挙動を見られる。
- **goo は木の順で矩形の間に描かれる。** ring / line のように「その層の矩形を全部
  描いた後」ではなく、矩形の描画を goo の位置で分けて間に挟む。背景として置いた
  goo に、後ろの兄弟の矩形 (ポップアップの行など) がちゃんと乗る。
  `GpuRenderer::set_goo` で次の描画呼び出しに渡す (declarative / scene_app は配線済み)。
  `offscreen::render` と `UiOverlayRenderer` (外部 wgpu への埋め込み) はまだ goo を描かない。

## [0.31.0] - 2026-10-05

### Added

- **`Titlebar::Custom` — 中身と一体のタイトルバーで、信号ボタンも消す。** 窓の操作
  ボタン (最小化・拡大・閉じる) はアプリが帯に自分で描く (Windows のように右端へ等)。
  `ctx.window_controls` は常に `None`。フルスクリーン中だけは信号ボタンを戻し、
  OS の帯から抜けられるようにする。効くのは macOS の主窓だけ。
- **`DeclarativeApp::take_close_request`** — `true` を返すと、OS の閉じるボタンと
  同じく主窓を閉じてアプリを終える (アプリの `Drop` も走る)。帯に描いた閉じるボタン用。

## [0.30.0] - 2026-10-05

### Added

- **`sabitori-reel` — `Element` のツリーから動画を作る別のクレート。** 場面は
  「フレーム番号 → `Element`」の関数で、窓を開かずに 1 コマずつ描いて PNG の連番か
  MP4 (`ffmpeg`) に書き出す。Remotion の考え方を sabitori の宣言的な UI に移した物。
  - 動きの道具: `interpolate` / `interpolate_eased` / `spring` / `Seq` (場面の区間)。
    どれも時刻だけで値が決まるので、巻き戻しても同じ絵になる
  - `Reel::fonts` / `Reel::family`: 書体を渡して、ふつうの文字をその書体で組む
  - `Reel::scale`: 組み方は論理 px のまま、2 倍なら 1920×1080 → 3840×2160 で描く
    (文字はその大きさで描くので、拡大でぼやけない)
  - `Reel::crf`: MP4 の画質 (既定 18)
  - `Reel::preview`: コマを前後に動かして見られるプレビュー窓
  - `three-d` (任意): seimei で描く 3D の舞台を UI の下に敷く
  ```rust
  let mut reel = Reel::new(1920, 1080, 60, 60 * 30);
  reel.scale = 2.0;
  reel.render_mp4(&|ctx: FrameCtx| div().w(Px(ctx.width)).h(Px(ctx.height))
      .child(text("Hello").opacity(interpolate(ctx.t(), [0.0, 0.5], [0.0, 1.0]))),
      Path::new("hello.mp4"))?;
  ```

### Fixed

- **開始色が透明なグラデーションが、丸ごと描かれない。** `.gradient(透明, 黒, ..)` の
  ような「上が透明・下が不透明」のスクリム (写真や動画の上の文字の下に敷く定番) が
  消えていた。描くかどうかを塗りの色 (= グラデーションの開始色) の透明さだけで決めて
  いたため、終わりの不透明な側ごと捨てていた。グラデーションの終わりの色も見るように
  した。

## [0.29.1] - 2026-10-04

### Fixed

- **文字を測る物があるとき、`button()` の padding が 2 回数えられていた**
  ([#112](https://github.com/Mutafika/sabitori/issues/112))。14px の
  `button("カード追加")` が 36px (1 行 20 + 上下 8) ではなく 52px、横並びの
  `button("JSON")` が左右 32px ずつ太っていた。ボタンの measure が「ラベル + padding」
  を返し、taffy がその外にノードの padding をもう一度足していたため (taffy の葉は
  measure の戻り値を content-box として扱う。0.7.7 でも 0.14.0 でも同じで、Taffy を
  上げる前からあった)。measure はラベルの大きさだけを返すようにした。折り返す幅から
  padding を 2 回引いていたのも同じ原因で、直っている。測る物が無いとき (最小の大きさの
  見積もり) は元から 1 回で、変わらない。
- **中身より大きいボタンで、ラベルが左上に寄る** (#112)。`.w_full()`・`.h(..)`・
  stretch で広がったボタンは、ラベルを padding の内側の左上に描いていた。横は行を
  中央揃えに (`.text_align(TextAlign::End)` など既定以外を書いていればそれに従う)、縦は余りを上下に等分する。
  中身どおりの大きさのボタンは今までと同じ位置。

## [0.29.0] - 2026-10-04

### Added

- **`DeclarativeApp::titlebar` と `Titlebar::Unified` — タイトルバーを中身と一体にする
  (Warp・Safari の形)** ([#117](https://github.com/Mutafika/sabitori/issues/117))。
  macOS で、タイトルの文字を消し、中身を窓の上端から描く。信号ボタン (閉じる・最小化・
  拡大) は中身の上に重なり、アプリが決めた高さの帯の縦の真ん中に来る。帯の部品は
  `ctx.window_controls` (信号ボタンの場所) の右から並べる。フルスクリーン中は信号
  ボタンが OS の帯へ移るので `None` になる。効くのは macOS の主窓だけで、他の OS・
  `ExtraWindow` は標準のタイトルバーのまま。
  ```rust
  fn titlebar(&self) -> Titlebar { Titlebar::Unified { height: 38.0 } }

  fn view(&self, ctx: &ViewContext) -> Element {
      let lead = ctx.window_controls.map_or(12.0, |r| r.origin.x + r.size.width + 12.0);
      let bar = div().window_drag().h(Px(38.0)).flex_row().pl(Px(lead)).children(tabs);
      div().flex_col().children([bar, body])
  }
  ```
- **`.window_drag()` — 窓のつかみどころ** (#117)。押してドラッグすると窓が動き、
  ダブルクリックで拡大する (macOS はシステム設定の「ウインドウのタイトルバーをダブル
  クリックで」に従う)。中の押せる物 (タブ等) を押したときはそちらが勝ち、窓が動くのは
  空いた所を押したときだけ。押下はアプリにも要素にも渡さない (OS のタイトルバーと同じ。
  ドラッグ中は OS が離しまで引き取るので、渡すと押下だけ届いて離しが来ない)。
  `Titlebar::Unified` や `decorations()` を `false` にした窓の帯に付ける。
- **`Harness::take_window_gesture`** — `.window_drag()` を押して頼まれた窓の操作
  (`WindowGesture::Drag` / `DoubleClick`) をテストで読む。
- 例 `unified_titlebar` (`cargo run -p sabitori --example unified_titlebar`)。

## [0.28.0] - 2026-10-02

### Added

- **`font_assets()` と `font_asset!` — フォントを宣言だけで読み込む。** native は
  ビルド時に埋め込み、wasm は起動時に fetch して届いた順に足す (宣言順は保つ)。
  大きな日本語フォントを wasm に焼き込まずに済み、wasm の大きさとフォントの重さを
  切り離せる。届くまでの数フレームは組み込みか `fonts()` の face で描く。
  ```rust
  fn font_assets(&self) -> Vec<sabitori::fonts::FontAsset> {
      vec![sabitori::font_asset!("assets/fonts/NotoSansJP-Regular.otf")]
  }
  ```
- **組み込みの HackGen (10.2MB) が使われないまま wasm に載っていたら警告する。**
  `font_assets()` を宣言している、または `fonts()` だけで日本語が組めるのに
  `builtin-font-jp` が有効なとき、ブラウザのコンソールに外し方を出す。既定は変えない。

### Fixed

- **macOS で入力ソースを切り替えた直後の 1 打が、まれに前のモードのまま処理される。**
  Ctrl+Space 等で日本語 ⇄ 英字を切り替えると、表示は A/あ に変わるのに、直後の 1 打が
  15〜25% の確率で切替前のモードで IME に渡っていた (「あ」のはずが a、またはその逆)。
  入力ソースの値は正しく、IME のセッションへの反映だけが取りこぼされる (winit の view)。
  入力ソースが変わっていたら、次の打鍵が届く直前に入力コンテキストを張り直すようにした。
  切替の瞬間に張り直さないのは、入力モードの表示が出なくなることがあるため。

## [0.27.0] - 2026-10-02

### Added

- **`ctx.image_url_max(url, 論理px)` — 読み込むときに縮める**
  ([#114](https://github.com/Mutafika/sabitori/issues/114))。長い辺が
  `論理px × dpr` を超える画像は読んだ直後に縮め、縮めた方だけを持つ。4032×3024 の
  写真 (RGBA で 48MB) を 400px のサムネイルにすれば 0.5MB 弱。キャッシュとテクスチャの
  鍵は (URL, 大きさ) なので、一覧の `image_url_max(url, 200.0)` と拡大表示の
  `image_url(url)` を同じ URL で並べてよい。生データ版の `image_data_max` も。
  - `ViewContext::scale_factor` (論理 px 1 つが物理 px いくつか) を足した。
  - `sabitori_net::decode::decode_image_max(bytes, Some(px))` で、自前の読み込みからも縮められる。
  - `ImageCtx::request` は URL の代わりに `ImageRequest { url, max_px }` を受ける
    (ランタイムを自作していて `ImageCtx` を組んでいる場合だけ影響する)。

### Changed

- **web では画像の読み込みをブラウザに任せる** (#114)。`createImageBitmap` は読み込みと
  縮小を画面のスレッドの外でやる。以前は wasm の中で同期に読んでいたので、4032×3024 の
  JPEG 1 枚で 150ms ほど画面が止まっていた (release、Chrome)。いまの止まりは縮めた後の
  画素を取り出す分だけ。ブラウザで読めないとき (古いブラウザで `OffscreenCanvas` が
  無い等) は今までどおり wasm の中で読む。
- **写真の向きの印 (EXIF Orientation) に従う** (#114)。スマホの写真は横長で撮って
  「縦に回して見せる」印を付けていることが多く、ブラウザはこれに従う。native も従う
  ようにした — 揃えないと web と native で写真の向きが変わる。

### Fixed

- **`image_url` の画像が、読み終わっても次に画面を触るまで出ない** (#114 の確認で
  見つけた)。既定の `lazy_render` では、描く理由が無いと描かない。届いた画像をキャッシュへ
  入れるのは描くフレームの中なので、読み終わっただけでは誰も描かなかった。届いた画像を
  描く理由に数えるようにした (web は届いた時点で 1 フレーム起こす)。

## [0.26.0] - 2026-09-28

### Changed

- **押せる要素の中の文字を押すと、クリックは離すまで待つ**
  ([#111](https://github.com/Mutafika/sabitori/issues/111))。動かさずに (4px 以内で)
  離せばクリック、ドラッグすれば文字の選択。以前は押した瞬間に鳴ったので、一覧の行
  (押すと詳細へ移る) の文字を選ぼうとした途端に移ってしまい、選べなかった
  (ブラウザのリンクの行と同じ動きになった)。
  - 押した瞬間に鳴るもの (今までどおり): ボタンの文字・余白・つかんで動かせる要素・
    本文中のリンク・手前の木 (menu・modal) の中・`.no_select()` の中。
  - 押した瞬間に反応させたい部品 (窓の見出しをつかむ等) は `.no_select()` を付ける。
    組み込みの部品 (メニュー・選択肢・日付・時刻・表の見出し・木・ナビ・色) は付けた。
- **選んだ文字を写すとき、同じ行の離れた要素の間はタブ** (#111)。表計算に貼ると列に
  分かれる。以前は空白の連なり (`会員番号                    C00001000`)。字 1 つぶん
  の隙間は空白 1 つ、詰まっている要素の間は何も入れない。

### Fixed

- **web で画面の文字を選んで ⌘C / Ctrl+C してもコピーされない** (#111)。焦点が
  canvas にあると、⌘C を受ける隠し textarea に打鍵が届かず、canvas に届いた打鍵は
  winit が既定動作を止めるのでブラウザの `copy` も起きなかった。窓の捕獲段階で拾い、
  textarea 経由で写してから焦点を canvas へ返す。テキスト欄の中の ⌘C・ページに
  置かれた別の入力欄・⌘⇧C (要素を調べる) には触らない。何も選んでいなければ
  クリップボードは変えない。

## [0.25.0] - 2026-09-27

### Added

- **`Harness::drawn_text(needle)`** — 描かれる文字列 (行数の上限で切ったなら「…」を
  付けた後の形) ([#110](https://github.com/Mutafika/sabitori/issues/110))。
  「どこで切れたか」を回帰テストで止められる。切り方は画面と同じ関数を通る。
  `Harness::with_real_text` のときだけ意味がある (スタブは切らずに返す)。
  同じものを `TextShaper::clamped_text` でも出せる。

### Fixed

- **自動の「…」が語の切れ目で切るので、長い塊を含む文字が先頭数文字で「…」になる**
  (#110)。`sabun-gacha-4222703072-07_7-2` が 180px の列で `sabun-…` になっていた。
  (n+1) 行目の頭 = 語の切れ目から後ろへ削るだけで、行幅を超える塊は塊ごと次の行へ
  送られていた (試す文字列も語の単位で折り返して数えていたので、前へ詰め直せなかった)。
  最初の n-1 行は折り返したまま、**最後の行だけ字の単位で**、「…」を足して行幅に
  収まる最長の前置きを探す (CSS の `text-overflow: ellipsis` と同じ)。

## [0.24.0] - 2026-09-27

### Added

- **選ばれている文字の範囲をアプリが読める**
  ([#107](https://github.com/Mutafika/sabitori/issues/107))。選んだ語句にマーカー・
  メモを文字単位で付けられる。
  - `ctx.text_selection() -> Option<&SelectedText>` — 文字要素ごとの
    `SelectedPiece { owner, content, range, rect }`。`owner` は id の付いた
    いちばん近い祖先の id (段落に id を付けておけば、そこへ戻せる)、`range` は全文の
    中のバイト範囲、`rect` は画面上の外接矩形 (自前のメニューを出す位置)。
    `text` は ⌘C で写るのと同じ文字列。
  - `DeclarativeApp::on_selection_changed(Option<&SelectedText>)` — 変わったときだけ
    届く。ボタンの `on_click` は選択が消える前に呼ばれる。
  - `DeclarativeApp::take_clear_text_selection() -> bool` — アプリから選択を消す。
  - 描く側は足していない。付けたマーカーは既存の `HighlightSpec` で描ける。
  - `TextDraw::owner` (id の付いた祖先) が増えた。`TextDraw` を自分で組み立てている
    所は `owner: None` を足す。
- **タッチで文字を選べる** ([#108](https://github.com/Mutafika/sabitori/issues/108))。
  iOS (と web のタッチ) で、⌘C 相当のコピーもマーカーも使えなかった。iOS の標準に倣う:
  - **長押し (0.5 秒) で語をつかむ**。語は漢字・ひらがな・カタカナ・英数の続きで区切る
    (「損害賠償の責任」の「賠」を長押しすると「損害賠償」)。そのまま指を動かすと伸びる。
    動かした指 (`TOUCH_SLOP` を越えた指) はこれまでどおりスクロール。
  - **両端のつまみ**で広げる・縮める (指で作った選択にだけ出る)。
  - **選択の外をタップすると解除**。押した先の `on_click` が先に届くので、選択の近くに
    置いた自前のメニュー (「マーカー」など) は範囲を読める。
  - メニューは持たない。`on_selection_changed` と `SelectedText::bounds()` で、
    アプリが選択の近くに出す (#107)。

## [0.23.0] - 2026-09-27

### Added

- **`Element::hidden()` / `Element::shown()`** — `display: none`
  ([#106](https://github.com/Mutafika/sabitori/issues/106))。描かず、押せず、場所も
  取らない (中身ごと)。`.at(..)` と組んで幅で出し分ける (Tailwind の
  `hidden md:block` / `md:hidden`): `.at(SizeClass::Compact, |e| e.hidden())`、
  `.hidden().at_least(SizeClass::Medium, |e| e.shown())`。`flex` / `grid` の並べ方は
  隠しても覚えている。
- **`nav_frame` の見出し・足元** — `nav_frame_with(.., NavSlots)`
  ([#105](https://github.com/Mutafika/sabitori/issues/105))。アプリ名・ログイン中の人・
  ログアウトを一覧の上下に置ける。一覧だけがスクロールし、見出しと足元は動かない。
  サイドバーと引き出しは `header` / `footer` を、細い列は `rail_header` /
  `rail_footer` を出す (細い列の側を渡さなければ何も出さない)。
- **`NavItem::icon_view(|color, size| ..)`** — アイコンを要素で描く (図形の線画や画像)。
  書体に依らずに出せる。色は選ばれているかどうかで変わる。
- **`NavFrameStyle::sidebar_icons`** — `false` ならサイドバー・引き出しではアイコンを
  出さない。

### Changed

- **横並びの文字は、幅が足りなければ縮んで 1 行の「…」になる**
  ([#109](https://github.com/Mutafika/sabitori/issues/109))。これまでは文字の最小幅が
  「1 行に並べた幅」のままで縮まず、隣の固定幅の部品 (鍵・× のボタン) を行の外へ
  押し出していた (押し出された × は隣の下に隠れて押せない)。flex の row (`div()` の
  既定も row) の中で、幅・最小幅・行数のどれも書いていない `text()` が対象。
  変わるのは**今まで行からはみ出していた所だけ**で、収まっていた文字はそのまま。
  改行 (`\n`) を含む文字は対象外 (2 行目から先が消えるので)。
  - `sabitori-markdown` の見出し・引用・箇条書き・コードブロックは、これに当たらない
    よう折り返す形に直した (以前は長い文が右へはみ出していた)。
  - 折り返して全部読ませたい文 (エラーの文など) は `.min_w(Px(0.0))`、行数を決めて
    折り返すなら `.max_lines(n)` (横並びの中でも縮むようになった)。
  - 文字数で切る目分量 (`truncate(名前, 14)`) は要らない。字の幅で切る。
- **ボタンの文字は既定で 1 行** (#109)。幅を指定したボタンの文字が折り返して下の
  行に重なっていた。入らなければ「…」。折り返すなら `.max_lines(n)`。
- **`nav_frame` のサイドバー・引き出しで、アイコンを指定しない項目に名前の先頭の字を
  出さない** (#105)。「配 配車表」「顧 顧客」と同じ字が並ぶだけだった。アイコンの欄は
  どれかの項目にアイコンがある時だけ取る。細い列は字が無いと見分けられないので、
  これまでどおり先頭の字を出す。

### Fixed

- **はみ出しの検出が丸めの 1px を拾う**
  ([#104](https://github.com/Mutafika/sabitori/issues/104))。taffy は位置を親からの
  相対のまま丸め、幅を累計の右端の差で出すので、丸めた位置を足し上げると小数幅の
  `fr` の列で右に寄せた子が親より 1px 出て見えていた。丸める前の値で比べる
  (`LayoutOverflow::rect` / `parent` も丸める前の値になる)。

## [0.22.1] - 2026-09-25

### Fixed

- **`cell_grid` の字がにじむ**
  ([#103](https://github.com/Mutafika/sabitori/issues/103))。字形を
  `col * cell_w` の端数のある位置にそのまま置いていたので、アトラスが線形補間で
  読まれ、字が太ってにじんでいた (CJK で特に目立つ)。最後の画面上の位置を物理画素に
  丸める。丸めは字ごとで積み重ならないので、行末でも格子からずれない。

## [0.22.0] - 2026-09-25

### Added

- **親からはみ出した子を知らせる**
  ([#95](https://github.com/Mutafika/sabitori/issues/95))。窓を縮めたときの崩れ
  (横一列の子が縮まずに重なる、列が切れる) は、描画もレイアウトも正常に終わるので
  何も出なかった。レイアウトの後、子の箱が親の箱 (padding を含む) を越えた所を拾う。
  - **`Harness::overflows()`** — 直近のフレームのはみ出し。幅を変えて空であることを
    見れば、「この幅で崩れない」を全画面の回帰テストにできる。文字のはみ出しまで
    見るなら `Harness::with_real_text` と組む。
  - **debug ビルドの画面**に目印を描く (はみ出した部分の網掛け + 親の辺の黄と黒の縞)。
    同じ所は 1 回だけ `log::warn!` に出す。release では何もしない。
    `SABITORI_OVERFLOW=0` で消せる。スクロールで隠れた所の目印は、見えている
    範囲の外には描かない。別窓 (`view_for`) にも出る。
  - **`BuildResult::overflows`** / **`LayoutOverflow`** — id・根からの経路
    (`#main > #filters > #status` のように)・箱・各辺ではみ出した px。
  - **`Element::allow_overflow()`** — わざとはみ出させる要素を黙らせる。
    `.scroll(..)` / `.overflow_hidden()` の中身と、`.absolute()` / `anchor_to` /
    `.overlay()` で浮かせた要素は、付けなくても対象外。
  - 比べるのはレイアウトが置いた位置。見た目だけの移動 (`translate` / `scale`)
    は数えない (滑り込む途中の引き出しや、ホバーで大きくなるボタンは崩れではない)。
    文字の箱の上下にある行間の半分も数えない (小さな四角に 1 字置いたアイコンで、
    墨は収まっているのに行の高さだけが出る)。
- **`nav_frame` — 左にナビ + 右に本文の枠組み**
  ([#98](https://github.com/Mutafika/sabitori/issues/98))。窓の幅で形を変える:
  Expanded (≥ 1040) は固定幅のサイドバー、Medium は アイコン + 短い名前の細い列、
  Compact (< 640) は上のバーのボタンで開く引き出し (本文の上に重なる)。
  アプリはナビの中身 (`NavGroup` / `NavItem`) と選択中の項目、`on_select` を渡す。
  引き出しは選ばれている項目が変わったら閉じる (本文の中のリンクで移ったときも)。
  幕を押しても、窓を広げても閉じる。ナビの側は `ctx.safe_area` の内側に置く。
- **`Element::at` / `at_least` / `at_most` — 窓の幅の区分ごとの上書き**
  ([#97](https://github.com/Mutafika/sabitori/issues/97))。幅で変わるところを、
  `match ctx.size_class()` で木を 2 通り組まずに、**その要素の上に**書ける。
  中身はふつうの builder で、要素に書けることは何でも書ける (closure は
  `'static` なので `ctx` や `&self` は借りられない):

  ```rust
  // grid-cols-1 md:grid-cols-2
  div()
      .grid_cols([Track::fr(1.0)])
      .at_least(SizeClass::Medium, |e| e.grid_cols([Track::fr(1.0), Track::fr(1.0)]))
  ```

  区分は `SizeClass` (窓の幅)。窓を縮めたり広げたりすると、その場で切り替わる。
  ランタイムが `view()` / `overlay_view()` / `view_for()` の直後に畳むので、
  `ctx` を部品の奥まで渡さなくてよい。`build_tree` / `testing::layout` /
  `offscreen::render` を直接使うときは `element::apply_size_rules` を先に呼ぶ。`SizeClass` は大小を比べられる
  (`Compact < Medium < Expanded`)。親の幅で切り替える版 (container query) は
  まだ無い。
- **`cell_grid` — 等幅の文字の格子を要素 1 つで描く**
  ([#102](https://github.com/Mutafika/sabitori/issues/102))。端末・ログビューア・
  16 進ダンプ向け。`text()` を並べると、要素数・シェーピングのキャッシュ・
  格子との字送りのどれかで必ず損をしていた。レイアウト上は箱 1 つで、
  - 字形は**文字単位で**キャッシュし (`(文字, 太字, 斜体, 大きさ)`)、
    `col * cell_w` に置く。行末でも背景・カーソルからずれない
  - 背景は行ごとに同じ色の続きを矩形 1 つにまとめる。下線・取り消し線も描く
  - 中身が前のフレームと同じ行は、字形を組み直さずに使い回す (要素に `id` が
    あるとき)。行の中身を比べて決めるので、「変えたら知らせる」約束は無い
  - 描くのは見えている行だけ (スクロールの中の長いログでも重くならない)

  120×40 で 1 行ずつ書き換えると、組んでから描く準備までが 1 フレーム
  0.32ms → 0.04ms、全行が流れる場合で 0.33ms → 0.13ms (手元の release、
  8 字ずつの `text()` + セルごとの背景 `div` と比べて)。
  型は `CellGrid` / `GridCell` / `CellFlags` (表の `Cell` とぶつからない名前)。
  選択・カーソル・IME の変換中の文字は持たない — 格子の上に普通の要素として重ねる。
  格子の文字は読み上げ (a11y) と `Harness::text_rect` には出ない。
  ブロック要素を矩形で描くオプションと、下線の色 (SGR 58) はまだ無い。

## [0.21.0] - 2026-09-25

### Changed

- **iOS では窓が常に画面全体になる**
  ([#100](https://github.com/Mutafika/sabitori/issues/100))。winit は iOS で
  `inner_size` をそのまま画面の枠に使うので、`DeclarativeApp::size()` の大きさに
  固定され、大きい機種では右と下が黒く抜けていた (iPhone 17 Pro Max で 390×844 の
  枠に描かれる)。iOS では `size()` / `min_size()` を渡さず、最初の描画面も
  窓全体 (`outer_size`) で組む。回転は `Resized` で追う。

### Added

- **`ViewContext::safe_area`** — 四辺のセーフエリアの余白 (論理 px)
  ([#100](https://github.com/Mutafika/sabitori/issues/100))。iOS のステータスバー /
  Dynamic Island / ホームインジケータ (横向きなら左右) の量で、機種と向きで変わる
  ので毎フレーム読む。iOS 以外は 0。
- **`Harness::set_safe_area`** — ヘッドレスで機種・向きのセーフエリアを模す。

  > `ViewContext` を構造体リテラルで組んでいる場合は `safe_area` を足す必要がある
  > (`Default::default()` で 0)。

## [0.20.1] - 2026-09-25

### Fixed

- **`table` の列の出し方が、開いた直後と窓の幅を変えた直後に 1 つ前のまま
  止まっていた** ([#99](https://github.com/Mutafika/sabitori/issues/99))。表は
  前のフレームで測った幅で列を決めるが、既定の `lazy_render` は入力が無いと
  次を描かないので、測れた幅で決まる出し方を描くフレームが来なかった
  (マウスを動かすまで「全部の列 + 横スクロール」「広いのに列が隠れたまま」)。
  ランタイムが、`view()` の見たスクロール枠の大きさと測れた大きさが食い違ったら
  **もう 1 枚組む**。`visible_range` を使う `virtual_list` / `tree_view` も同じ形
  (開いた直後の行の範囲) で直る。落ち着かない木で描き続けないよう、食い違い
  だけで続けて描くのは 3 回まで (入力やアニメで描いている間は数えないので、
  仕切りのドラッグやサイドバーの開閉が止まった最後の 1 枚も組み直される)。

## [0.20.0] - 2026-09-25

### Added

- **`table` が幅の足りないときに列を黙って潰さない**
  ([#96](https://github.com/Mutafika/sabitori/issues/96))。これまでは列の合計が
  表の幅を超えると、伸縮列 (`TableColumn::flex`) が 0 幅まで潰れて列ごと消え、
  固定列は右端で切れていた (「¥56,800」が「¥56,8」)。今は次の順で逃がす。
  1. **`TableColumn::priority(n)`** — 1 以上を付けた列を、数字の大きい方から隠す
     (0 = 既定は隠さない)。「狭い窓では番号・名前・状態だけ」の一覧向け。
  2. それでも足りなければ、見出しと本体を一緒に**横へスクロール**させる
     (横の帯は `TableStyle::scrollbar` の色で出る)。
  - 伸縮列には下限が付く。**`TableColumn::flex("氏名").min(120.0)`** で指定でき、
    書かなければ見出しの文字幅 + 左右の余白。

  > `TableColumn` に `min` / `priority` が増えたので、構造体リテラルで書いていた
  > 場合は足す必要がある (`fixed` / `flex` で作っていれば不要)。
  > 隠す判断は前のフレームで測った表の幅で決めるので、最初の 1 枚だけは全部の列が出る。

### Changed

- **Shift + 刻みホイールで横にスクロールする** (ブラウザと同じ)。縦しか回らない
  マウスで、横にあふれた表などを動かす手段が無かった (横の帯は掴めない) — #96 の
  横スクロールがトラックパッドの無い Windows / web で届かなかった。トラックパッドと、
  OS が既に横へ直している macOS の Shift+ホイールはそのまま。横に動けない枠の上では
  縦にも動かなくなる (ブラウザと同じ)。`on_input(Wheel)` には今までどおり生の値と
  修飾キーが届く。

## [0.19.0] - 2026-09-24

### Added

- **`DeclarativeApp::scroll_shifts` — スクロール位置をその場で差分ずらす**
  ([#93](https://github.com/Mutafika/sabitori/issues/93))。高さの揃わない行を
  仮想化すると、画面より上の行が見積りと違う高さだったぶん読んでいる所が動く
  (上へ戻るスクロールで本文が跳ねる)。`ScrollIntent` は目標を置き直すので、
  ばねで数フレームかけて動き、慣性も止めてしまい、この打ち消しには使えなかった。
  `scroll_shifts` が返した `ScrollShift` は**次の `view()` の前に**当たり
  (`ctx.scroll_info` にもう出ている)、値と目標を同時に平行移動する
  (ばねも慣性もそのまま続く)。既定は空なので既存のアプリには影響しない。
- **`ScrollView::shift_y`** / **`Animated::offset_by`**。上の平行移動の本体。

### Fixed

- **高さ 0 の要素が probe に答えなかった**
  ([#92](https://github.com/Mutafika/sabitori/issues/92))。大きさ 0 の要素を
  飛ばす早期 return が probe の記録より前にあり、`probe_positions` から黙って
  欠けていた。高さ 0 の目印 (アンカー・塊の終わりの印) は probe の典型的な
  使い道なので、仮想化の実測で 1 本も高さが取れなかった。

## [0.18.0] - 2026-09-24

### Added

- **`table` の本体と `modal` の中身に掴める帯が付く**
  ([#90](https://github.com/Mutafika/sabitori/issues/90))。どちらもスクロール枠が
  ウィジェットの内側にあり、アプリから `.scrollbar(..)` を繋げなかったので、
  何百行あふれても帯どころか印も出なかった。`TableStyle` / `ModalStyle` に
  `scrollbar: Option<ScrollbarStyle>` を足し、`from_theme` / `default_dark` で
  掴める帯を入れる (消費側は何も書かずに付く)。出したくなければ `None`。
  掴める帯は右端 14px の押しを食うので、**行や欄をその下に置かない**:
  `table` は見出しと本体の右に帯の幅ぶんの溝を空け (列は揃ったまま、中身が
  14px 狭くなる)、`modal` は帯をダイアログの右の余白に置く (中身の幅は同じ)。
- **`ScrollbarStyle`** と **`Element::scrollbar_style`**。`.scrollbar` /
  `.scrollbar_grab` / `.scrollbar_lit` の 3 つを 1 つにまとめたもので、
  `ScrollbarStyle::from_theme(&ctx.theme)` でテーマから組める。

  > `TableStyle` / `ModalStyle` を構造体リテラルで**全項目**書いていた場合は
  > `scrollbar` を足す必要がある (`..TableStyle::from_theme(..)` で埋めていれば不要)。
- **`Harness::with_real_text` — 実物の cosmic-text で文字を測る Harness**
  ([#91](https://github.com/Mutafika/sabitori/issues/91))。既定のスタブは折り返さない
  ので、`min_w(Px(0.0))` の付け忘れで文字が枠からはみ出す崩れが、直す前も後も
  同じ寸法になってテストで止められなかった。こちらは画面と同じ所で折り返し、
  行数ぶん箱も伸びる。寸法は入っている書体で変わるので、px ではなく関係を見ること。
  あわせて **`Harness::text_rect(文字)`** (id の無い文字の描かれる箱) と、
  GPU 無しで実物を測る **`testing::ShaperMeasure`** を足した。

### Fixed

- **web で devicePixelRatio 2 の画面 (Retina / iPad) だとレイアウトが半分の幅で
  組まれていた** ([#89](https://github.com/Mutafika/sabitori/issues/89))。winit が
  canvas の大きさを取る `devicePixelContentBoxSize` が CSS px のまま返る環境
  (Chrome のデバイスエミュレーションなど) で、`scale_factor` だけが 2 になり
  `1024 / 2 = 512` の幅で組まれていた。canvas の backing store も CSS サイズのまま
  だったのでぼやけていた。web では surface の大きさを **CSS の大きさ ×
  `devicePixelRatio`** から自分で出す (`sabitori_window::surface_size`)。
  ズームなどで DPR だけが変わったときも張り直す。

## [0.17.0] - 2026-09-24

### Added

- **`button()` のホバー / 押下で、テーマから決めた色が付く**。これまでの既定は
  拡大縮小 (1.02 / 0.96) だけで、地が透明なボタンはホバーしてもほとんど分からなかった。
  地が透明なら `AppTheme::hover_bg` / `select_bg`、色があれば (`.accent()` など)
  その色を `text_primary` の方へ 8% / 14% 寄せる (暗いテーマでは明るく、明るいテーマ
  では暗くなる)。`.hover()` / `.active()` を書けば今までどおり丸ごと置き換わる。
  `div()` でも `.hover(|s| s.theme_tint())` で同じ既定を使える。

### Fixed

- **`.accent()` 付きのボタンで `.hover(|s| s.bg(..))` の色が出なかった**。描画時に
  accent を `background` より優先していたので、hover / active が書き換えた塗りが
  accent に上書きされていた。
- **半透明の色が白っぽく光り、`.opacity()` が効きすぎていた**。合成は前乗算
  (`PREMULTIPLIED_ALPHA_BLENDING`) なのに、rect / arc / line のシェーダが色の alpha を
  rgb に掛けていなかったので、`with_alpha(0.15)` の背景や glow が `rgb + 背景 × (1 - a)`
  で加算合成のように白飛びしていた (黒い幕だけは rgb が 0 なので偶然正しく見えた)。
  `.opacity()` は rgb と a に掛けたうえで a にもう一度掛けていたので、塗りの alpha は
  op² になり、文字は rgb に二重に効いて箱より速く暗くなっていた。
  規約を「**CPU 側の色は前乗算しない。rgb に alpha を掛けるのはシェーダの 1 か所だけ**」
  に揃えた。白 α0.5 を黒の上に置くと linear で 0.5 になることを、画面外描画の画素で確かめる。

  **見た目が変わる。** 半透明の色 (`with_alpha` / 半透明の hex) と `.opacity()` を使っている
  所は、今までより暗く・薄く (= 指定どおりに) なる。明るさを目で合わせて alpha を
  下げていた所は、元の値に戻してよい。逆に、薄い alpha (0.1〜0.3) で「うっすら」の
  つもりだった色が、実際には不透明に近く光って見えていた所は、今後は指定どおり薄く
  なる。`examples/filer.rs` の縞・選択行・フォルダの色はこれで見えなくなったので、
  以前の見た目に合わせて alpha を上げた。
- **透明から色へのフェードが途中で黒ずまないようにした**。`Color::lerp` と hover / active の
  色のばねを前乗算した空間で動かす (CSS と同じ)。straight のまま混ぜると、`TRANSPARENT`
  (= 透明な黒) の rgb が途中の色に効いてしまう。上の修正で表に出るようになったので同時に直す。

## [0.16.1] - 2026-09-22

### Fixed

- **padding のある `.scroll` に `.scrollbar(色)` を付けても帯が 1px も出なかった**
  ([#87](https://github.com/Mutafika/sabitori/issues/87))。帯は border box の右端から
  `BAR_INSET`(6px) 内側に描くのに、クリップは **content box** (padding を引いた内側)
  だった。右 padding が 6px より大きいと帯の x 範囲 `[w-6, w-2]` が丸ごとクリップの
  外に落ちる。**描画コマンドは出ているし `scroll_bars()` にも並ぶ**ので、
  「出ない」以外の手掛かりが無い。

  ```rust
  div().grow(1.0).scroll("page").flex_col()
      .px_pad(Px(28.0)).py(Px(24.0))   // ← 業務画面の本文はたいていこの形
      .scrollbar(theme.border)          //    素直に書くと帯が出なかった
  ```

  中身のクリップを**帯を描く前に閉じる**ようにした。帯は中身ではなく枠の装飾
  なので、自分の padding では切らない (CSS も同じ — 祖先には切られる)。横の帯も
  同じ形で消えていたので一緒に直っている。

- **`.scaled()` を書いた面で帯の長さと位置が狂っていた。** `w` / `h` は画面 px
  (scale 済み)、`max_child_*` と `scroll_*` は taffy の素の px なのに混ぜて渡して
  いた。`scale > 1` の面では「溢れていない」と見なされて**帯が丸ごと消え**、
  `scale < 1` では長さがずれる。#87 を直す時に同じ 10 行で見つかったもの。

## [0.16.0] - 2026-09-22

### Added

- **スクロールバーを掴んで動かせるようにした**（`.scrollbar_grab(幅)` ＋
  `.scrollbar_lit(hover, held)`）。今まで帯は**印だけ**で、押しても何も起きなかった
  （`build.rs` の "Indicator only: no hit region is registered"）ので、長い並びを端まで
  送るのにホイールを何十回も回すことになる。消費側（kasane）は**窓の側で掴みを実装して
  いた** ── その寸法は `build.rs` の写しで、ずれていないかを「描かれた矩形と突き合わせる」
  試しで留めるしかなかった。**掴めるのはランタイムの仕事**なので引き取った。
  - つまみを摘まめば**指から逃げず**（掴んだ点を保つ）、帯の空いた所を押せばそこへ飛ぶ
  - 掴める幅は描かれる 4px より広い（既定 14px）── 4px を狙わせると掴み損ねて下の中身が選ばれる
  - 帯を掴んだ押し・離しは**下へ渡らない**（一覧なら絵が選ばれ、行の並びなら開いてしまう）
  - **menu が開いている間は掴まない** ── overlay が手前にあれば譲る
  - 掴んでいる間は**ばねを待たずに置く**（摘まんだ物が遅れて付いてくるのは「掴んでいる」ではない）
  - 寸法は `sabitori_core::scrollbar` に1つだけ置き、**描く側（`build`）と掴む側が同じ式**を読む
    （縦・横とも。`BAR_W` / `BAR_INSET` / `MIN_THUMB` を直せば両方が付いてくる）
  - declarative と scene_app の**両方**に同じ `runtime_shared::Bars` を配線した
  - **掴んだまま窓の外で離しても掴んだままにならない** ── 離しは別ウィンドウで
    起きて戻ってこないので、`CursorLeft` で放す
  - 指が乗ったかを見るのは `BuildResult::scroll_bar_id_at()` で、**何も確保しない**
    （毎ポインタ移動で `Vec` と `String` を組まない）

### Fixed

- **`testing::Harness` が `overlay_view` を畳まずにコミットしていた。**実機の描画路は
  `absorb_overlay` を通すのに Harness だけ素の `build_result` を渡していたので、
  menu もツールチップも**当たり領域ごと落ちて**いた ── 消費側は「menu の行が押せるか」を
  試しに書けず、木を自分で組み直していた。

### Changed（破壊的）

- `build::ScrollMeasure` に `rect` と `grab` が増えた（掴める帯を組むのに要る）。
  `BuildResult::scroll_bars()` がそこから**いま溢れている帯**を返す。
- **`build::HitRegion` に `overlay: bool` が増えた。** `.overlay()` の子孫か、
  `overlay_view` が返した木なら `true`。リテラルで `HitRegion` を組んでいる所だけ
  直せば済む。

  「幕が下りている間は下に触らせない」の判定に要る。それまでは
  `element_index >= OVERLAY_INDEX_BASE` で代用していたが、あの帯が付くのは
  **`overlay_view`（外付け）だけ**で、`.overlay()`（内側）は普通の連番のまま
  素通りしていた。組み込みの `select` / `modal` / `context_menu` / `menu_bar` /
  `toast` は**全部内側**なので、代用では 1 つも止まらなかった
  （menu を開いたまま帯を掴めて、幕の下で面が動いた）。

## [0.15.0] - 2026-09-22

### Changed（破壊的）

- **Taffy を 0.7.7 から 0.14.0 へ上げた**
  ([#60](https://github.com/Mutafika/sabitori/issues/60))。レイアウトエンジン
  そのものなので、**画面に出るものは全部ここを通る**。

  破壊的なのは 1 点だけ — `LayoutNodeId` は `taffy::NodeId` の別名なので、
  **taffy を直接依存に持っている利用側**は 0.14 へ揃える必要がある。
  さびとりの API (`Element` / `StyleProps` / `Dimension` …) は変わっていない。

### Fixed

- **`min_size: 0` の入れ物で縦の大きさが狂うのが直った**
  ([#60](https://github.com/Mutafika/sabitori/issues/60))。padding のある親が
  `max(0, padding*2 - 子の高さ)` だけ膨らむ (padding 32 のログインカードの下に
  49px の空白)、grid の 2 段目の子が 1 段目の行の高さに引き伸ばされる、の 2 つ。
  **上流 Taffy の挙動**だったので、さびとり側では縦の `min_height: 0` を
  「中身より小さくなれないと困る」文脈 (`grow` / `overflow` / `max_height`) だけに
  絞って避けていた。0.14 で上流が直ったので、絞りを外して**入れ物の縦も横と同じ
  素の 0** に戻した。

  絞りを外したことで、絞りの代償だった 2 つの穴が塞がる:

  - **素の `div()` を 1 枚挟むとスクロールが黙って効かなくなる。** 絞りの外に
    居る `div()` が中身の高さまで伸び、中のスクロール枠も一緒に伸びて、枠と中身が
    同じ大きさになる = 切るものが無くなる。実測で枠が **844 → 3380** (窓の
    3.7 倍) まで膨らんでいた。見た目は正しいので気づけない。
  - **flex 行の中の文字が折り返さない。** 行が文字の自然幅より縮めないため。

  回避策は「正しい祖先を見つけて `min_h(0)` を置く」で、発見可能でもローカルでも
  なかった。

  見張りは `container_min_size_tests` に置いてある —
  `a_plain_wrapper_does_not_inflate_the_scroll_pane` (穴が塞がったまま) と、
  `upstream_taffy_does_not_inflate_a_padded_parent` (上流が戻らない)。

  **見た目の突き合わせ:** 例 5 つを上げる前後で撮り比べ、`declarative` /
  `cad_widgets` / `tui_demo` は**1 バイトも変わらなかった**。差が出た
  `landing_site` / `tui_gallery` は時間で動く例 (粒子・orb・タイプライター) で、
  変わったのはその 3 つだけ — 文字・ボタン・枠は全部同じ位置にある。

## [0.14.2] - 2026-09-22

### Fixed

- **menu を開いたまま読み上げが動いていると窓が落ちる**のを直した。overlay は
  地とは別のツリーとして組まれるので `element_index` が 0 から振り直されるが、
  その当たり領域を地の `hit_regions` へ混ぜていた（`overlay_view` の分は
  手前に差し込まれる）。`a11y` は番号から `NodeId(element_index + 1)` を作るので、
  **同じ子を 2 つ並べた `TreeUpdate`** になり accesskit が panic する
  （`TreeUpdate includes duplicate child`）。当たり判定も描画も矩形で動いていて
  番号を見ないので、**支援技術が起きている時にしか出ない**。overlay の番号を
  専用の帯（`1 << 24` 以上）へ移し、`a11y` 側も同じ番号を 2 度渡さないようにした
  ── 取りこぼしが窓を殺さないため。実機で踏んだのは kasane の
  フォルダ menu（2026-09-21）。

  **2 ランタイム (declarative / scene_app) の両方が直る。** overlay の畳み込みは
  両方に手書きされていて、番号をずらすのを片方にだけ入れると**どちらのテストも
  緑のまま**もう片方が落ち続ける。`runtime_shared::absorb_overlay` の 1 本に
  まとめ、ランタイム側に手書きが戻っていないことを
  `tests/overlay_wiring.rs` が見張る。

## [0.14.1] - 2026-09-22

### Fixed

- **中身が縮んだフレームの `ScrollIntent` が黙って捨てられていた**
  ([#83](https://github.com/Mutafika/sabitori/issues/83))。「期間を変えたら
  時間軸を左端へ戻す」= **中身の幅が変わるのと位置を戻すのが同じフレームに来る**
  形が、そのまま踏む。v0.13.0 で入った `ScrollIntent` ([#74]) が、いちばん要る
  場面で効いていなかった。

  `ScrollView::set_content_width` / `set_content_height` の丸めが、**今の値**を
  見てばねの目標を書き換えていた:

  ```rust
  if self.scroll_x.value() > max_x {   // ← 動いている途中の目標を潰す
      self.scroll_x.set_target(max_x);
  }
  ```

  ランタイムの 1 フレームは「中身を測って入れる → `scroll_intents()` を適用する」
  の順なので、頼んだフレームでは目標 0 が入る。ところが**次のフレーム**、ばねの
  値はまだ新しい最大値より外に居る (2200 → 0 へ動いている途中) ので丸めが再び
  `set_target(max)` を撃ち、0 が消える。`scroll_intents` は 1 回しか出ないので、
  以後は誰も戻さず**最大値の位置で止まる**。縮めずに頼めば効くので、**縮むときだけ**
  落ちていた。

  見る先を**目標**に変えた。「範囲外の目標は範囲内へ」は残り、範囲内へ向かって
  いる途中の目標は潰れない。値そのものが範囲外なのは、ばねが追いつけば解消する。
  `can_scroll_y` など他の判定はすでに目標を見ており、ここだけが値を見ていた。

  縦 (`set_content_height`) も同じ形だったので一緒に直してある — 絞り込みで行数が
  減る表が踏む。

  [#74]: https://github.com/Mutafika/sabitori/issues/74

## [0.14.0] - 2026-09-21

### Changed（破壊的）

- **文字列を `Arc<str>` で持ち回すようにした**
  ([#80](https://github.com/Mutafika/sabitori/issues/80))。`text()` 要素 1 個に
  つき毎フレーム複数の `String` / `Vec` を確保していて、端末や表のように
  `text()` が数百〜千個ある画面では、シェーピングもアトラスも効いたあとに
  **ここが支配的**になっていた。

  実測 (960 要素の格子を `build_tree` に 1 回通す):

  | | 確保 / 要素 |
  |---|---|
  | 前 (`content` を 2 回 clone) | **2.06** |
  | いま | **0.06** |

  型が変わったのは `ElementKind::Text { content }` / `ElementKind::Button { label }` /
  `TextDraw::content` / `TextNodeContext::content` / `TextHitLayout::content`
  (`String` → `Arc<str>`)。**書き方は変わらない** — `text()` / `button()` は
  `&str` / `String` / `&String` / `Cow<str>` をこれまでどおり受ける
  (新しい `TextContent` 経由)。`Arc<str>` をそのまま渡せば**複製もゼロ**になる。
  読む側は `&*draw.content` で `&str` になる。文字列として持ち回していた所は
  `.to_string()` が要る。

  あわせて 2 つ:

  - **計測キャッシュの鍵から文字列を外した** — 引くためだけに `String` を
    1〜2 個作っていた (taffy は 1 ノードにつき measure を複数回呼ぶので、
    その回数だけ増える)。シェーピング側と同じ 64bit ハッシュにした。
  - **誰も読まない hitbox を作らなくなった** — `hits` を読むのは選択・
    ハイライト・in-body リンクの 3 つだけ。`no_select` でどれも無い文字は、
    作った瞬間に捨てる `Vec` だった。

### Added

- **wasm で起動に失敗したら、理由を画面に出すようになった**
  ([#82](https://github.com/Mutafika/sabitori/issues/82)、[#72] の残り)。GPU を
  用意できないときは `expect` で落ちるだけだったので、**canvas が真っ白なまま**
  console を開かないと何が起きたのか分からなかった。WebGL2 も WebGPU も無い環境、
  ハードウェアアクセラレーションが切られている環境で実際に起きる。

  `GpuRenderer::try_new_async_with_alpha(..)` が `GpuInitError` を返すように
  なり、wasm のランタイムはそれを canvas の上の `<div>` に出す。文言は
  そのまま利用者に見せられる日本語で、**どの上限がいくつ足りないか**まで出す。

  WebGL を切った Chrome で確認:
  「画面を表示できませんでした。描画面を作れませんでした。この環境では
  WebGL2 / WebGPU が使えない可能性があります (…)」

  [#72]: https://github.com/Mutafika/sabitori/issues/72

- **`SABITORI_SCREENSHOT=out.png` で、起動して落ち着いたら PNG を書いて終わる**
  ([#69](https://github.com/Mutafika/sabitori/issues/69))。`SABITORI_BACKGROUND=1`
  で窓を出さずに起こせるようになった後も、**撮るにはウィンドウ ID が要り**、
  それを得るのに外部ツール (CGWindowList を叩く自作バイナリ) が必要だった。
  しかも「描き終わった」を外から知る手段が無く、`sleep` で待つしかなかった。

  ```sh
  SABITORI_BACKGROUND=1 SABITORI_SCREENSHOT=out.png ./app
  ```

  **描くものが無くなった最初のフレーム**を書いて終了する (非同期のロードも
  含めて落ち着いた合図)。窓の枠は入らない — 描画面そのもの。動き続ける画面
  (時計・粒子) で永久に撮れないことが無いよう、`SABITORI_SCREENSHOT_TIMEOUT_MS`
  (既定 10 秒) で打ち切る。`SABITORI_SCREENSHOT_AFTER_IDLE=0` なら最初に描いた
  フレームで撮る。

  サーフェスを読み戻せるようにする `COPY_SRC` は、**この env があるときだけ**
  足す (WebGL2 のサーフェスはコピー元になれないので、無条件に付けると wasm で
  起動できない環境が出る)。native の両ランタイム (declarative / scene_app) に入る。

- **文字ごとに前景色を変えられる `Element::color_spans(..)`**
  ([#78](https://github.com/Mutafika/sabitori/issues/78))。色をバイト範囲で
  指定できる口が**背景 (`HighlightSpec`) と下線 (`LinkRange`) にしか無かった**
  ので、文字ごとに色が変わる UI (端末・表・コード・差分) は **1 文字 1 要素**に
  するしかなかった。80×24 の端末で 1920 要素/フレーム。

  ```rust
  text("ls -la src/")
      .color(fg)
      .color_spans([(0..2, cyan), (3..6, dim), (7..11, blue)])
  ```

  **1 行 1 要素のまま**色が付く (80×24 なら 1920 → 24 要素)。シェーピングの
  鍵に色は入っていないので、**色を変えても組み直さない**。作り置きした範囲を
  そのまま渡す `color_spans_shared(Arc<[ColorSpan]>)` もある。

  `tui::gradient_text` も 1 要素になった (中で 1 文字ずつ並べていた)。

- **見えていない窓では描かなくなった**
  ([#79](https://github.com/Mutafika/sabitori/issues/79))。`WindowEvent::Occluded`
  を受けていなかったので、最小化しても・別の窓に完全に覆われても
  `view()` → レイアウト → 描画 → submit が回り続けていた。既定のフレーム間隔は
  8ms で present mode も vsync を外しているので、**誰も見ていない絵を 125Hz で
  描き続ける**ことになる (端末アプリが最小化のままログを流すと顕著)。

  判定は `DrawGate` に入れた。**他のどの理由よりも強い** — `lazy_render` を
  切っていても描かない (あれは「毎フレーム描いてほしい」であって「見えない窓も
  描いてほしい」ではない)。溜まった `dirty` は消さないので、見えた瞬間に
  1 枚描き直して追いつく。

  アプリ側の重い更新を止めたいときのために
  `DeclarativeApp::on_visibility_changed(&mut self, visible: bool)` を足した
  (絵のために書く必要は無い)。

  実測 (最小化 → 6 秒 → 復帰): `t=23.0 frames=2700` → `t=23.6 visibility=false`
  → **6.1 秒のあいだ 1 フレームも描かない** → `t=29.7 visibility=true` →
  `t=30.2 frames=2760`。

### Documentation

- **依存の書き方を実際の形 (git タグ) に直した。** README (英/日) は
  `sabitori = { version = "0.6", .. }`、`templates/wasm/README.md` は `"0.5"` と
  書いていたが、**どちらも嘘**だった — さびとりは crates.io に無く、利用側は
  git タグを指す (README の冒頭に自分でそう書いている)。版も 7 つ前のまま。
  写して貼った人は「そんなクレートは無い」から始めることになる。
  [#67](https://github.com/Mutafika/sabitori/issues/67) と同じ種類の漏れなので、
  タグが今の版と一致していることをテストで見張るようにした。

## [0.13.0] - 2026-09-17

### Added

- **画面外に描く `sabitori::offscreen`**
  ([#75](https://github.com/Mutafika/sabitori/issues/75) の 12)。窓を開かずに
  ツリーを画像にする。これが無いので、業務アプリは**帳票だけ HTML を組んで
  ブラウザの印刷に投げて**いた (画面と帳票で書き方が 2 つに割れる)。

  ```rust
  let page = offscreen::render(&invoice(&order), Sheet::a4().dpi(300.0))?;
  page.save_png("請求書.png")?;
  ```

  レイアウトは **CSS px と同じ論理 px** で回り、`dpi` は書き出す解像度だけを
  変える (72dpi でも 300dpi でも行数は変わらない)。文字は実フォントで測って
  から組むので、折り返しも画面と同じ。地の色は**既定で白** — 透明のまま
  印刷に回すと紙が黒くなる。GPU が取れなければ白紙ではなく
  `RenderError::NoGpu` を返す。

- **実行時にフォントを足せる `sabitori::fonts::add(bytes)`**
  ([#75](https://github.com/Mutafika/sabitori/issues/75) の 13)。`fonts()` は
  起動時に 1 回、中身はビルド時の `include_bytes!` に限られていたので、
  wasm では**組み込みに無いもの (太字・絵文字・別の等幅) を二度と出せなかった**。
  アプリは絵文字を図形で描き直し、太字は諦めていた。

  ```rust
  self.tasks.spawn(
      async { http::get("/fonts/NotoEmoji.ttf").send().await?.bytes().await },
      |_app, res| { if let Ok(b) = res { sabitori::fonts::add(b); } },
  );
  ```

  積むと**測り直しが走る**ので、すでに出ている文字も新しい face で組み直される
  (測り直さないと、新しい字が古い幅の箱に入って重なる)。積んだフォントは
  `offscreen` でも同じように使われる — 入れないと画面では出ている字が
  帳票だけ豆腐になる。

- **支援技術が読み上げて、操作できるようになった**
  ([#25](https://github.com/Mutafika/sabitori/issues/25))。[#21] で意味層
  (`Role` / `label` / `heading`) は入っていたが OS へ渡す部分が無く、
  **VoiceOver / NVDA からは空の窓に見えていた**。native の窓に accesskit の
  アダプタを付け、毎フレームのビルド結果をツリーとして送る。

  - 名前は `.label()` があればそれ、無ければ**中の文字**。`button("保存")` は
    そのままで名乗る。
  - 読み上げの順は**書いた順** (深さ優先の添字)。当たり領域を先に並べてから
    文字を足すと、本文が最後に回って話の順が崩れる。
  - **ただの入れ物は並べない** — 並べると読み上げが「グループ」で埋まる。
  - 支援技術からの押下・フォーカス移動は、マウスと**同じ出口**へ流す
    (`dispatch_click` / `focused_id`)。片方だけ動く状態を作らないため。
  - 支援技術が起きていなければ変換ごと省くので、ふつうの起動で費用はほぼゼロ。

  実機で確認した (macOS のアクセシビリティ API を直接叩く): `AXWindow` の下に
  `Heading`「車両一覧」/ `AXStaticText`「保存した回数: 0」/ `AXTextField` /
  `AXButton`「保存」が書いた順で並び、**外から `AXPress` するとアプリの
  カウンタが 1 増えて**、更新後のツリーがそのまま読み出せた。

  副産物として **#75 の 17「見えない 500×500 の窓がもう 1 枚できる」の正体**が
  分かった。あれは sabitori の窓ではなく **AppKit の Touch Bar 窓
  (`TUINSWindow`、常に 500×500・非表示)** で、macOS が起動数秒後に勝手に作る。
  アクセシビリティのツリーには出てこないので、**窓を名前で探す自動化は
  これで取り違えなくなる** — 以前は sabitori の窓自体がツリーに出ておらず
  (`System Events` から見える窓が 0 枚)、CGWindowList に落ちるしかなかった。

- **`use sabitori::*;` だけで届くか**を通しで書くテスト (`tests/facade_check.rs`)。
  ファサードは glob で通しているので、**通っていない口があってもコンパイルは
  通る** (利用側で初めて失敗する)。実際 `polyline()` が `sabitori::element::`
  からしか使えず、アプリ側で回避を書いていた ([#75] の 10)。

- **スクロールしても置いていかれない `sticky_x()` / `sticky_y()`**
  ([#75](https://github.com/Mutafika/sabitori/issues/75) の 2)。ガントチャートで
  車両名の列を固定し、時間軸だけ横に流す。これが無いと左右 2 枚の表に割るしか
  なく、**行の高さが中身で変わる表では高さを揃えられなかった**。

  ```rust
  div().scroll("gantt").w_full().h_full().flex_col().children(rows)
  // 行の中身
  div().flex_row().children([
      div().sticky_x().w(Px(160.0)).child(text(&v.name)),  // 固定
      timeline(v),                                          // 流れる
  ])
  ```

  留まる相手は**いちばん近いスクロールの入れ物**なので、行とセルに分けても
  効く。留まる要素は流れてくる中身の上に来る (`z` を 1 に上げる) し、
  スクロールの外に出ても間引かれない (見出し行が途中で消えない)。

- **時刻ピッカー / 日時ピッカー `TimePickerState` / `DateTimePickerState`**
  ([#75](https://github.com/Mutafika/sabitori/issues/75) の 1)。`DatePickerState`
  は年月日しか選べず、予約・配車の画面は「日付はカレンダー、時刻は `HH:MM` の
  文字欄 + 自前検証」になっていた。

  - 分の刻み (`with_minute_step`、既定 15) と営業時間 (`with_hour_range`)。
    範囲の外の時刻は**押せないし、選択も範囲の中へ寄る** — 外のままだと
    「選ばれているのに一覧に無い」になって押して直せない。
  - `parse_hhmm(s)` — 実際に打たれる形を受ける (`9:30` `0930` `9時30分`
    `０９：３０`)。**読めない入力では今の値を変えない** (打ちかけの `9:` で
    時刻が 0 時に戻らない)。`24:00` は受けない (日付をまたぐ意味づけは
    アプリのもの)。
  - `DateTimePickerState::as_minutes()` — 期間の比較が数でできる。
    「貸出より前の返却」を弾くのに文字列を組み立てて比べなくてよい。

- **浮かせる要素を、別の要素の箱に貼り付ける `Element::anchor_to(id, placement)`**
  ([#75](https://github.com/Mutafika/sabitori/issues/75) の 4)。ドロップダウンや
  ポップオーバーを「トリガーのすぐ下」に出すには相手の画面上の位置が要るが、
  これまでは **1 フレーム前**のビルド結果から矩形を拾ってアプリが覚えておく形
  しか無く、開いた最初のフレームだけ位置がずれた。

  ```rust
  div().overlay()
      .anchor_to("plan", Placement::Below)   // 収まらなければ上へ折り返す
      .anchor_match_width()                  // トリガーと同じ幅
      .children(items)
  ```

  位置はレイアウトの**後**に決まるので同じフレームで正しく出る。スクロールした
  一覧の中の行に貼り付けても追随する。相手が今フレームのツリーに居なければ
  **何もしない** (書いた `pos()` のまま出る — 前フレームの位置には飛ばない)。
  `DropdownState::menu(..)` がこれを使う版で、アンカー矩形もビューポートの
  大きさも渡さなくてよい。

- **開閉をランタイムが回すモーダル `ModalState` / `modal(..)`**
  ([#75](https://github.com/Mutafika/sabitori/issues/75) の 7・15・16)。
  既存の `Modal` との違いは 3 つで、どれも中にフォームを置くと効いてくる:

  | | `Modal` | `ModalState` |
  |---|---|---|
  | 開閉の tick | アプリが `tick(dt)` を書く | ランタイムが回す |
  | 高さ | `max_height` に固定 | **中身なり**、上限だけ `max_height` |
  | `Harness::settle` | 終わらない | 終わる |

  高さが固定だったせいで、アプリは編集フォームをモーダルに載せられず「一覧の
  上に出すページ内フォーム」を書いていた (16)。閉じアニメーションが `settle` で
  終わらないと、**閉じかけの背景が次のクリックを吸う** (15)。背景を押すと閉じ、
  ダイアログ自身はクリックを吸う (余白を押して閉じない)。

- **`Managed` に `advance(dt)` / `animating()`**。ばねを持つウィジェットを
  ランタイムが進め、`settle` の打ち切り判定にも入る。既定の実装があるので
  既存の `Managed` はそのまま。以前はここが `TextInputState` への downcast
  1 本で、**テキスト欄だけ**が進んでいた。

- **業務アプリで毎画面ぶつかっていた小粒の穴**
  ([#75](https://github.com/Mutafika/sabitori/issues/75) のうち 5 件)。

  - **`table_with(..)`** — 表のセルに自分で組んだ要素を置ける (3)。ステータスの
    バッジ、行内のボタン、進捗バー。これが無くて色付きの文字で代用していた。
    `Cell::text` は `Some` を返した場合も読み上げに使われる。
  - **`TextInputState::take_changed()`** — 前に見てから本文が変わったか (5)。
    検索欄のデバウンスに使う。**変更の回数を数えるのではなく中身を突き合わせて**
    答えるので、打鍵・貼り付け・IME 確定・削除・`set_text` のどれでも取りこぼさない
    (経路を 1 つ数え漏らすと「たまに検索が走らない」になる)。
  - **`DeclarativeApp::take_focus_once()`** — 1 回だけ焦点を当てる (14)。
    `desired_focus` は「主張し続ける」(モーダルから出さない) 意味なので、
    「開いたら検索欄へ」は別の口にした。当てたあとユーザーが別の欄を押せば
    そのまま移る。
  - **`Harness::scroll_into_view(container, id)`** — 画面外のボタンまで送る (8)。
  - **`Harness::run_until_idle()`** — 非同期の結果を待つ (9)。上の `Tasks` 参照。
  - `polyline` が `sabitori::*` から使えるようになった (10)。`arc` は元から
    出ていて、polyline だけ落ちていた。
  - **`polyline().points_normalized(..)`** — 点を箱に対する割合 (`0.0..=1.0`) で
    渡せる (11)。`view()` の中では要素の幅が分からない (レイアウトはあとに走る)
    ので、アプリは「窓の幅からサイドバーを引く」計算を自分で書いていた。
    箱が決まってから掛けるので、リサイズにもそのまま追随する。

  あわせて `table` の doc に、**大きさを書かないと中身ごと消える**ことを
  書いた (`table(..).w_full().h_full()`)。伸縮列は親の幅から余りを取り、本体は
  `flex_1` で高さを取るので、大きさが中身なりの入れ物では両方 0 になる。
  v0.11.2 でも同じ挙動 (回帰ではない)。

- **業務 API を叩ける HTTP `sabitori_net::http`**
  ([#63](https://github.com/Mutafika/sabitori/issues/63))。これまで
  `fetch_bytes(url)` は **GET でバイト列を取るだけ**で、メソッド・ヘッダ・
  ボディ・Cookie・ステータスコードを扱えなかった。結果、REST のクライアントが
  **アプリごとに、しかも native (`reqwest::blocking`) と wasm (`web_sys` 手書き)
  で別々に**書かれていた。

  ```rust
  let res = http::post("/api/auth/verify")
      .json(&creds)?            // feature = "json"
      .credentials(true)        // Cookie セッション
      .timeout(Duration::from_secs(10))
      .send()
      .await?;
  if res.status() == 401 { /* 認証エラーの画面 */ }
  let me: Me = res.error_for_status()?.json()?;
  ```

  **エラーは「繋がらない」(`Transport`) と「HTTP エラー」(`Status`) を分ける** —
  一緒にすると「ネットワークを確認してください」と「入力が正しくありません」を
  出し分けられない。`Status` は**本文も持つ** (業務 API は理由を JSON で返す)。
  `Response::for_test(status, body)` があるので、本物の API 無しで
  「401 ならこの画面」を書ける。`fetch_bytes` はこの上に載せ替えたので、
  GET だけ Cookie やヘッダの扱いが別物になることは無い。

- **非同期の結果を UI に戻す `Tasks<App>`**
  ([#64](https://github.com/Mutafika/sabitori/issues/64))。「押す → 裏で API を
  呼ぶ → 結果で状態を更新して再描画」の定番の形が無く、2 つのアプリが同じ
  受け皿を別々に手書きしていた (wasm は `spawn_local` + `Rc<RefCell<Vec<Msg>>>`、
  native は `thread::spawn` + `mpsc`、どちらも `poll_dirty` で drain)。しかも
  **`Harness` は `poll_dirty` を呼ばない**ので、テストのためだけの `pump()` が
  アプリ本体に生えていた。

  ```rust
  struct App { tasks: Tasks<App>, /* … */ }
  fn tasks(&self) -> Option<&Tasks<Self>> { Some(&self.tasks) }

  // クリック処理の引数は `&mut App` のまま — 形は何も変わらない
  app.tasks.spawn(async move { api.dashboard().await }, |app, res| {
      app.loading = false;
      app.dashboard = res.ok();
  });
  ```

  終わったら**自動で当たって再描画される**。`Tasks::cancel_all()` で世代が
  進み、画面を離れたあとに届いた応答は捨てられる。テストは
  `Harness::run_until_idle()` で待てる (5 秒で panic — 固まるテストは落ちる
  テストより厄介なので)。

  native は**スレッド 1 本 + `pollster`** で、tokio を持ち込んでいない —
  GUI の道具が非同期ランタイムを選んでしまうのを避けるため。待ち方が
  「IO をブロックする」形 (`reqwest::blocking` など) でもそのまま動く。
  wasm は `spawn_local` で、`Send` を要求しない。

- **ファイルを選ぶ・保存する `sabitori::files`**
  ([#77](https://github.com/Mutafika/sabitori/issues/77))。ネイティブには
  ウィンドウへのドラッグ＆ドロップしか無く「ボタンを押して選ぶ」ができず、
  web には `on_file_drop` すら届かなかった。バックアップのリストアと CSV 出力
  という、業務アプリでは外せない 2 つが書けない。

  ```rust
  files::pick("restore", PickOptions::new().accept([".db"]));   // 結果は後で届く
  files::save("vehicles_20260915.csv", &csv_bytes);             // その場で保存
  ```

  選択の結果は `DeclarativeApp::on_files_picked(key, result)` に届く。
  **`Cancelled` と `Unsupported` を分けてある** — 空の `Vec` にまとめると、
  押しても何も言わない画面になる。`Harness` からは
  `files::test_deliver(key, result)` で差し込めるので、読み込み・復元・画面の
  更新まで**ダイアログ無しでテストできる**。

  | | 選ぶ | 保存する |
  |---|---|---|
  | macOS | `NSOpenPanel` | `NSSavePanel` |
  | web | `<input type=file>` | Blob + `<a download>` |
  | Windows / Linux | **未対応** (`Unsupported` が返る) | **未対応** (`false`) |

  Windows / Linux は `rfd` を足すことになるが、Linux の既定バックエンドが
  GTK3 で**使わない利用者にも GTK の開発ヘッダを要求する**ため、依存を足すかは
  別の判断として残してある。web のダウンロードは headless Chromium で中身まで
  確認済み (`e2e/web/probes/files.mjs`)。

- **Web の URL と戻るボタン (History)** と、**アプリからの横スクロール**
  ([#74](https://github.com/Mutafika/sabitori/issues/74))。

  wasm のアプリは canvas 1 枚なので、何もしないとブラウザから見て 1 ページ
  でしかない。戻るボタンでアプリごと前のサイトへ行き、再読み込みすると必ず
  最初の画面 (ログイン) に戻り、詳細画面の URL を人に渡せなかった。
  `DeclarativeApp::url_fragment()` / `on_url_changed()` の 2 口を足して、
  ランタイムが `pushState` と `popstate` を持つようにした。`#/vehicle/42` と
  `Route` の対応はアプリが持つ — ランタイムは**文字列を出し入れするだけ**。

  スクロール要求は `ScrollIntent { id, x, y }` になり、**書いた軸だけ動く**。
  配車表 (車両 × 時間のガント) で期間を変えたときに時間軸だけ左端へ戻す、が
  書けるようになった (これまでは横位置を動かす手段ごと無く、「読み直すたびに
  増える番号を scroll の id に混ぜて状態ごと作り直す」で凌いでいた)。
  テスト用に `Harness::scroll_x` / `scroll_x_of`。

- **`AppTheme::light()` と、全ウィジェット style の `from_theme(&theme)`**
  ([#65](https://github.com/Mutafika/sabitori/issues/65))。プリセットが暗色
  5 種しか無く、業務画面 (予約管理・請求) を書くと `AppTheme` の全フィールドを
  手で組むことになっていた。さらに **テーマを差し替えてもウィジェットは追従
  しなかった** — `default_dark()` を持つ 9 型がどれも `AppTheme` と繋がって
  おらず、何も指定しないアプリは全部「いつもの紫」になっていた。

  ```rust
  text_input(ctx, "name", &self.name, &TextInputStyle::from_theme(&ctx.theme))
  ```

  色はテーマから、寸法は `default_dark()` と同じ。9 型すべてに入れてあり、
  **「1 型だけ忘れる」をテストで縛った**（`default_dark` があって `from_theme`
  が無い型を、ソースを読んで落とす）。あわせて `AppTheme::is_dark()` と
  `on_primary()`（primary の上に置く文字の色を、コントラストから白か黒で選ぶ）。
  既定 6 プリセット全部で、本文が地に対して WCAG AA (4.5:1) を満たすことも
  テストで見ている。`default_dark()` は残してあるので既存アプリは無変更。


### Changed（破壊的）

- **`TextDraw` にフィールドが 1 つ増えた** (`element_index`)。描いた文字が
  ツリーのどこに居たかの番号 (当たり領域の `element_index` と同じ採番) で、
  支援技術へ渡すツリーを**書いた順**に並べるのに要る。`TextDraw { .. }` を
  リテラルで組み立てている所だけ直せば済む (読むだけなら影響なし)。

### Fixed

- **web で英数字が 1 文字も入らなかった**
  ([#81](https://github.com/Mutafika/sabitori/issues/81)、v0.12.0 の回帰)。
  隠し textarea の keydown が、修飾キーの付かないキーで `prevent_default()`
  していた。止めるとブラウザは textarea に文字を入れず `input` も出さないので、
  流れるのは `KeyInput` だけになる。ところが **`InputEvent` で文字を運ぶのは
  `ImeCommit` / `Paste` だけ**なので、打った文字がどこにも届かない。変換を
  通した日本語と貼り付けだけが入り、**ログイン画面でパスワードが打てなかった**。

  印字可能なキー (`KeyboardEvent.key` が 1 文字) は止めず、ブラウザに
  入れさせて既存の `input` (`insertText` → `CharInput`) から受ける。修飾キー
  付き (⌘A / Ctrl+Z) は今までどおり止めて `KeyInput` を流す。

  判断そのものは wasm でしかコンパイルされない `web_ime` から `web_keys` へ
  切り出した — **あの中に置くと CI のテストが 1 行も走らない**。あわせて
  `e2e/web/probes/typing.mjs` を足した。`Input.insertText` ではなく**本物の
  打鍵**を送るので、この形はもうすり抜けない (前の probe は `insertText` で
  確かめていて、そこが穴だった)。

- **`mod a11y;` が macOS だけになっていた** (リリース直前に自分で入れた穴)。
  `lib.rs` の宣言は「`#[cfg(..)]` の次の行が対象」なので、既存の宣言の**直前**に
  差し込むと cfg が移る。手元 (macOS) では両方通り、**Linux の CI で初めて
  落ちた**。同じ形を押した瞬間に見つけるため、`tests/module_gates.rs` で
  各モジュールの cfg を表にして固定した。

## [0.12.0] - 2026-09-17

**業務アプリを実際に書いて出てきた穴をまとめて塞いだ版。web で日本語が打てて、
⌘C が効いて、ピルが描かれる。**

外部アプリ (予約管理、約 20 画面) を v0.11.2 で書き起こして立った 18 件の
issue のうち 11 件 ([#60](https://github.com/Mutafika/sabitori/issues/60)〜
[#76](https://github.com/Mutafika/sabitori/issues/76)) を直した版。web 側は
headless Chromium に実際に描かせて確認している (`e2e/web/`)。

### Changed（破壊的）

- **`forms` のラベルが等幅ではなくなった** ([#75](https://github.com/Mutafika/sabitori/issues/75) の 6)。
  `checkbox` / `radio` / `dropdown_trigger` / `segment_control` /
  `labeled_slider` / `labeled_progress_bar` のラベルに `.mono()` が固定で
  付いていて、「ベーシック (¥1,100/日)」の ASCII 部分だけ等幅になる、といった
  見た目になっていた。**数値の読み取り欄 (`numeric_input` の値、スライダー・
  進捗の数値) は等幅のまま** — 桁が変わるたびに幅が揺れると落ち着かないので。

- **コンテナが「中身より縦に小さくなれる」条件を絞った**
  ([#60](https://github.com/Mutafika/sabitori/issues/60))。これまで全ての
  コンテナに `min-height: 0` を置いていたのを、`grow` を書いた入れ物・自分で
  切る入れ物 (`overflow`)・上限を書いた入れ物 (`max_height`) だけにした。
  **素の `div()` は CSS どおり中身なりの高さを下回らなくなる**ので、
  「親を中身より小さく潰していた」レイアウトは見た目が変わる。下の Fixed の
  2 症状（padding のある親が膨らむ / grid の 2 段目が 1 段目の高さになる）の
  対価。スクロールが効かなくなる形は元のテストで塞いだまま。
- **`Role` に `Password` が増えた** ([#61](https://github.com/Mutafika/sabitori/issues/61))。
  `Role` を網羅 `match` している所は腕を足すこと。
- **`Element` にフィールドが 2 つ増えた** (`disabled` / `disabled_style`、
  [#62](https://github.com/Mutafika/sabitori/issues/62))。ビルダー経由なら無変更。
  構造体リテラルで組んでいる所は `..Default::default()` か明示が要る。
- **`HitRegion` に `disabled` が増えた**。自前で組み立てている所 (テスト等) は
  1 行足す。
- **`TextRenderer::set_preferred_family` が `bool` を返すようになった**
  (`set_preferred_monospace_family` と揃えた)。値を無視している呼び出しは無変更。

### Added

- **Web で ⌘C / ⌘X / ⌘V が効くようになった**
  ([#76](https://github.com/Mutafika/sabitori/issues/76))。wasm の
  `clipboard.rs` は空実装で、コピーもカットも黙って何も起きなかった
  （`navigator.clipboard` が Promise を返すので同期 API に載らない、が理由）。
  予約番号・住所・電話番号を画面から写すのは業務アプリの毎日の操作なので、
  Web 版だけ使えないのは痛い。

  `navigator.clipboard` ではなく **DOM の `copy` / `cut` / `paste` イベント**を
  使う。イベントの中なら同期で読み書きでき、**社内 LAN の http でも動き**
  （`navigator.clipboard` は https / localhost 限定）、読み取りの許可ダイアログも
  出ない。`copy` / `cut` は「選択が無いと飛ばない」ので、⌘C / ⌘X の keydown で
  隠し textarea に選択文字列を入れて `select()` してから既定動作に委ねている。
  切り取りは **クリップボードへ書けてから**本文を消す（issue #33 の規律のまま）。
  native と同じ規則（伏字の欄からは出さない・視覚選択は読み取り専用）を
  1 箇所 (`clipboard_selection`) で見るようにしたので、web でだけ漏れることが
  起きない。

- **`Modifiers::primary()` / `word()` / `line()`。** ショートカットの修飾キーを
  決める `cfg!(target_os = "macos")` が各所に散っていて、**wasm32 では必ず
  false** になっていた（`target_os` は `"unknown"`）。つまり
  **Mac のブラウザでは ⌘C も ⌘A も ⌘← も一切効かなかった**。1 つの wasm を
  Mac の人も Windows の人も開くので、ビルド時に決めること自体が間違っている。
  web では ⌘ と Ctrl の両方を主修飾キーとして受ける。native の挙動は不変。

- **Web の日本語 IME・ソフトキーボード・貼り付けが届くようになった**
  ([#73](https://github.com/Mutafika/sabitori/issues/73))。wasm のランタイムは
  canvas 1 枚で DOM の入力要素を持たないため、winit が拾える範囲しか届いて
  いなかった — **変換 (`compositionupdate` / `compositionend`) も `insertText`
  も来ない**。さらに iPadOS / Android は入力要素にフォーカスしないとソフト
  キーボードを出さないので、**タブレットではテキスト欄に 1 文字も打てなかった**。

  隠し `<textarea>` の橋渡しをランタイムに入れた (`web_ime`、iOS の
  `ios_keyboard` と同じ形)。変換中の文字列は preedit としてその場に出て、
  キャレットも preedit の中に立つ。確定・`insertText`・貼り付け・Backspace・
  矢印・Home/End・Enter・Tab・Escape・⌘ 付きのキーが届く。焦点の当て方は
  **canvas の `pointerup` の中で `textarea.focus()`** — iOS はユーザー操作の
  ハンドラの中でないとキーボードを出さないため。アプリ側の配線は不要
  (ランタイムは `register_managed` で欄を知っているので、欄の列挙も要らない)。

  実機確認は `e2e/web/probes/ime.mjs` (headless Chromium + CDP の
  `Input.imeSetComposition`)。

- **web の実機確認の足場 `e2e/web/`。** wasm は「native のテストが 1 つも
  落ちないのに web だけ壊れている」が起きる（初期化の写し落ち #66、GPU の
  limits #72、スタック食い潰し #56）。本物の Chromium に描かせて PNG を見る
  ための最小の足場を置いた。依存は Chrome と Node だけ（`npm install` 不要 —
  CDP を Node 組み込みの `WebSocket` で叩く）。`--use-angle=swiftshader` を
  わざと指定していて、上限の低い GPU でだけ落ちる形も踏める。CI には載せて
  いない（成果物が 35MB あり毎 PR には重い）。手順は `e2e/web/README.md`。

- **パスワード欄 `TextInputState::new_secure(placeholder)`**
  ([#61](https://github.com/Mutafika/sabitori/issues/61))。ログイン画面の
  パスワードが平文で見えていた（`mask` / `password` / `secure` はどこにも
  無かった）。業務アプリは最初の画面がログインなので、必ずここで止まる。

  ```rust
  password: TextInputState::new_secure("パスワード"),
  // view() は今までどおり
  text_input(ctx, "password", &self.password, &style)
  ```

  表示は `●` × **文字数**（バイト数ではない — 長さが漏れる）。キャレットも
  選択範囲も伏字に対して測るので、途中を押せばそこに立つ。あわせて**平文が
  外へ出る道を閉じた**: コピー / 切り取りが効かない（貼り付けは通る）、
  焦点があるあいだ IME を切る（変換中の平文が preedit として欄に出るため）、
  単語移動 (⌥← / ⌥⌫) が先頭 / 末尾に潰れる（押した回数と止まった桁から
  語の区切りが読めるため）。支援技術には新しい `Role::Password` で伝わる。
  `set_secure(false)` で平文に戻せる（「パスワードを表示」トグル）。

- **`Element::disabled(bool)` / `Element::disabled_style(..)`**
  ([#62](https://github.com/Mutafika/sabitori/issues/62))。送信中の二重押しを
  止める手段が、これまでアプリ任せだった（`button()` にも `div().click(..)` にも
  無効状態が無く、メニュー項目にだけ概念があった）。`busy` なら `click` を
  付けない、という分岐を全ボタンに書くと 1 か所忘れた所が二重送信になる。

  ```rust
  button("保存").disabled(self.saving).click(ctx, "save", App::save)
  div().disabled(true)                       // 任意の要素に書ける
  ```

  無効な要素は `click` / `on_click` が鳴らず、hover / active のスタイルも
  当たらず、Tab のフォーカス送りからも外れ、カーソルが `NotAllowed` になる。
  **押下は吸う** — 無効なボタンを押しても、下に居る親のクリックが代わりに
  鳴ったりはしない（ブラウザと同じ）。右クリックは通る（コンテキストメニューは
  「操作」ではない）。無効は**子孫にも効く**ので、送信中はフォームの入れ物ごと
  `.disabled(true)` で止められる（`<fieldset disabled>` と同じ）。
  `button()` は既定で薄くなり、`.disabled_style(|s| ..)` で丸ごと置き換えられる。
  `HitRegion::disabled` にも出るので、accesskit を繋ぐとき (#25) にそのまま渡せる。


### Documentation

- **README / ROADMAP が実装とずれていたのを直した**
  ([#67](https://github.com/Mutafika/sabitori/issues/67))。版表記が README.ja /
  README (英) は `0.6.0`、ROADMAP は `0.4.0` のまま `0.11.2` まで来ていた
  （タグ依存の利用者は README でどの版の説明かを判断するので、ここがずれると
  CHANGELOG を全部読むことになる）。4 ファイルの版表記をテストで縛ったので、
  次からは上げ忘れると `readme_examples` が落ちる。
  ウィジェットの説明も実態に合わせた — 「Element を返す入口はすべて
  `(ctx, id, …)`」は成り立っておらず、実際は 4 通りある (`forms` は ctx を
  取らず色を引数で受ける、`DropdownState` などは状態のメソッド、`Modal` /
  `ToastManager` は overlay を作ってアプリが tick を回す)。表にした。
  ROADMAP には、業務アプリと Web で足りていないものを issue リンク付きで
  並べた節を足した（やる / やらないの宣言ではなく、「待つか自前で書くか」を
  利用側が判断できるようにするため）。


### Fixed

- **`Handle` だけを持ち回した tokio が、元の `Runtime` の drop で黙って
  止まっていた。** 画像ロード用のランタイムを `AppState` が持っていたので、
  状態を作り直すと以後の `spawn` が何も走らせず、待っている側は永久に
  終わらない。プロセスで 1 つのランタイムを画像ロードと `Tasks` が共有する
  形にした (テストを 1 本ずつ走らせると通るのに、まとめて走らせると落ちる、
  という形で出た)。

- **DOM 起点の出来事でランタイムが起きなかった。** `lazy_render()` は既定で
  `true` なので、描くのは「何か起きた」フレームだけ。ところが web の橋渡しが
  拾うのは **winit を通らない DOM のイベント**で、汲むコードは描画フレームの
  中にある — 描かない → 汲まない → 描かない、で止まる。戻るボタンで
  **URL は変わるのに画面が変わらない**という形で表に出た。ソフトキーボードで
  打った文字も同じ形で止まる (canvas に winit のイベントが来ない)。
  `web_wake` を足して、DOM のイベントで何か積んだら 1 フレーム起こすようにした。

- **Windows / Linux で `Ctrl+↑↓` が段落移動にならなかった。** 「文書の端」を
  先に見ていたため、主修飾キーが Ctrl で共通のプラットフォームでは
  `Ctrl+↑↓` が文書の端になり、**段落移動に割り当てるキーが無くなっていた**。
  文書の端は `Ctrl+Home` / `Ctrl+End` が既に担当しているので、`Ctrl+↑↓` は
  段落に回した。macOS は段落が ⌥、文書が ⌘ で別のキーなので変化なし。
  CI (Linux) を足して初めて見えたもの。

- **CJK の文字送りのテストが、CJK フォントの無い環境で落ちていた。** 測って
  いたのは豆腐の幅で、書体の性質ではなかった。フォント DB に「この面は CJK を
  描けるか」を直接聞いて、無ければ skip するようにした（幅で判定すると、本物の
  回帰まで「フォントが無い」と見なして黙って通してしまう）。CI には
  `fonts-noto-cjk` を入れてあるので、そこでは本当に測る。

- **`examples/filer.rs` が macOS 以外でビルドできなかった。** macOS 限定の
  `sabitori::macos_drag` を無条件に呼んでいた。ライブラリには影響しないが、
  `cargo build --workspace --all-targets` が Linux / Windows で落ちる。
  新しい CI (下記) が初回の実行で拾ったもの。

- **`polyline()` が、大きさを書かないと 1 本も描かれなかった。**
  形を決めているのは点であって箱ではないのに、箱が 0 の要素は描画ごと
  飛ばされていた。`flex_col` の中に置けば高さは中身なり = 0 になるので、
  「明示的に `w`/`h` を書いた人だけ線が出る」状態で、panic もログも無い。
  `polyline()` だけ例外にした（`arc()` は半径を箱から出すので据え置き）。
  [#66](https://github.com/Mutafika/sabitori/issues/66) の「web で線が出ない」を
  headless Chromium で追っていて見つかったもの。

- **padding のあるカードが縦に膨らむ / grid の 2 段目が 1 段目の高さになる**
  ([#60](https://github.com/Mutafika/sabitori/issues/60))。padding 32 の
  ログインカードの下に 49px の空白が出て、エラー表示が 1 個増えるたびに 31px
  増えた。子の位置も大きさも正しいので、余った空白の理由がどこにも見えない。
  2 列 grid では、下の段のカードが上の段と同じ高さまで伸びて重なった。

  どちらも根は 1 つ。`sabitori-core` はコンテナの最小サイズを CSS の `auto`
  ではなく 0 にしていた（`grow(1.0)` の行が中身の高さに膨らんでスクロールが
  効かなくなる、の対策）。Taffy 0.7〜0.9 には「子コンテナに定値の `min_height`
  があると、padding を持つ親の自動高さが `max(0, padding*2 - 子の高さ)` だけ
  膨らむ」挙動があり、この 0 がそれを踏んでいた（`min_width` だけなら起きない）。

  **縦の 0 は、必要な所にだけ置くようにした** — `grow` を書いた入れ物、自分で
  切る入れ物 (`overflow: hidden/scroll`)、上限を書いた入れ物 (`max_height`)。
  素の `div()` は CSS どおり `auto` に戻る。スクロールの対策 2 件はテストで
  そのまま通っている。上流の挙動は `#[ignore]` のテストに置いたので、Taffy を
  上げたら `cargo test -p sabitori-core -- --ignored` で直ったかを見られる。

- **`text_area` の枠と背景が、指定した行数の箱に付くようになった**
  ([#70](https://github.com/Mutafika/sabitori/issues/70))。`text_area(.., 4)` で
  4 行ぶんの欄を置いても、空欄のときは **1 行ぶんの枠しか描かれず**、その下に
  3 行ぶんの透明な領域が残っていた（押しても欄に入らない帯）。打ち進めると枠が
  中身と一緒に伸びる、という HTML の `<textarea rows=4>` と逆の挙動だった。
  中身にビューポートぶんの最低高を持たせて、「行数ぶんの箱に枠が付き、中身が
  その中でスクロールする」形にした。溢れたときに中身が伸びてスクロールする
  挙動は今までどおり。

- **web で `polyline()` が 1 本も描かれなかった / `preferred_font_family()` が
  無視されていた** ([#66](https://github.com/Mutafika/sabitori/issues/66))。
  レンダラーの初期化が native / wasm / 追加ウィンドウの 3 か所に手で並んでいて、
  wasm の写しだけ `LineRenderer` を作っていなかった。描画側は `None` なら線を
  飛ばすだけなので、panic もログも出ず「web だけ見た目が違う」になっていた
  (グラフの折れ線・区切り線が消える)。書体の指定も native にしか無く、追加
  ウィンドウはアプリの `fonts()` ごと無視していた。3 か所を `init_renderers`
  1 本に寄せた — レンダラーを足すと全ウィンドウに届く。
  あわせて、フォントピッカーの反映が等幅だけ毎フレーム更新されていたのを、
  本文書体も同じ場所で見るようにした (`TextRenderer::set_preferred_family` が
  変化したかを返すようになった)。

- **上限の低い WebGL2 環境で、起動時に必ず panic していた**
  ([#72](https://github.com/Mutafika/sabitori/issues/72))。wasm の GPU 初期化が
  `downlevel_webgl2_defaults()` を**そのまま必須として**要求していたため、
  アダプタが 1 項目でも下回ると `request_device` が失敗して画面が出なかった
  (headless Chromium / SwiftShader は `max_color_attachments` が 6、既定は 8)。
  sabitori はその余裕を使っていない。アダプタが基準を満たす時は従来どおり
  基準で要求し、満たさない時はアダプタの実値で要求するようにした
  (足りなかった項目は `warn` に名前入りで出る)。native の `Limits::default()`
  も同じ扱いにした — 古い内蔵 GPU で同じことが起きる。sabitori が本当に必要と
  する下限 (グリフアトラスの 2048²、`rect.wgsl` の inter-stage 34) は別に見て、
  足りない場合はどの項目がいくつ足りないかを名前で言う。

- **角丸の半径が箱の半分を超えると矩形が丸ごと消えていた**
  ([#71](https://github.com/Mutafika/sabitori/issues/71))。CSS の定番どおり
  `.rounded(Px(999.0))` でピルを書くと、背景も枠も 1px も描かれなかった
  (panic もログも無し)。`sdf_rounded_rect` は角の円の内側からの距離を測るので、
  半径が箱の半分を超えると**中心まで「形の外」**になる。CSS と同じく半径を
  箱に合わせて丸めるようにした — 隣り合う角の半径の和が辺の長さを超えたら、
  全部の角を同じ比率で縮める (CSS Backgrounds 3 §5.5)。丸めは
  `build_tree` (箱の大きさが決まった所) と、`rect.wgsl` / `image.wgsl` の
  頂点シェーダー (レンダラーに直接インスタンスを積む経路) の両方に入れた。
  `scene3d.wgsl` は元から丸めていた。収まる半径は 1px も動かない。

## [0.11.2] - 2026-09-07

**マウスが OS と同じ作法で届く版。ダブルクリック・右ドラッグ・Cmd+ホイールが書ける。**

マウス入力の監査で見つかった 4 つの穴を、runtime 側でまとめて塞いだ
([#58](https://github.com/Mutafika/sabitori/issues/58))。どれも「winit が配らない
から runtime が合成すべきもの」か「runtime が握り潰していたもの」で、アプリ側で
書き直せる類ではなかった。実際 `examples/filer.rs` を含む 7 箇所が `Instant` を
持ってダブルクリックを自作し、右ドラッグは書く手段そのものが無かった。

### Added

- **クリック回数** — `InputEvent::PointerPressed` に `click_count` が載る
  (OS の `clickCount` / DOM の `detail` 相当)。同じボタンを 0.5 秒以内・5px 以内
  (タッチは 24px) で押すと 1, 2, 3 と増え、外れたら 1 に戻る。合成は
  `sabitori_input::ClickCounter` で、自前 runtime (埋め込みホスト) も同じ規則で
  数えられるよう公開してある。
- **`DeclarativeApp::on_double_click(id, x, y)`** — 同じ要素への偶数回目のクリックで、
  その回の `on_click` の直後に鳴る (ブラウザの `click` → `dblclick` と同じ順序)。
  空白のダブルクリックは `""` で届く (`on_right_click` と同じ規約)。
  `examples/filer.rs` の自前カウンタはこれに置き換えた。
- **`InputEvent::Wheel`** — ホイール / トラックパッドが `on_input` に届く。
  カーソル位置・両軸の delta (論理 px)・修飾キー・`precise` (トラックパッドか
  刻みホイールか)・`phase` (`WheelPhase`: `Started` / `Moved` / `Ended` /
  `Cancelled`) を載せる。**管理スクロール (`.scroll(id)`) より先に届き、`true` を
  返せば消費**なので、Cmd+ホイールのカーソル位置ズームがここで書ける。
  `false` なら従来どおり管理コンテナ → `on_scroll` / `on_scroll_xy` へ落ちる。
- `sabitori_input::LINE_DELTA_PX` — 刻みホイール 1 行 → 論理 px の係数 (20)。
  2 ランタイムが別々に `* 20.0` を書いていたのを 1 箇所にした。
- `ScrollView::can_scroll_x` / `can_scroll_y` / `can_consume_wheel` — その向きに
  まだ動けるかを、ばねの**目標**で答える。
- `scroll_sync::WheelLatch` — 1 ジェスチャの間だけ届け先を固定するルータ
  (下の Fixed を参照)。埋め込みホストも同じ挙動を取れる。
- `testing::Harness` に `right_click` / `right_click_at` / `double_click` /
  `double_click_at` / `wheel_at` / `wheel_phase_at` / `wheel_lines_at`。
  ホイールは実ランタイムと同じ経路 (`on_input` → 管理コンテナ → `on_scroll_xy`)
  を通る (`Harness::scroll` は状態を直接動かすだけで、この経路を通らない)。

### Changed（破壊的）

- **`InputEvent::PointerPressed` にフィールド `click_count: u32` が増えた。**
  パターンで `..` を使っていれば無変更。自前で組み立てている所 (テスト、イベントの
  再発行) は `click_count: 1` を足す。
- **`InputEvent` に variant `Wheel` が増えた。** `on_input` の `match` が網羅なら
  arm が要る。⚠️ **`on_input` が状況によらず `true` を返しているアプリは、この版から
  ホイールも飲み込む** (管理スクロールが動かなくなる)。「モーダル中は全部消費」の
  ような書き方は、`Wheel` を除外するか、消費したいイベントだけ `true` を返す形に
  直すこと。
- **右ボタンの押下が `on_input` で消費されると `on_right_click` は鳴らない。**
  右ドラッグ (オービット、パン) を取ったアプリの上でコンテキストメニューが開く
  のを止める合図。以前は右ボタンが `on_input` に届かなかったので、`true` を
  返していたアプリは存在しない (= 実害の無い変更)。
- **端に達した管理スクロールコンテナはホイールを消費しない** (下の Fixed)。
  内側のリストの端で外側が動くようになるので、それを望まない (内側で止めたい)
  場合は外側を `.scroll_manual` にするか、`on_input(Wheel)` で `true` を返す。

### Fixed

- **右ボタンが `on_input` に届かず、解放は捨てられていた。** 押下は
  `on_right_click(id, x, y)` に変換されるだけで `PointerPressed { button: Right }` は
  出ず、解放は arm すら無かった。中ボタンは (#62 で) 届くのに右だけ届かない
  非対称で、右ドラッグが書けなかった。両ランタイム (declarative / scene) で
  押下・解放を転送する。
- **内側のスクロールコンテナが端に居てもホイールを飲み込んでいた。**
  `scroll_sync::route_wheel` はカーソル下で最初に見つかった管理コンテナに無条件で
  渡して `true` を返していたので、ネストしたリストの下端で外側のページが動かない。
  **その向きに動けるコンテナだけ**が消費し、動けなければ外側へ、どれも動けなければ
  `on_scroll_xy` へ落ちる。判定は主軸 (絶対値の大きい方) で行う — 縦リストの上で
  斜めに払ったとき、小さな横成分を理由に消費しない。
- **トラックパッドの `phase` を捨てていた** (`MouseWheel { delta, .. }`)。
  これが無いと上の「動けなければ外側へ」が、内側を下端まで払った**その指の続き**で
  外側を動かしてしまう (跳ね)。macOS ネイティブと Chrome に倣い、`Started` で
  決めた届け先を `Ended` まで固定し、慣性 (`Ended` 後の `Moved`) も同じ届け先で
  端に達したら止める。刻みホイール (`precise == false`) はジェスチャを持たない
  ので、ノッチごとに解決し直す。

## [0.11.1] - 2026-08-27

**view() を組むだけで wasm が落ちない版。**

### Fixed

- **wasm32 で view() 構築が既定スタック (1MB) を食い潰して即死する**
  ([#56](https://github.com/Mutafika/sabitori/issues/56)) — `Element` が
  `ElementStyle` (536B) と hover/active の `StateStyle` (220B×2) をインラインで抱えて
  **1224B** あり、ビルダー式の入れ子 1 段ごとにそれがスタックへ値渡しで積まれる。
  デバッグビルドの wasm はテンポラリのスロットを再利用しないため、大きめの `view()`
  だけで 1MB を超え、生の `RuntimeError: memory access out of bounds` で落ちていた
  (panic を経由しないので原因に辿り着きにくい。native はスタック 8MB で無症状)。

  太い 3 フィールドを Box 化して `Element` を **272B** に削減
  (`style: Box<ElementStyle>`、`hover_style`/`active_style: Option<Box<StateStyle>>`)。
  読み手は auto-deref でそのまま、書き手も builder API 経由なら変更なし。
  フィールドを直接組む消費者だけ `Box::new` が要る (実質 API 変更なし扱いの patch)。
  利用側のアプリの実 view (起動即死していたもの) が既定 1MB スタックで
  全操作 (picker/text_input 打鍵込み) 動作することを headless Chrome で確認。
  `size_probe` テストで上限 320B を張り、無音の再肥大を止める。

  副収穫として、ノード 1 個あたりのコピーが 1/4.5 になるので native の view 構築も
  軽くなる (毎フレーム数千ノード × memcpy 1.2KB → 272B)。

## [0.11.0] - 2026-08-27

**窓を起こしても誰の邪魔もしない版。**

### Added

- **バックグラウンド起動 `SABITORI_BACKGROUND=1` (macOS)** — スクリーンショット
  検証用に、フォーカスを奪わず・画面に一切映らずに窓を起こすモード。
  3 ランタイム (`run` / `run_scene` / `run_declarative`、extra window 含む) 共通。

  GUI の自動検証 (エージェントが窓を起こして `screencapture -l<WID>` で確認する類)
  は、起動のたびに窓が最前面に出てフォーカスを奪い、**作業中のユーザーの打鍵が
  アプリへ流れ込む**。位置ずらし (画面外へ移動) では防げない — macOS は titled
  window の完全画面外配置をクランプする (5120px 幅の画面では {5000,1400} 指定でも
  一部が見える) し、生成〜移動の間は必ず一瞬見える。

  env が立っていると:

  1. Accessory activation policy + activate しない設定で EventLoop を作る
     (Dock に出ない・フォーカスを奪わない・キー入力が届かない)。
  2. 窓を**非表示のまま生成**し、`setFrameOrigin` で完全画面外へ移してから
     表示する。1 フレームも画面に映らないが、window server は通常どおり合成し
     続けるので `screencapture -l<WID>` のキャプチャはそのまま生きる。

  手段は全部実測で選んだ: 生成属性の `with_position` は macOS が titled window の
  初期配置をクランプして画面内へ引き戻すので不可 (生成後の `setFrameOrigin` は
  クランプされない)。ウィンドウレベルを壁紙より下に沈めるのは、見えなくはなるが
  **macOS がその窓の合成を止め backing store が凍る**ため不可 — キャプチャが
  起動数秒時点の古いフレームを返し続け、後から届いた描画 (非同期ロードの
  テクスチャ等) が永遠に写らない。`alphaValue = 0` は screencapture が窓の
  alpha ごと合成して真っ白になるため不可。

  実装は `sabitori_window::background` (`background_launch` /
  `build_event_loop` / `apply_background_attrs` / `finish_background_window`)。
  macOS 以外の native と wasm では env は無視され、通常起動と同一。

## [0.10.0] - 2026-08-24

**3D の窓も焼き続けるのをやめた版。トラックパッドのピンチが初めて届く。**

0.9.0 は declarative ランタイムだけを直した。`run_scene` (`SceneApp`) には
`lazy_render` の仕組みごと無く、`target_frame_interval` も見ずに上限無しで
回り続けていた — idle の 3D の窓が 2 コア近くを焼く状態で、使う側から降りる
手段も無かった。今回そちらも同じ規則に乗せている。**`render_scene` が自前の
時計で絵を動かすなら [`is_animating`] を名乗ること** (移行は下記)。

もう 1 つ、`on_pinch*` が macOS のトラックパッドから一度も鳴っていなかったのを
直した。2 本目の指からしか生えておらず、`WindowEvent::Touch` を出さない機械 —
つまり Mac のデスクトップ全部 — では死んでいた。

### Changed（破壊的）

- **`run_scene` (`SceneApp`) も [`lazy_render`] に従うようになった**
  ([#55](https://github.com/Mutafika/sabitori/issues/55))。

  0.9.0 は declarative ランタイムだけを直した。`SceneApp` 側には仕組みごと
  無く、`about_to_wait` が**無条件に** `request_redraw` を出していた。しかも
  待ち方を指定していないので、描画 → `about_to_wait` → 描画 …… が上限無しに
  回る — `target_frame_interval` すら見ていない。使う側から降りる手段も無い。

  idle 実測 (どちらも M2 Max / macOS、release、窓は前面、6 秒/20 秒)。
  描画回数は `render_scene` を数える最小の `SceneApp`、CPU は
  `examples/scene_ui` — 別の計測なので出典ごとに分けてある:

  | | 描画回数 (6 秒) | CPU (20 秒平均) |
  |---|---|---|
  | v0.9.0 | 584 回 (≈97/秒) | **191.8%** |
  | 本変更 | **2 回** | **0.5%** |

  CPU が 100% を超えているのは誤記ではない。上限の無いループが主スレッドと
  wgpu の present を同時に焼くので、**何もしていない 3D の窓が 2 コア近くを
  持っていく**。declarative 側 (#53) の 69〜77% より悪い。

  **移行:** `render_scene` が自前の時計で絵を動かすなら
  [`is_animating`] を上書きする。3D 側の動き (回り続けるカメラ、粒子) は
  UI のイベントも `tick` の状態変化も伴わないので、名乗らないと**次の
  クリックまで scene ごと止まる**。一度きりの変化なら `poll_dirty`、
  窓ごと降りるなら `fn lazy_render(&self) -> bool { false }`。

  名乗った場合の実測は 6 秒で 651 回 (≈108/秒) — 既定の刻み 8ms 通り。

- **`run_scene` が [`target_frame_interval`] を尊重するようになった** (同 #55)。
  これまでは無視して回りっぱなしだったので、120Hz を超えて回っていた環境では
  上限が付く。上げ下げしたければ従来どおりこの口で指定する。

### Fixed

- **トラックパッドのピンチが `on_pinch*` に届いていなかった**
  ([#56](https://github.com/Mutafika/sabitori/issues/56))。

  `on_pinch_start` / `on_pinch` / `on_pinch_end` は `WindowEvent::Touch` の
  2 本目の指からしか生えておらず、`WindowEvent::PinchGesture` は
  declarative / `run_scene` のどちらも拾っていなかった。macOS のトラックパッドは
  `Touch` を一切出さないので、**タッチ画面を持たない機械 — つまり Mac の
  デスクトップ全部 — では 3 つとも一度も呼ばれない**。ROADMAP が
  「✅ ピンチジェスチャー」と言っている裏で、実機では動いていなかった。

  両ランタイムで `PinchGesture` を拾うようにした。winit が配るのは**増分**
  なので、`TrackpadPinch` で積んで**つまみ始めからの累積倍率**に直してから
  渡す — タッチ側の `dist / start_distance` と同じ規約なので、受け手は
  入力の出どころで場合分けしなくてよい。winit の doc が言うとおり `delta` は
  NaN で来ることがあるため、有限でない値は捨てる（積むと `scale` が NaN に
  固着してジェスチャが丸ごと死ぬ）。

  `PinchGesture` は中心を持たないので、`center_*` には**カーソル位置**を渡す。
  タッチ側の 2 指の中点とは出どころが違うが、拡大の軸としては実用上これが
  正しい（つまんだ先が寄ってくる）。2 本指タッチのピンチが走っている間と、
  タッチが主導権を持っている間 (`PrimaryInput::Touch`) は無視するので、
  二重には鳴らない。

  ⚠️ winit が `PinchGesture` を出すのは **macOS と iOS のみ**。Windows /
  Linux のトラックパッドには依然として届かない（winit 側の制約）。
  `DoubleTapGesture` / `RotationGesture` / `PanGesture` も未配線のままで、
  こちらは受け口となるトレイトメソッドから要るので別途。

- **`run_scene` の刻みが描画に相乗りしていた** (同 #55)。`tick` /
  スクロールのばね / style / presence / tooltip / ドラッグ / IME の反映が
  `RedrawRequested` の中に置かれていたので、**描画を止めると時間ごと止まる**。
  lazy を入れる前提として `about_to_wait` へ移し、描画とは独立に回るように
  した (declarative が #53 で取ったのと同じ形)。

- **`run_scene` で生マウスモーション (`on_raw_motion`) が刻みを無視して
  再描画を出していた**。ドラッグ中は 1000Hz 級で届くので、この経路だけ
  上限が外れる。無効化フラグを立てるだけにして、出す/出さないの判断は
  `about_to_wait` の 1 箇所に集めた。

### Internal

- ランタイムが持つアニメーター (スクロール / tooltip / ドラッグ / style /
  presence) の**進める側と名乗る側**を `runtime_shared` の 1 実装に寄せた。
  2 ランタイムに手で 2 回書かれていて、実際 `drag_manager` は scene_app 側
  だけ tick が無い時期がある。進めているのに名乗らないものが 1 つでもあると
  lazy_render がアニメーションの途中でループを park するので、両者が揃って
  いることをテストで固定した。

[`lazy_render`]: https://docs.rs/sabitori/latest/sabitori/trait.DeclarativeApp.html#method.lazy_render
[`is_animating`]: https://docs.rs/sabitori/latest/sabitori/trait.DeclarativeApp.html#method.is_animating
[`target_frame_interval`]: https://docs.rs/sabitori/latest/sabitori/trait.DeclarativeApp.html#method.target_frame_interval


## [0.9.0] - 2026-08-22

**何もしていない窓が 1 コアと GPU を焼くのをやめた版。**

`lazy_render` の既定を `true` にした。仕組み自体は 0.5.x から在って、上書きすれば
効いた — 問題は opt-in だったこと。repo 内の example 12 本を含め、**上書きして
いる実装は 1 つも無かった**。誰も取らない opt-in は既定が間違っている。

そして掘ると、既定を変えるだけでは済まなかった。描画判定が
`DeclarativeApp::is_animating()` を見ていない。「`tick` が自前の状態を進めるなら
上書きせよ」と doc に書いてある口を、肝心の判定が無視していた。**example 6 本は
既に正しく名乗っていたのに届いていなかった**ということで、`lazy_render` を
上書きしたアプリは正しく書いても画面が止まる状態だった。同じ穴が presence と
キャレット点滅にもあった。

つまり「焼き続ける既定」と「名乗っても止まる判定」が組で在って、片方だけ直すと
もう片方が牙を剥く関係だった。両方まとめて直してある。

### Changed（破壊的）

- **`DeclarativeApp::lazy_render` の既定が `false` → `true` になった**
  ([#53](https://github.com/Mutafika/sabitori/issues/53))。
  入力もアニメーションも無いフレームは描かれなくなる。

  これまでの既定 (`false`) は、**何もしていない窓が 1 コアと GPU の一部を
  焼き続ける**という意味だった。刻みの既定が 8ms (≈120Hz)、`present_mode` が
  取れれば `Immediate` なので、「毎秒 120 回、無条件に全部描き直す」が既定の
  構成になっていた。

  idle 実測 (どちらも M2 Max / macOS):

  | | CPU | GPU |
  |---|---|---|
  | 報告元のアプリ (#53) | 69〜77% → **0.3%** | 45% → **0** |
  | `examples/declarative` (release・20 秒・窓は端末の裏) | 5.6% → **0.3%** | — |

  絶対値の開きは、example が軽く窓が隠れていたぶん。向きと桁は一致している。

  仕組み自体は 0.5.x から在って、`lazy_render` を上書きすれば効いた。
  問題は opt-in だったこと — **repo 内の 12 本の example も含め、上書きして
  いる実装は 1 つも無かった**。誰も取らない opt-in は既定が間違っている。

  **移行:** `tick(dt)` で絵を動かすなら
  [`is_animating`](https://docs.rs/sabitori/latest/sabitori/trait.DeclarativeApp.html#method.is_animating)
  を上書きする (この口は前から在り、example 6 本は既に書いていた)。一度きりの
  変化なら `poll_dirty`。窓ごと降りたいなら `fn lazy_render(&self) -> bool { false }`
  で 0.8.0 までと同じ挙動に戻る。

  壊れ方が「操作したのに描き変わらない」という**目に見える形**になるのを取った。
  今までの壊れ方 — 黙って 1 コアと GPU を焼く — は、探しに行かない限り誰も
  気付かない。実際、過去に取った性能の実測値は全部その状態で取られていた。

### Fixed

- **`is_animating()` が lazy 判定から漏れていた**
  ([#53](https://github.com/Mutafika/sabitori/issues/53))。
  「`tick` が自前の状態を進めるなら上書きせよ」と doc に書いてある口を、
  肝心の描画判定が見ていなかった。`lazy_render` を上書きしたアプリは、
  正しく名乗っていても画面が止まる状態だった。

- **presence (入退場) アニメーションが lazy 判定から漏れていた**。
  `PresenceAnimator::has_animations()` は在ったのにランタイムが呼んでおらず、
  要素が出かかった/消えかかった姿で固まりうる。`settle` の打ち切り判定にも
  加えたので、Harness でも入退場が終わるまで回る。

- **キャレット点滅が lazy で止まる問題**。位相を進めるのはランタイム側
  (`advance`) なので、`view()` だけ書いたアプリには名乗る手段が無かった。
  「登録済みテキスト欄がフォーカス中」をランタイムが自分で見るようにした。
  収束しないので `settle` の打ち切り判定には**入れていない** — 入れると
  フォーカス中のテストが毎回上限まで回る。

### Notes

- `SceneApp` 側には仕組みごと無い (`about_to_wait` が無条件に
  `request_redraw`)。使う側から上書きする手段も無いので別途。

## [0.8.0] - 2026-08-22

報告された壊れ方を 6 件まとめて直した版。

**絵だけが出ない、静かに漏れる、テストから踏めない** — どれも「動作は全部正しいのに
一点だけ違う」形で、ログからは掴めなかったもの。画像だけの overlay が描かれず、
テクスチャが一度も解放されず、そしてその両方が **Harness からドラッグを最後まで
運べなかったせいでテストの外に居座っていた**。

3 つは繋がっている。overlay の件が実機で目視するまで見つからなかったのは、
`move_to` が `DragManager` を前に進めておらず、`drag_ghost` をテストから踏めな
かったから。今回そこも塞いだので、同じ区間はテストで固定されている。

### Added

- **`ViewContext::textures`** — 画像テクスチャの GPU 使用状況をアプリから見える
  ようにした ([#47](https://github.com/Mutafika/sabitori/issues/47))。
  `bytes` / `count` / `budget_bytes` / `evictions_total` / `evicted_last_frame`。

  長時間起動でだんだん様子がおかしくなる、という話を調べるとき、アプリ側からは
  自分がどれだけ抱えているかが全く見えなかった。窓の外から `ps -o rss` を
  サンプリングして症状の時刻と突き合わせる、という推測の域を出ない調べ方に
  なっていた。数字が 1 つ窓の中に出せれば「見れば分かる」に変わる。

  **`evicted_last_frame` が 0 でないまま続くなら、予算が 1 フレームぶんの
  working set より小さい。** 毎フレーム捨てては入れ直しているので、絵は正しく
  出たまま静かに遅くなる。追い出しは「今フレーム使われた鍵は捨てない」「収まらない
  時は超過を許す」と安全側に倒れているぶん、超過が常態化していることは外に出さないと
  分からない。

- **`ImageRenderer::replace_texture`** — 同じ鍵のままテクスチャの中身を入れ替える
  ([#50](https://github.com/Mutafika/sabitori/issues/50))。

  `ensure_texture` は既存の鍵で早期 return するので、「同じ物を指す鍵だが中身は
  変わった」を表す手段が鍵を変えることしかなかった。ファイルを指す画像なら鍵に
  更新時刻を混ぜることになり、作り直すたびに別テクスチャが増える。
  `drop_texture` → `ensure_texture` の 2 段でも同じだが、前半を書き忘れると
  **古い絵が出続ける** — 壊れずに間違う形になる。

- **`ImageRenderer::texture_stats`** — 上の統計を低レベル側から取る口。

- **`Harness::hovered_id`** — いまポインタの下にある要素の id
  ([#49](https://github.com/Mutafika/sabitori/issues/49))。`focused_id` と対称。

  「ホバーしても光らない」は**塗りが弱い**のか**追跡が死んでいる**のかに分かれる。
  これはその 2 つを分けるための口。アプリが `view()` の中で `ctx.hovered` を控えに
  書き写して読む手もあるが、それでは確かめているのがランタイムの状態ではなく
  アプリの控えになる。

- **`Harness::drag_info` / `Harness::dragging`** — 運搬中の状態を外から読む。
  上のドラッグ経路をテストで検査するために必要。

- **`DeclarativeApp::texture_budget_bytes`** — 画像テクスチャの GPU メモリ上限。
  既定 256 MiB。

- **`ImageRenderer` にテクスチャ寿命の制御を足した** — `drop_texture` /
  `retain_textures` / `clear_textures` / `set_texture_budget_bytes` /
  `texture_bytes` / `texture_count`。どれが要らないかをアプリが知っている場合に、
  予算に当たる前に自分で捨てられる。

- **`TextureBudget`** (`sabitori-gpu`) — 上記の帳簿。バイト数と最終使用世代だけを
  持ち wgpu には触らないので、追い出しの判断を GPU 無しで検査できる。

### Changed

- **破壊的**: `GpuRenderer::render_layered` と
  `GpuRenderer::render_scene_then_ui_layered` に `overlay_has_content: bool` が
  増えた。`UiDrawLists::is_empty()` を否定して渡せばよい。

### Fixed

- **画像だけ・文字だけの overlay が描かれなかった**
  ([#44](https://github.com/Mutafika/sabitori/issues/44))。

  `render_layered` の overlay パスが、その層の**矩形の数**で守られていた。
  だが矩形はレンダラ自身が描き、画像・リング・線・文字は callback 越しに描かれる。
  つまり「矩形が 0」と「描く物が無い」は別の問いで、前者で後者を代用していた。

  地を塗っていない `div` は矩形を出さないので、`drag_ghost` に画像を 1 枚置いた
  だけの層が**丸ごと落ちた**。しかも入力も hit region も callback も全部正しく
  動くので、「絵だけが出ない」という掴みにくい壊れ方をする。ツールチップと
  コンテキストメニューが無事だったのは、たまたま両方とも地を塗っていたから。

  `overlay_has_content` を受け取り、矩形が 0 でも中身があれば層を開く。
  この判定はレンダラ側では出せない — 描くのは opaque な `draw_fn` なので、
  呼び出し側が言うしかない。

  同じ形が `render_scene_then_ui_layered` にもあった（報告には無かった 2 箇所目）。

- **画像テクスチャが一度も解放されず、GPU メモリが単調に増えていた**
  ([#43](https://github.com/Mutafika/sabitori/issues/43))。

  `ImageRenderer` のテクスチャは入れる口しか無く、窓を閉じるまで残り続けた。
  画像を鍵で切り替えるアプリ — 一覧のサムネイルと原寸プレビュー、鍵に更新時刻を
  混ぜて作り直しを検知するような形 — では、画面から消えた画像も全部残る。
  数千枚をめくる使い方で GB 級に達し、戻らない。しかも **wgpu のエラーは既定で
  致命的**なので、限界での出方は「絵が出ない」ではなく**窓が落ちる**。

  バイト予算 (既定 256 MiB) と LRU を入れた。超えた分は最も長く使われていない
  物から捨て、再び描かれたら上げ直す。`ensure_texture` は毎フレーム元データごと
  呼ばれるので、**捨てても絵は欠けない**。

  枚数ではなくバイト数で測るのは、240px のサムネイルと 832×1216 の原寸で 1 枚
  あたり 18 倍違うため。枚数で切ると必ずどちらかに対してずれる。

  今フレーム使われた鍵は追い出さない。ここが緩むと、これから描く物を捨てては
  入れ直す往復が毎フレーム起きる。そのせいで予算に収まらない場合は超過を許す —
  1 フレームぶんの working set が予算を超えているということで、描画を壊すより
  マシだから。

- **Harness からドラッグを最後まで運べなかった**
  ([#48](https://github.com/Mutafika/sabitori/issues/48))。

  `Harness::move_to` はホバーの更新しかしておらず、`DragManager` を前に進めて
  いなかった。`DragManager` は 5px の閾値を `on_move` の中で見て `Pending` →
  `Active` に上げるので、**Harness からはドラッグが永遠に成立しない**。
  `press_at` → `move_to` → `release` と書いても「押しっぱなしで動かしただけ」で、
  `ctx.drag` は `None` のまま、`on_drop` も `drag_ghost` も呼ばれなかった。

  **[#44](https://github.com/Mutafika/sabitori/issues/44) がテストの外に居座って
  いたのはこれが理由。** `drag_ghost` を書いてもテストから踏めないので、固定できた
  のは「掴める物として組まれているか」と「`on_drop` が正しく動かすか」の両端だけ
  だった。真ん中は実機で目視するしかなく、そこで落ちていた。

  実機の `CursorMoved` の中身を `pointer_moved_to` として括り出し、ランタイムと
  Harness が同じ 1 本を通るようにした。片方にしか無い処理を作れなくするため —
  `tick` を `advance` に括り出したのと同じ理由
  ([#28](https://github.com/Mutafika/sabitori/issues/28))。

## [0.7.0] - 2026-08-21

書き換えたまま走らせ続けられるようにした版。

UI の実装は「1px ずらす・色を少し変える」を何百回も回す作業なのに、そのたびに
ビルドを待ち、起動し、目的の画面まで手で操作し直していた。`view()` は `&self` から
Element を組むだけの純粋関数で、状態は App 側の struct に載っている。**view だけを
差し替えれば状態を残したまま画面を作り直せる形に、最初からなっていた。**

同じ「一度しか問い合わせていなかった」問題が、サブウィンドウ側にもあった。
`extra_windows()` は主ウィンドウが上がるときの一度きりで、ディスプレイを挿し直した
アプリは、もう存在しない画面に向かって描き続けていた。

ホットリロードは実機で確認済み。3 回連続でパッチを当てる間、アプリの起動・GPU 初期化・
devserver 接続はいずれも 1 回のまま — プロセスは再起動しておらず、GPU サーフェスも
フォントアトラスも状態も保たれている。その検証で案内の誤りが 3 件出たので、同じ版で
直してある。

### Fixed

- **ホットリロードの起動コマンドが間違っていた。** 正しくは `dx serve --hot-patch`
  で、`--hotpatch` ではない。README ×2 / CHANGELOG / example / doc コメントの
  計 7 箇所を直した。実機で `dx` を通すまで気付けなかったもの。

- **同梱の `examples/hot_reload.rs` はホットリロードできない、と明記した。**
  `dx` が監視するのは各クレートの `src` / `tests` / `Cargo.toml` だけで、この
  リポジトリは example をワークスペース直下（どのクレートにも属さない場所）に
  置いている。README が案内していた `dx serve --example hot_reload` は、編集
  しても何も起きないコマンドだった。案内を「自分のクレートの `src/main.rs`
  に写して `dx serve`」に差し替え、example 側にも冒頭で断りを入れた。

- **速度の記述を実測に合わせた。** 「0.1〜0.3 秒」と書いていたが、M2 Max の実測は
  1 編集あたり 0.7〜1.0 秒（起動直後の 1 回目はパッチキャッシュを作るぶん遅い）。

### Changed

- **パッチが当たったことをログに出すようにした**（`hot-reload: パッチ適用`）。

  それまで成功時は無言で、警告が出ないことだけが手掛かりだった。「効いている」
  のか「自分宛てでないと判断して黙って捨てた」のかが区別できず、実機検証でも
  この 2 つを切り分けられなかった。宛先違いで捨てた場合も `debug` で pid を
  両方残す。

  併せて、当てるかどうかの判断を `patch_for` として `unsafe` から切り離した。
  当てないと決める経路が 4 本（別プロセス宛て / 宛先なし / jump table なし /
  別 variant）あり、どれも黙って `None` を返す。「dx はパッチを作ったのに画面が
  変わらない」はここで起きるので、7 本のテストで固定した。

### Added

- **サブウィンドウの集合を実行中に組み直せるようにした**
  （`DeclarativeApp::take_window_reconcile`、既定 `false`）。

  `extra_windows()` はこれまで、主ウィンドウが上がるときの一度しか問い合わせて
  いなかった。ウィンドウの配置を実行時に変わるもの — 端的には接続中の
  ディスプレイ — から導くアプリは、ケーブルを挿し直した瞬間から、もう存在しない
  画面に向かって描き続けることになる。

  アプリがフラグを立てると、ランタイムが `extra_windows()` を問い直し、生きて
  いるウィンドウ集合を宣言に合わせる。**同一性は key** で、位置ではない。既に
  ある key はその場で移動・リサイズされ（GPU サーフェスも、アプリが張った 3D
  シーンもそのまま）、消えた key の窓は閉じ、新しい key の窓が作られる。
  リストを並べ替えただけで作り直しが起きることはない。

  フラグは take-and-clear。毎フレーム問われるので、条件が続く限り `true` を
  返し続ける実装にすると毎フレーム組み直しが走る。

  判断部分は `plan_extras` として winit から切り離してある。ウィンドウを実際に
  動かす側は event loop と実機のディスプレイが要るが、「どれを閉じ、どれを
  使い回し、どれを作るか」はそれ無しで決まる。取り違えが起きるのはそちらなので、
  ヘッドレスに検査できる形にした。

  呼び出しは `advance` の**直後**で、中ではない。あちらは Harness と共有して
  いて（[#28](https://github.com/Mutafika/sabitori/issues/28)）、ヘッドレスには
  OS ウィンドウも event loop も無い。

- **Rust コードのホットリロード**（`feature = "hot-reload"`、既定 off）。
  `view()` を書き換えて保存すると、**アプリの状態を保ったまま**画面だけが更新される。
  走行中のプロセスに機械語パッチを当てる
  [subsecond](https://crates.io/crates/subsecond) を使い、起動は
  `dx serve --hot-patch`（パッチを作るのは Dioxus CLI 側）。

  UI 開発は「1px ずらす・色を少し変える」を何百回も回す作業で、そのたびに
  ビルド待ち → 起動 → 目的の画面まで手で操作、を通していた。`view()` は
  `&self` から Element を組むだけの純粋関数なので、ここを境界にすれば
  状態を残したまま差し替えられる。

  境界は `view()` / `overlay_view()` / `view_for()` の 3 箇所。状態を持つ struct の
  フィールドを足し引きするとメモリレイアウトが変わるため、そこは `dx` が
  フル再起動に落とす。ネイティブのみで、WASM は `trunk serve` のライブリロードを使う。

  受信部（`sabitori::hot_reload`）は自前実装にした。上流の `dioxus-devtools` にも
  同じ `connect_subsecond` があるが、VirtualDom へテンプレートを流すために
  `dioxus-core` と `dioxus-signals` を必ず連れてくる。Sabitori に VirtualDom は無く、
  要るのは devserver が流す jump table ひとつなので、WebSocket を直接読む 40 行に
  置き換えた。追加依存は subsecond / tungstenite / serde_json / dioxus-cli-config の
  4 本で、Dioxus 本体はツリーに入らない。

  subsecond は `debug_assertions` が有効なときだけ働く。release ビルドでは境界が
  素の呼び出しに畳まれるので、feature を立てたまま出荷しても実行時コストは無い。
  devserver が居なければ黙って無効になり、`cargo run` は今までどおり動く。

## [0.6.2] - 2026-08-20

テキスト欄が修飾キーを見ていなかったのを直した版。

⌥← / ⌘← / ⌥⌫ が全部「1 文字ぶん」だった。しかも `true` を返して消費していたので、
アプリが自分で実装することもできなかった。ついでに ⇧⌘A と ⌃Enter も欄が食っていて、
欄にフォーカスがある間だけアプリの独自ショートカットが死んでいた。

[0.6.1](#061---2026-08-20) の ⌘C / ⌘X とまったく同じ「主張はするが実務はしない」
構図が、同じ `match` の隣の arm に残っていたもの。

### Fixed

- **テキスト欄の ⌥← / ⌘← / ⌥⌫ が「1 文字ぶん」しか動かなかった**
  ([#35](https://github.com/Mutafika/sabitori/issues/35))。

  移動・削除の arm が `modifiers.shift` しか見ておらず、`alt` も `meta` も
  無視したうえで **`true` を返して消費していた**。素のキーの動作（1 文字ぶん）が
  起きるだけでなく、`true` なのでアプリが自分で実装することもできない — #33 と
  まったく同じ「主張はするが実務はしない」構図が、同じ `match` の隣の arm に
  残っていた。

  | | macOS | Windows / Linux |
  | --- | --- | --- |
  | 単語単位 | ⌥←→ / ⌥⌫ / ⌥⌦ | Ctrl+←→ / Ctrl+⌫ / Ctrl+⌦ |
  | 行頭・行末 | ⌘←→ / ⌘⌫ | Home / End |
  | 文書の端 | ⌘↑↓ | Ctrl+Home / Ctrl+End |
  | 段落の端 | ⌥↑↓ | — |

  ⇧ を足せば全部そのまま選択になる（移動が 1 本の `move_to` を通るので、
  「この操作だけ選択できない」が起きない）。

  **単語境界は文字種の変わり目**（空白 / 英数 / ひらがな / カタカナ / 漢字 /
  記号）で決める。日本語には単語を区切る空白が無いので、空白だけを境界にすると
  「今日は良い天気ですね」が丸ごと 1 単語になり、⌥← が Home と同じ動きになる。
  記号と空白は飛ばしてから塊を取る（`foo, bar` の ⌥→ が `,` に止まらない）。
  ⚠️ 形態素解析はしない — 「とひらがな」は 1 つの塊として扱う。

  **実装していない修飾キーの組み合わせは消費しない**（macOS の ⌃← など）。
  #33 で欄からクリップボードの arm を消したのと同じ規律を、移動・削除にも通した。

  同じ規律を **⌘A と Enter** にも通した。`Key::A if is_cmd` は余分な修飾キーを
  見ていなかったので **⇧⌘A / ⌥⌘A まで全選択で消費**していたし、複数行の Enter は
  `!is_cmd` しか見ていなかったので **⌃Enter / ⌥Enter を改行として消費**していた。
  どちらもアプリの独自ショートカットとしてごく普通に使われる組み合わせで、欄に
  フォーカスがある間だけそのバインドが死んでいた。改行にするのは素の Enter と
  ⇧Enter だけになった。

  「アプリが自分のショートカットに使える組み合わせ」をテストで固定してある
  (`the_field_leaves_app_shortcuts_alone` / `the_field_owns_its_own_editing_keys`)。
  文字キー・F キー・Tab・Escape は修飾キーが何であれ欄の担当ではない。

  ⚠️ macOS の **⌥ + 英字は文字が入る**（⌥K → `˚`）。これは OS の標準的な入力
  なので抑止していない。⌥ 単独をショートカットに使うと文字も一緒に入るので、
  ⌥⌘K のように ⌘ を足すこと。

  `numeric_input` と `color_picker` は `TextInputInner::on_key` に委譲している
  ので、同じ修正がそのまま効く。


## [0.6.1] - 2026-08-20

⌘C / ⌘X がテキスト欄で効かなかったのを直した版。

⌘C は無反応、⌘X は選択が消えるだけでクリップボードには何も入らない。切り取った
文字列がどこにも残らないので、戻す手段が無かった。原因は「消費を通知する行為
そのものが通知先を呼ばなくする」形になっていたこと — 欄は `true`（＝「意図を上に
知らせる」つもり）を返していたが、その `true` がランタイムの既定動作を止めていた。

### Fixed

- **⌘C / ⌘X がテキスト欄で効かなかった。⌘C は無反応、⌘X は選択が消えるだけで
  クリップボードには何も入らなかった**
  ([#33](https://github.com/Mutafika/sabitori/issues/33))。

  切り取った文字列がどこにも残らないので、**戻す手段が無かった**。

  原因は「消費を通知する行為そのものが通知先を呼ばなくする」形になっていたこと。
  欄はクリップボードに触れない（`sabitori-widgets` の依存は core / style / anim /
  input で、`arboard` は 1 階層上のランタイムにある）ので、実務は上に委ねるしか
  ない。ところが `on_key` の返り値は `bool` で、

  | 表したいこと | 値 |
  | --- | --- |
  | 自分で処理した、他は呼ぶな | `true` |
  | 自分と無関係、上へ流せ | `false` |
  | 担当は自分だが実務は上でやってくれ | **無い** |

  3 つ目が無い。そこで `true`（＝「意図を上に知らせる」つもり）を返していたが、
  `true` は #18 の仕組みでランタイムの既定動作を止めるので、**知らせたい相手が
  呼ばれなくなる**。⌘V は #20 で同じ罠を踏んで「主張しないことで委譲する」形に
  直っていたが、C と X はそのまま残っていた。

  欄からクリップボード操作の arm を消し、C・X・V を**ランタイムの 1 経路**に
  まとめた。対象の決め方も 3 つで揃っている:

  | フォーカス | 対象 |
  | --- | --- |
  | 登録済みの欄 | その欄の選択範囲 |
  | それ以外 | 画面の視覚選択（コピーのみ） |

  - `sabitori::clipboard::is_cut_shortcut` を追加
  - `TextInputState::selected_text()` / `cut_selection()` を追加（バイト範囲の
    切り出しを欄の中に閉じておくため。切り取りは「消した文字列を返す」だけで、
    クリップボードへ入れるのは呼び手）
  - 視覚選択に対する ⌘X は**何もしない**。読み取り専用の選択は消せないので、
    クリップボードにだけ入れて元が残る形にはしない（コピーを切り取りと名乗らせる
    ことになる）
  - **切り取りは「書けてから消す」。** `clipboard::write_text` が成否を返すように
    なった（`()` → `bool`）。順序が逆だと、クリップボードに書けない環境（wasm、
    arboard がハンドルを開けない環境）で **この issue の症状そのものが別の原因で
    復活する** — 消えたのにどこにも残らない

  ⚠️ `TextInputState::on_key` は **⌘/Ctrl + C / X を消費しなくなった**（`false` を
  返す）。自前のフィールド実装で `Key::C` / `Key::X` に `true` を返しているコードは
  同じ理由で直すこと（#20 の V と同じ）。


## [0.6.0] - 2026-08-17

wasm でフォントに足を取られるのをやめた版。

ブラウザにはシステムフォントが無い。それを忘れて `fonts()` を書かずに wasm へ
持っていくと、依存クレートの奥で `no default font found` が飛ぶ。native では
システムフォントが埋めてしまうので**再現しない** — 毎回、wasm に持っていって
初めて真っ白な画面が出る。

組み込みフォントを積んで、それを既定で**日本語込み**にした。`fonts()` を 1 行も
書かずに日本語 UI が wasm で出る。同じ穴が example にも空いていた
（`tui_gallery` が自分で描くカタカナを描けないフォント構成だった）ので、それも
潰して、再発を止めるテストを足してある。

### Added

- **wasm32 ビルドにフォールバックフォントを埋め込むようにした。既定は日本語込み
  (HackGen / 白源)。**
  ブラウザにはシステムフォントが無いので、`load_system_fonts()` は wasm では
  何も積まない。アプリが `DeclarativeApp::fonts()` を実装し忘れると、フォント DB が
  空のまま最初のシェープに入り、**cosmic-text の奥（`shape.rs:251` の
  `expect("no default font found")`）で panic する**。

  出てくるのは依存クレート内部の 1 行で、sabitori の名前も `fonts()` の名前も
  出ない。しかも native では system fonts があるので**再現しない** — wasm に
  持っていって初めて、真っ白な画面と読めないスタックトレースが出る。毎回
  同じ所で足を取られる形だった。

  wasm では常に 1 つ積んでおくことにした。`#[cfg(target_arch = "wasm32")]` で
  囲ってあるので **native のビルドにはバイト 1 つ入らない**（rlib をバイト単位で
  確認済み）。

  | feature | フォント | raw | gzip | 日本語 |
  |---|---|---|---|---|
  | `builtin-font-jp`（**既定**） | HackGen (白源) | 10.2MB | 4.9MB | **出る** |
  | `builtin-font-latin` | Hack | 302KB | 144KB | 豆腐 |

  既定を日本語込みにしたのは、**Latin だけの組み込みは「日本語を描かないアプリ」に
  最適化した既定**だから。sabitori で書く UI はまず日本語を出すので、その既定だと
  結局アプリ側が CJK フォントを積むことになり、組み込みの 302KB は**一度も字を
  描かないまま同梱される**。既定のままなら、wasm でも `fonts()` を 1 行も書かずに
  日本語 UI が出る。

  HackGen は**半角 2 文字が全角 1 文字にちょうど乗る**ので、罫線・日本語・英数字が
  同じ桁に揃う。ただし字形が Hack でも **advance は詰まっている**（0.602em →
  0.527em）ので、`-latin` から `-jp` へ切り替えると英数字は約 12% 細くなる。
  字形が同じでもレイアウトは同じにならない。

  アプリが渡したフォントは組み込みより**先**に当たるので、上書きは起きない。

  ```toml
  sabitori = "0.5"                                     # HackGen（日本語込み）
  sabitori = { version = "0.5", default-features = false,
               features = ["builtin-font-latin"] }     # Hack（軽い）
  sabitori = { version = "0.5", default-features = false }  # 組み込み無し
  ```

  切り替え口は facade に 1 つだけ置いてある（ワークスペースの依存宣言を継承する側は
  `default-features = false` を上書きできないため）。Cargo の feature は加算的で
  排他にできないので、両方立っていれば `-jp` が勝つ。

- `TextShaper::has_fonts()` — フォントが 1 つでも読み込まれているか。ホストが
  起動時に確かめて自前の案内を出したいとき用。

- **`TextShaper::with_fonts_only()` / `missing_glyphs()`** — 「wasm と同じ条件を
  native で作って、自分の `fonts()` が自分の UI の文字を全部持っているか確かめる」
  ための 2 つ。

  ```rust
  let mut s = TextShaper::with_fonts_only("ja", &my_app.fonts());
  assert!(s.missing_glyphs("設定を保存", shape).is_empty());
  ```

  native にはシステムフォントがあるので、`fonts()` に日本語フォントを入れ忘れても
  **画面はふつうに日本語で出る** — OS が拾ってしまうため。足りないことに気づくのは
  wasm に持っていった時で、そこには何も無いから日本語だけが一斉に豆腐になる。
  `with_fonts_only` はその条件を native で再現する。`missing_glyphs` が
  グリフ ID で見ているのは、**豆腐にも幅があるから** — 測って 0 でないことを
  確かめても、字が出ているかは分からない。

### Fixed

- **`examples/tui_gallery.rs` が、自分で描くカタカナを描けないフォント構成だった。**
  Hack (Latin のみ) を 2 つ積んだきりで、カタカナはシステムフォント任せ。native では
  OS が拾うので画面はふつうに出るが、**wasm に持っていくとカタカナ 20 種が全部
  豆腐になる**。HackGen (白源) へ差し替えた。

  字形は Hack のままだが **advance は詰まっている**（0.602em → 0.527em）ので、
  英数字は約 12% 細く出る。その代わり**半角 2 文字が全角 1 文字にちょうど乗る**ので、
  罫線・日本語・英数字が同じ桁に揃う。Hack + システム日本語フォントの組み合わせでは
  この保証が無く、枠の中の日本語が 1 文字ずつずれていく。TUI を名乗る以上こちらが正しい。

  `crates/sabitori-text/tests/example_fonts.rs` を追加した。`fonts()` を実装している
  example について、**wasm と同じ条件**（システムフォント無し、その example が
  `include_bytes!` した物だけ）を native で作り、ソースの文字列リテラルに出てくる
  日本語が全部描けるかを見る。同じ抜けが次の example で再発しても、ここで止まる。
  抽出が壊れて「0 件検査して合格」に化けないよう、対象数の下限と抽出そのものの
  テストも付けてある。

  なお `tui_demo.rs` は Latin と罫線素片しか描いていないので Hack のまま。

- **フォントが 0 個のときの落ち方**。cosmic-text の `no default font found` は
  診断としては正しいが、**どこに何を書けば直るのかが書いていない**。シェープに
  入る手前で止めて、`fonts()` に書く内容そのものを出すようにした。落ちること自体は
  変わらない（フォントが無ければ描けない）。変えたのは、依存クレート内部の 1 行から
  「直し方」へ、読む場所を寄せたところ。`measure_text` と折り返し系クエリ
  （`caret_pos` / `offset_at` / `range_rects`）の両方が同じ入口を通る。

## [0.5.1] - 2026-08-15

`desired_focus` を「テストできる」状態にした版。

`0.5.0` が潰したのと同じ形 —「宣言は通るが実際には届かない」— が、
ランタイムと `Harness` の境目に残っていた。実機で動く経路とテストが通る経路が
別々に書かれていると、片方だけが正しいことに誰も気づけない。

### Fixed

- **`desired_focus()` が `Harness` からは一度も適用されなかった**
  ([#28](https://github.com/Mutafika/sabitori/issues/28))。反映の 5 行が
  declarative ランタイムの `about_to_wait` と `scene_app` の `RedrawRequested`
  に**手で 2 回**書かれていて、`AppState` には入っていなかった。そのため
  `desired_focus` を実装したアプリをテストに載せると、**フォーカスは一度も動かない**。
  実機では動くのでテストだけが落ちる。しかも `h.focused_id()` は `None` のままで
  `unrouted_text_inputs()` にも出ない（フォーカス中の欄が無いので「行き場を失った欄」
  ですらない）ため、**何が起きていないのかがテスト側から見えなかった**。

  回避するにはテストで `h.click(<欄の id>)` を挟むしかないが、それは
  `desired_focus` を通らない経路なので、そのテストは実機の挙動を検証していない。
  つまり**この API を検証する手段が無かった**。

  判断を `runtime_shared::apply_desired_focus` に 1 本化し、3 経路
  （declarative / scene_app / `Harness`）が同じ実装を通るようにした。
  [#19](https://github.com/Mutafika/sabitori/issues/19) で `advance` を括り出したのと
  同じ穴が、その 1 行下に取り残されていた形。

  適用位置も動いた。以前は「tick の直後」だったが、いまは `build_frame` の頭
  （と `advance` の中）なので、**掴んだその同じフレームの `ctx.focused` にもう出ている**。
  ポップアップが開いた最初の描画からフォーカス枠が光る。

- **`Harness` の `capture()` がツリーの変化に追随しなかった**。`wants_pointer` は
  「いまのマウス位置の下に UI があるか」なので、マウスが動かなくても**ツリーが変われば
  答えが変わる**（パネルを閉じた瞬間がそれ）。ランタイムは毎 tick 押し直していたが
  `Harness` にその経路が無く、消費側は古い答えを見ていた。上と同じ形の穴で、上を
  直す過程で見つかった。`commit_build` の直後に押し直すようにしたので、3 経路とも揃う。

## [0.5.0] - 2026-08-14

CSS にあって sabitori に無かったものを埋めた版。前半はレイアウト（grid ほか）、
後半は折り返す複数行テキスト欄。

**`0.4.0` とは逆方向の作業。** あちらは「宣言はあるが実際には届かない」を潰す回
だったが、こちらは純粋な機能不足を埋める回。ただし埋める過程で「黙って効かない」
が 10 件出てきたので、結局同じ話に戻っている。

象徴的なのが README で、`readme_examples.rs` は `0.4.0` で「README のコードが
今の API で通ること」を見るために足したのに、**README から逐語で写していなかった**
ので見ていなかった。逐語化して初めて、コード例が 3 箇所コンパイルできない /
動かないことが分かった。

### Added

土台が既に持っているのに変換層で捨てていたものを通した。

taffy 0.7 は grid も `align-self` も `aspect-ratio` も実装済みなのに、
`convert_to_taffy_style` が `display: Flex` を決め打ちし、対応するフィールドを
書いていなかった。cosmic-text も `Align` と `Style::Italic` を持っていた。
つまり**依存クレートは出来ていて、繋いでいなかった**だけ。

- **grid レイアウト** — `Display::Grid`、`Track` / `TrackSize` / `GridPlacement` /
  `GridAutoFlow`。

  ```rust
  grid()
      .grid_cols([Track::px(240.0), Track::fr(1.0)])   // サイドバー + 本文
      .gap(12.0)
      .children([sidebar, main])

  grid()
      .grid_cols(Track::repeat(3, Track::fr(1.0)))
      .children([header.col_span(3), a, b, c])
  ```

  `Track` は CSS の `minmax(min, max)` そのままの対。`Track::px` / `pct` / `fr` /
  `auto` / `min_content` / `max_content` / `minmax` / `repeat` で作る。`fr` の下限が
  `Auto` なのは CSS の `1fr` と同じ（中身より小さくならない）。

  `auto-fill` / `auto-fit` は未対応 — 本数は呼び出し側が決める。

  これが無かったので、列を揃えるレイアウトは flex の `grow` に読み替えるしかなく、
  `TableColumn::{flex, fixed}` はその穴埋めとして存在している。

- **`align_self` / `justify_self`** — `.self_start()` / `.self_center()` /
  `.self_end()` / `.self_stretch()` / `.align_self(..)`。

  親の `align_items` から**子 1 個だけ**外れられる。これが無かったので、例外に
  したい子を別の入れ物で包んで逃がすしかなく、木が 1 段深くなっていた。

- **`align_content` / `justify_items`** — 折り返した**行そのもの**の配り方。
  `wrap()` した入れ物と grid で効く。

- **`aspect_ratio`** — `.aspect(16.0 / 9.0)`。片方の辺から比でもう片方が決まる。

  **交差軸が stretch だと効かない**（決まった辺が 2 つあれば比の出番が無い、CSS と
  同じ）。`flex_col` の中で高さから幅を出したいなら `.self_start()` を併記する。

- **`AlignItems::Baseline`** — フォントサイズの違う文字を横に並べたときに、箱の中心
  ではなくベースラインで揃える。

- **`text_align`** — `.text_center()` / `.text_right()` / `.text_align(..)`。
  `TextAlign::{Start, Center, End, Justify}`。

  **折り返しが起きて、かつ要素に幅があるときだけ効く。** `flex_col` の既定
  （`align_items: stretch`）ではテキストが親幅まで伸びるのでそのまま効くが、
  `flex_row` の中では中身なりの幅しか無く、揃える余白が生まれない。

- **`italic`** — `.italic()`。face に斜体が無ければ cosmic-text が傾けて代用する。
  和文フォントは斜体を持たないのが普通なので、日本語はほぼ合成斜体になる。

- **`z_index`** — `.z(5)`。兄弟の中での重なり順で、大きいほど手前。描画順と
  クリック順の**両方**が動く。

  **同じ親を持つ兄弟の中でしか効かない**（CSS の重なり文脈と同じ）。実装は
  「兄弟を安定ソートして部分木ごと入れ替える」で、出来上がったコマンド列を後から
  並べ替えてはいない — `PushClip` / `PopClip` の対応が崩れ、持ち上げた子が親の
  クリップの外に描かれてしまうため。木を飛び越えたいなら従来どおり `.overlay()`。

- **`text_area` — 折り返す複数行のテキスト欄。**

  0.4.0 のテキスト欄は 1 行専用だった。 Enter は素通り、 貼り付けは改行を空白に
  潰し、 キャレットは `y = 0` に固定。 「キャレットはあるか」への答えが
  「あるが 1 行だけ」だったので足した。

  ```rust
  text_area(ctx, "memo", &self.memo, &TextInputStyle::default_dark(), 6)
  ```

  状態の型は [`TextInputState`] のままで、 配線が要らないのも同じ。

  | | `text_input` | `text_area` |
  |---|---|---|
  | Enter | アプリへ流す | 改行を入れる |
  | 貼り付け | 改行を空白に潰す | 改行を保つ (`\r\n` は `\n` に均す) |
  | ↑ ↓ | アプリへ流す | **視覚行**を 1 つ移動 |
  | Home / End | 文字列の先頭 / 末尾 | **視覚行**の先頭 / 末尾 |

  ↑↓ が「視覚行」なのが要点。 論理行 (`\n` 区切り) で動かすと、 折り返した長い
  段落の中で 1 回押しただけで段落ごと飛ぶ。 ↑↓ を続けている間は桁を保つので、
  短い行を通過しても元の位置に戻る。

- **折り返しを考慮した計測** — `TextMeasure` に 3 つ足した。

  - `caret_pos(text, offset, shape) -> CaretPos` — 折り返し後の `(x, y, 行番号)`
  - `offset_at(text, point, shape) -> usize` — 座標 → バイト添字 (クリック用)
  - `range_rects(text, range, shape) -> Vec<Rect>` — **視覚行ごと**の矩形

  引数は `TextShape` に束ねた。 `ViewContext` からも同名で呼べる。

  **既定実装は置いていない。** 「1 行目の x だけ返す」ような既定を置くと、
  折り返した瞬間に黙って嘘の座標を返す実装が出来上がる (キャレットが 1 行目に
  貼り付いたまま、 クリックした場所と違う位置にカーソルが飛ぶ)。 実装しないと
  コンパイルが通らないので、 各ホストが「実フォントで測る」か「等幅で概算する」
  かを必ず 1 回考えることになる。 概算が要るホストのために
  `build::approx_caret` を用意してあるが、 **明示的に呼ばないと使われない**。

  cosmic-text の `LayoutGlyph::start` は**論理行の中での**添字で、 文字列全体の
  添字ではない。 1 行しか無いうちは同じ値なので気づかないが、 改行を入れた瞬間に
  2 行目以降が全部 0 起点に戻る。 変換はここで吸収している。

- **選択範囲を描くようになった。** `TextInputStyle::selection`。

  0.4.0 まで選択は state に持っているだけで**一度も描かれていなかった** —
  Shift+→ で範囲は伸びるのに画面は何も変わらない、 という状態だった。
  `text_input` / `text_area` の両方に効く。

- **クリックした場所にキャレットが行くようになった。** 従来はフォーカスが移る
  だけでカーソルは動かなかった。

- **`TextInputStyle::default_dark()` / `default_light()` / `Default`。**

  **README が最初から `TextInputStyle::default_dark()` を書いていたのに、
  その関数は存在しなかった。** `readme_examples.rs` が README を逐語で写さず
  スタイルを自前に構築していたので、 「README のコードが通ること」を見ている
  つもりで見ていなかった。 関数を足し、 テストを逐語に直した。

### Fixed

- **README のコード例が 3 箇所コンパイルできない / 動かなかった。**

  `readme_examples.rs` は「README のコードが今の API で通ること」を見るために
  0.4.0 で足したが、 **README から逐語で写していなかった**ので見ていなかった。
  逐語化したら 3 件出た。

  - `TextInputStyle::default_dark()` — README が最初から書いていたのに存在しない
  - テキスト入力の例 — `struct App { name: TextInputState }` と書きながら
    `self.saved` を触っていて、そもそもコンパイルできない
  - テスト節 — `h.click("save")` の**後**に `h.text("hello")` していた。 打鍵は
    フォーカス中の要素へ行くので、 保存ボタンに打っていたことになる。 例が
    主張する `Some("hello")` にはならず `Some("")` になる

  `readme_examples.rs` は **README のブロックをそのまま貼る**形に作り替えた。
  貼れない形のブロック (単発の式が並んでいるだけ等) は README 側を `let` 束縛に
  直してある — 読者がコピペして動かないなら、 それはドキュメントとして壊れている。

  輪はテスト 2 本で閉じてある。

  - `every_readme_block_appears_here_verbatim` — README の rust ブロックが 1 つ
    残らずテストファイルに逐語で入っていること。 README を直してテストを直し
    忘れると落ちる
  - `the_japanese_readme_carries_the_same_code` — 日本語版のコードが英語版と
    構造として一致すること (コメントは落とし、 文字列リテラルの中身は伏せて
    比べるので、 ラベルの訳し分けは通る)

- **`text_area` の中身が箱の高さに潰れ、 見えている行数を超えたぶんが黙って
  消えていた。** ビューポートが既定の row 方向だったので、 `align_items: stretch`
  が中身の高さを箱に合わせていた。 中身が箱ぴったりになれば overflow は起きず、
  スクロールも成立しない。 縦並びにして縮まないようにして解消。

- **キャレットが箱の外に出ても追いかけていなかった。** 見えている行数を超えて
  打った瞬間にキャレットが下に消えていた。 欄がスクロール先を要求し、 ランタイム
  がビューポートへ適用するようにした (アプリが `scroll_intents` を書く必要は無い)。

- **変換中に選択範囲が無関係な場所に塗られていた。** 選択は確定テキストに対する
  バイト位置だが、 描画時に測る文字列には変換中の文字が割り込んでいる。 変換中は
  塗らないようにした (選択そのものは残す — 確定時に置き換わるのが正しい)。

- **貼り付け / IME 確定が、 保留中のクリック位置を無効にしていなかった。**
  クリックの着地点は実測が要るので次のフレームまで持ち越されるが、 その間に
  文字列が変わると、 押した場所とは無関係な位置にカーソルが飛ぶ。

- **フォーカスがキャレットに 1 フレーム遅れて届いていた。** ランタイムが欄に
  フォーカス状態を書き込むのは `view()` が終わって登録リストを受け取った後
  なので、 欄が読む値は必ず 1 フレーム古かった。 欄を押してからキャレットが
  出るまでと、 枠線の色が変わるまでが 1 フレーム遅れていた。 今フレームの
  `ctx.focused` から取るようにして解消。

- **`caret_rect` を削除。** `pub` だったが `sabitori-widgets` の `lib.rs` に
  出ていなかったので、 **追加した 0.4.0 の時点からクレート外に届いていなかった**
  (`dead_code` 警告として出ていた)。 用途だった `ime_cursor_area` の計算は
  0.4.0 でランタイムが自動でやるようになっており、 自前実装が要る場合は
  `ctx.caret_pos()` の方が正確。

### Changed

- **`Typography` にフィールドが 2 つ増えた** (`italic` / `align`)。構造体リテラルで
  組んでいる箇所は `..Typography::default()` を足すこと。
- **`AlignItems` に `Baseline` が増えた**。`AlignItems` を網羅マッチしている箇所は
  腕の追加が要る（repo 内では `sabitori-layout` が該当し、コンパイルエラーで
  止まった）。
- **`HitRegion::element_index` は「ペイント順」の深さ優先添字**になった。`z_index` を
  書いた兄弟が居ると元のツリー順とずれる。
- **`TextInputStyle` に `selection` が増えた**。構造体リテラルで組んでいる箇所は
  フィールドの追加が要る（`TextInputStyle::default_dark()` を使えば不要）。
- **`Harness` のテキスト計測スタブが `\n` を数えるようになった**。 従来は改行を
  無視して常に 1 行ぶんの高さを返しており、 論理行を数える `caret_pos` と食い違って
  いた（「キャレットは 8 行目にあるのに箱は 1 行ぶんの高さ」という現実には
  起こり得ない状態でテストが回る）。 折り返しは依然として模さない。
- **`TextMeasure` に必須メソッドが 3 つ増えた**。自前の計測器を持つホストは実装が
  要る（等幅でよければ `build::approx_caret` に委譲できる）。

### Notes

**足さなかったもの**と理由:

- **`display: none`** — 宣言的に組む以上「隠す」は要素を出さないことで書けて、
  そちらの方がレイアウト計算ごと消える。`if cond { children.push(x) }`。
- **`position: sticky`** — スクロール位置に応じた再配置が要るので、レイアウト層
  だけでは閉じない。ランタイム側の作業。

## [0.4.0] - 2026-08-14

フレームワーク全体を見直して挙げた [#14〜#22](https://github.com/Mutafika/sabitori/issues)
と、その後の 2 巡目レビューで出た構造的な穴を潰す破壊的変更ラウンド。旧 API は
`#[deprecated]` を挟まず削除し、代わりに移行手順をここに残してある。

**2 巡目で出たもの。** 1 巡目でランタイムの契約は直ったが、その上の層——ウィジェット・
example・README——が古いモデルを教えたままだった。機構が正しくても、消費側が読む場所に
それが書いてなければ症状は減らない。widget crate は「`view()` から使える宣言的なもの」と
「画面座標を渡す retained なもの」の 2 系統に割れており、後者は `Element` を返さないので
`view()` から組み込めず、repo 内の使用箇所も 0 だった。旗艦 example の `filer` は
テストされていない手動スクロールを教えていた。README は `0.1.0` のままだった。

**背景。** 立て続けに来た issue を分類したら、純粋な機能不足は 1 件だけで、残りは
すべて「core は持っているのに消費側に届かない」「doc と実装が食い違う」だった。しかも
全部**黙って**落ちる — コンパイルは通り、パニックもせず、ただ何も起きない。個々を
潰すより、**そういう状態を作れなくする**方に投資した版。

象徴的なのは #17 で、`InputEvent` に variant を足すと 3 ランタイムすべてが
コンパイルエラーで止まるようにした。その直後の #20（ペースト実装）で実際に発火し、
配線漏れの余地なく全箇所を通ることになった。

### Added
- **入力イベントの配線漏れをコンパイルエラーで止める仕組み**
  ([#17](https://github.com/Mutafika/sabitori/issues/17))。

  sabitori はイベント処理を共有しない 3 つのランタイム（`DeclarativeApp` /
  `SceneApp` / `SabitoriApp`）を持ち、配線は 1 つずつ手で書かれている。その結果
  「core は持っているのにランタイムが配らない」事故が繰り返し起きていた
  （[#1](https://github.com/Mutafika/sabitori/issues/1) /
  [#3](https://github.com/Mutafika/sabitori/issues/3) /
  [#12](https://github.com/Mutafika/sabitori/issues/12)）。#12 に至っては、その修正作業の
  中で `sabitori-window` が新 variant を `_ => {}` で握り潰す**同型のバグを作っている**。

  - **`InputEventKind`** — `InputEvent` からペイロードを落とした種別。値を持たないので
    `match` の腕として並べられる。`InputEventKind::ALL` で全種別を舐められる。
  - **`InputEvent::kind()`** — 「全 variant を知っている唯一の場所」。`InputEvent` に
    variant を足すとまずここが壊れる。
  - **`Delivery`** — 1 種別をアプリへどう扱うかの宣言。`ToApp` / `FocusedOnly` /
    `Internal(理由)` / `NotProduced(理由)`。
  - **`input_delivery(kind) -> Delivery`** — 3 ランタイムそれぞれに追加。
    `sabitori::declarative` / `sabitori::scene_app` / `sabitori_window` の各モジュール。
    `InputEventKind` に対する**網羅マッチ**なので、種別が増えると 3 つとも
    コンパイルエラーになり、「配る / 内部で消費する / 発行しない」の判断を必ず通る。

  検証済み: `InputEvent` に variant を 1 つ足すと**計 6 箇所**（`kind()`、
  `sabitori-window` の配信表とポインタ match 2 つ、`declarative` と `scene_app` の
  配信表）がコンパイルエラーになる。

  宣言はドキュメントでもある。「このランタイムで `InputEvent::ImeEnabled` は来るのか」
  を表 1 つで確認できる。実際にこの作業でランタイム間の差が 2 件見つかっており、
  事実として宣言に書き出したうえで
  [#22](https://github.com/Mutafika/sabitori/issues/22) に切り出した。

- **`ViewContext` に実フォント計測を追加**
  ([#15](https://github.com/Mutafika/sabitori/issues/15))。

  ```rust
  ctx.caret_x(&self.input.text, self.input.cursor_pos, 14.0, false) // キャレットの x 位置
  ctx.text_width("ラベル", 14.0, false)                             // 1 行の幅
  ctx.measure(text, size, bold, monospace, family)                  // 太字・書体指定つき
  ```

  それまで `view()` の中でアプリが触れる計測手段は `ViewContext::mono_advance`
  （等幅 1 セルぶんの送り）**だけ**だった。等幅なら `index * mono_advance` で
  キャレット位置を出せるが、**プロポーショナル書体では計算する方法が存在しなかった**。
  `sabitori_core::forms::text_input` が `cursor_pos_px` を受け取って無視していたのは、
  呼び出し側が正しい値を作れなかったから。

  `caret_x` は `byte_offset` が文字境界の途中でも panic せず、直前の境界まで戻る
  （日本語のテキスト欄はカーソルが 3 バイト単位で動くので、1 バイトのずれで落ちる
  API では使えない）。

  精度の注記: 実装は `text[..byte_offset]` を単独で整形して幅を取る。合字やカーニングが
  境界をまたぐ場合、全体を整形してクラスタ送りを足すのとは 1px 未満ずれ得る。

### Changed（破壊的）
- **`text_input` を 1 本に統合し、`sabitori_core::forms::text_input`
  (`form_text_input`) を削除**
  ([#16](https://github.com/Mutafika/sabitori/issues/16))。

  テキスト欄の実装が 2 つあり、**どちらも不完全**だった:

  | | preedit（変換中） | キャレット |
  |---|---|---|
  | `sabitori_widgets::text_input` | 出る | **描画コードが無かった** |
  | `form_text_input` | 出ない | 描くが**常に文末** |

  後者が `cursor_pos_px` を受け取って無視していたのは、呼び出し側に幅を測る手段が
  無かったから（#15）。それが通ったので統合した。新しい `text_input` は:

  - 確定済みテキスト + 変換中の文字を合成して表示（`preedit` 色で範囲を示す）
  - **キャレットを正しい位置に描く**。変換中は preedit の**中**を指す
  - 点滅する。ただし**変換中は点滅を止める**（編集位置を見失わないため）

  ```rust
  // 旧（11 引数、キャレット位置は 0 をベタ書きするしかなかった）
  form_text_input(id, &display, is_placeholder, cursor_visible, 0.0, focused,
                  text_color, placeholder_color, bg, border, focus_border)
  // 新
  text_input(ctx, id, &self.name, &style)
  ```

  `TextInputStyle` に `focus_border` / `caret` / `preedit`（いずれも `Option`）が
  増えた。`ime_cursor_area` に渡す矩形は `caret_rect(ctx, origin, state, style)` で
  作れる（返さないと**変換候補が画面左上に出る**）。

- **アクセシビリティの意味層**（`Role` / `label` / `heading`）
  ([#21](https://github.com/Mutafika/sabitori/issues/21))。

  ```rust
  div().role(Role::Button).label("閉じる").on_click(|| {})
  div().heading(2).label("設定")
  ```

  `HitRegion` に `role` / `label` / `heading_level` が載り、**役割やラベルだけを
  持つ要素**（クリックもフォーカスもしない見出しや画像）も `hit_regions` に出る
  ようになった。`button()` と `text_input` は既定で役割を名乗る。

  ⚠️ **これだけでは VoiceOver / NVDA からはまだ空の窓に見える。** `accesskit`
  への接続は入っていない（#25）。残りは `accesskit_winit` のアダプタの
  ライフサイクル依存で、スクリーンリーダの実機確認なしに「入った」と言えないため
  意味層で区切った。素材（id / 矩形 / role / label / focusable）はここで揃っている。

- **ペーストが動くようになった / コピーが全プラットフォーム対応になった**
  ([#20](https://github.com/Mutafika/sabitori/issues/20))。

  **ペーストはどのプラットフォームにも実装が無かった。** `TextInputState` に
  `Key::V if is_cmd` の受け口と「実際のペーストテキストは CharInput か ImeCommit
  で届く」というコメントだけがあり、**クリップボードを読むコードが repo に
  存在しなかった**ので何も届かなかった。コピーも macOS 専用（`pbcopy`
  サブプロセス）で、他は `let _ = text;` と捨てていた。

  - `InputEvent::Paste { text }` を追加。`CharInput` の連打ではなく **1 操作 =
    1 イベント**（undo の単位や IME の状態と噛み合わせられるように）
  - `sabitori::clipboard`（`read_text` / `write_text` / ショートカット判定）を
    追加。`arboard` で macOS / Windows / Linux を 1 本に
  - `TextInputState::on_paste` — 選択を置換し、複数行は空白に均す（単一行の欄なので）
  - `macos_drag::copy_text_to_clipboard` を削除（`clipboard::write_text` に統合）

  wasm は `navigator.clipboard` が非同期なので未対応（`read_text` は `None`）。

  ⚠️ `TextInputState::on_key` は **Cmd/Ctrl+V を消費しなくなった**（`false` を
  返す）。消費するとランタイムの既定動作＝クリップボード読みが #18 の仕組みで
  止まり、ペーストが永久に起きない。自前のフィールド実装で `Key::V` に `true` を
  返しているコードは同じ理由で直すこと。

  この variant 追加で **#17 の仕組みが実際に発火した** — `InputEvent` に
  `Paste` を足した瞬間、3 ランタイムすべてがコンパイルエラーで止まり、配線の
  判断を全箇所で通ることになった。

- **`sabitori::testing` — アプリの回帰テストを窓も GPU も無しで書ける**
  ([#19](https://github.com/Mutafika/sabitori/issues/19))。

  ```rust
  let mut h = Harness::new(MyApp::default(), 800.0, 600.0);
  h.frame();
  h.click("save");
  assert!(h.app().saved);
  ```

  ランタイムはヘッドレスでフレームを回せる作りだったのに、その入口が
  `#[cfg(test)]` の中に閉じていた。実際 #1 / #3 / #12 / #14 は**全部「人間が手で
  動かして気づいた」**で見つかっている。いずれも見た目に異常が出ない
  「黙って効かない」タイプで、手動確認では見落としやすい。

  `frame` / `click` / `click_at` / `press_at` / `release` / `key` / `text` /
  `scroll` / `move_to` と、`app` / `capture` / `focused_id` / `rect_of` /
  `visible_ids` / `scroll_y`。テキスト計測はスタブ（1 文字 = `font_size * 0.5`）
  なので、ピクセル値そのものの assert には向かない。

  そのために winit の match に埋まっていたポインタ処理を
  `press_primary` / `release_primary` に切り出した。

- **`TextInputState` が `Default` を実装した**
  ([#19](https://github.com/Mutafika/sabitori/issues/19))。アプリの state 構造体に
  `#[derive(Default)]` を付けたままテキスト欄を持てなかった。ハーネスの使用感を
  外から確かめている最中に判明。

### Changed（破壊的・続き）
- **レイアウト基本型の二重定義を解消した**
  ([#24](https://github.com/Mutafika/sabitori/issues/24))。

  `sabitori-core::element` と `sabitori-style::props` が、**同じ名前の型を 9 個
  別々に定義**していた（`AlignItems` / `BoxShadow` / `Dimension` /
  `EdgeDimensions` / `FlexDirection` / `FlexWrap` / `JustifyContent` /
  `Overflow` / `Position`）。ファサードは style 側だけを名前付きで出していたので:

  ```rust
  use sabitori::{div, Overflow};
  div().overflow(Overflow::Scroll);
  // error: expected `sabitori::element::Overflow`, found `sabitori::Overflow`
  ```

  **エラーの 2 つの名前がほぼ同じに見える**ので、踏むとコンパイラを疑うレベルで
  混乱する。`sabitori::Px` は core 側、`sabitori::Dimension::Px` は style 側という
  食い違いもあった。

  構造も `Default` も同一で、差は style 側にだけ `Serialize` / `Deserialize` が
  付いていた点だけだった（YAML テーマ用）。core にその derive を足したうえで
  **style 側の定義を削除**し、core の 1 組に統合した（`props.rs` は 227 → 116 行）。

  `StyleProps` を組むコードと `Element` を組むコードが**同じ型を共有する**ように
  なったので、書き分けは不要。`tests/facade.rs` の
  `layout_types_are_shared_between_element_and_style_props` が一本化を固定している。

- **`SceneApp` だけ IME の届き方が違った**
  ([#22](https://github.com/Mutafika/sabitori/issues/22))。`ImeEnabled` を
  組み立てておらず、preedit / commit も `on_focused_input` にしか渡していなかった。
  **フォーカス中の要素が無いと変換中の文字がどこにも届かない**ので、ターミナルの
  ような「フォーカス要素は無いが IME 入力は受ける」アプリが `SceneApp` では
  書けなかった。`DeclarativeApp` と同じ形に揃えた。

  この差は #17 で入れた配信表が炙り出したもので、揃えたことで
  `known_ime_divergence_between_declarative_and_scene_app` が**設計どおり落ちた**
  （差が消えたことに気づくための仕掛け）。2 ランタイムの全種別一致を固定する
  テストに差し替えてある。

- **`on_input` の戻り値が効くようになった（既定動作の抑止）**
  ([#18](https://github.com/Mutafika/sabitori/issues/18))。doc は "Return true if
  handled" と言っていたのに、**呼び出し 15 箇所すべてが戻り値を捨てていた**。
  `true` を返しても Tab のフォーカス移動も Escape のフォーカス解除も走る、という
  状態で、独自キーバインドを持つアプリが書けなかった。

  `true` を返すと止まるもの:
  - Tab / Shift+Tab のフォーカス移動
  - Escape のフォーカス解除
  - Cmd/Ctrl+C による選択テキストのコピー
  - 「コピー以外のキーで選択を解除する」挙動

  ⚠️ **配信順が変わった。** 既定動作を抑止するには、アプリが先に見る必要がある。
  そのため Tab / Escape を `on_input` で受け取った時点では**まだフォーカスが
  動いていない**（以前は動いた後だった）。移動後の状態は直後の `on_ui_capture`
  で届く。フォーカス移動後の状態を `on_input` の中で読んでいたコードは要確認。

- **キャレットの点滅を `TextInputState` に寄せた**
  ([#16](https://github.com/Mutafika/sabitori/issues/16))。点滅を
  `FocusManager` / `TextInputState` / `TextInput` が別々に数えていて、どれを見れば
  いいのか決まっていなかった。`TextInputState::tick(dt)` / `cursor_visible()` /
  `caret_byte_offset()` が正になり、`FocusManager` の同名 API は各フィールドへ
  委譲する（`FocusManager` 利用側の書き換えは不要）。

  単一フィールドのアプリは `DeclarativeApp::tick` で `self.name.tick(dt)` を
  呼ぶこと。呼ばないとキャレットが点滅しない（表示はされる）。

- **`ViewContext` にライフタイム引数が付いた** (`ViewContext<'a>`)
  ([#15](https://github.com/Mutafika/sabitori/issues/15))。計測器を借用で持つため。
  `fn view(&self, ctx: &ViewContext) -> Element` はライフタイム省略で通るので、
  **既存の実装は書き換え不要**。`ViewContext` を構造体フィールドに保持している場合
  だけ `ViewContext<'_>` の記述が要る。

- **`.overflow_scroll()` と `.scroll_offset(x, y)` を削除し、`.scroll(id)` と
  `.scroll_manual(x, y)` に分けた**
  ([#14](https://github.com/Mutafika/sabitori/issues/14))。

  スクロールには最初から 2 つのモデル（位置をランタイムが持つ／アプリが持つ）が
  あったのに、データ上は区別が無かった。`ElementStyle` に `scroll_owner:
  ScrollOwner` を足して明示する。

  ```rust
  // 旧
  div().id("rows").flex_1().overflow_scroll().children(rows)
  // 新 — 位置はランタイムが持つ。id はその状態のキー
  div().scroll("rows").flex_1().children(rows)

  // 旧
  div().overflow_scroll().scroll_offset(0.0, self.y).children(rows)
  // 新 — 位置はアプリが持つ。ランタイムは触らない
  div().scroll_manual(0.0, self.y).children(rows)
  ```

  `.scroll(id)` が **id を引数で要求する**のは、それがスクロール状態のキーだから。
  `id` はこの要素の `.id()` そのもので、`on_click` のルーティングと共用になる。

  `.overflow(Overflow::Scroll)` は生の逃げ道として残るが、**ランタイム管理には
  乗らない**（キーが無いので状態を引けない）。スクロールさせたいなら上の 2 つを使う。

### Fixed
- **役割だけを持つ要素がクリックを飲み込んでいた**
  ([#21](https://github.com/Mutafika/sabitori/issues/21) の副作用)。
  `.role()` / `.label()` を持つ要素も `hit_regions` に出すようにした結果、
  **id もハンドラも持たない意味だけの子が手前に居ると、id を持つ親のクリックが
  一切通らなくなっていた**。0.4.0 の宣言版 `table` でセルに `Role::Cell` を
  書き足した瞬間に行が押せなくなり発覚。コンパイルも通るし警告も出ない。

  `HitRegion::is_interactive()` を足し、ポインタを解決する側が意味だけの領域を
  透過するようにした（`hit_region_at` / `wants_pointer` / declarative と scene の
  マウス押下・タッチ押下、計 6 箇所）。

- **`testing::Harness` に時間が無かった**
  ([#19](https://github.com/Mutafika/sabitori/issues/19) の穴)。すべての tick
  （アプリの `tick`、スクロールのばね・慣性、tooltip の遅延、drag、style /
  presence）が `about_to_wait` にベタ書きで、Harness からは 1 つも回せなかった。
  そのため**ばねで動くものはテストすると必ず「動かない」ように見えた** —
  とくに `scroll_intents()` は `smooth_scroll_to`（目標を置くだけ）なので、
  実機では動くのにテストでは 1px も動かない。`AppState::advance(dt)` /
  `is_animating()` に括り出し、ランタイムと Harness が同じ実装を通るようにした。

- **`VirtualList` が可視範囲をウィンドウ高さから計算していた**。`ctx.height` は
  ウィンドウの高さであって、リストを置いた入れ物の高さではない。サイドパネルに
  入れると実際の 3〜4 倍の行を作った上に、スクロールすると下端で行が尽きた。
  `ctx.visible_range(id, item_height)` に寄せた。

- **`TreeView` の開閉が label 一致だった**。木を舐めて最初に label が一致した
  ノードを開閉していたので、同じ名前のノードが 2 つあると**別のノードが開いた**。
  展開位置の添字で辿る形に直した。

- **`sabitori-window` のポインタ `match` が網羅でなかった**
  ([#17](https://github.com/Mutafika/sabitori/issues/17))。`process_event` /
  `inject_event` の `_ => {}` を廃止し、無視する種別も明示的に並べた。#12 で
  `ModifiersChanged` が app へ一度も届かなかったのがこの穴で、当時はマージ前
  レビューでしか捕まらなかった。

- **`EmbeddedRunner::inject_event` が `PointerCancelled` を処理していなかった**
  ([#17](https://github.com/Mutafika/sabitori/issues/17))。`process_event` 側には
  最初からある腕が注入経路には無く、`_ => {}` が隠していた。ホストが cancel を
  注入すると押下ノードが解除されず、**以後ずっと押されたまま**になる。網羅マッチに
  した結果あらわれた実バグ。

- **手動スクロールが事実上存在しなかった**
  ([#14](https://github.com/Mutafika/sabitori/issues/14))。ランタイムは
  `Overflow::Scroll` の要素を**全部**管理対象にし、アプリが渡したオフセットを
  毎フレーム上書きしていた（初回フレームでは `ScrollView` の初期値 0）。id を
  付けなければ避けられる、ということも無く、**id が無ければツリー上の位置から
  合成されて管理対象になった**。

  同梱コンポーネントが 2 つこれを踏んでいた:
  - `sabitori_core::tui::scroll_container` — 呼び出し側から `scroll_y` を受け取る
    API なのに、その値は一度も効いていなかった
  - `examples/tui_gallery.rs` — `ensure_sidebar_visible()` が書く値が毎フレーム
    捨てられていた（完全な死にコード）。管理モード + `scroll_intents` に直した

- **ツリーの形が変わるとスクロール位置が飛んだ**
  ([#14](https://github.com/Mutafika/sabitori/issues/14))。id を省いたときに合成
  していた `__scroll:0.2.1` は子インデックス由来で、**兄弟が 1 つ増減しただけで
  別 id** になった。条件付きレンダリングでヘッダが出入りすると別の状態を引き、
  位置が 0 に戻る。「エラーは出ないのに、ある条件のときだけスクロールが巻き戻る」
  という掴みにくい症状になっていた。`.scroll(id)` が安定した名前を要求するので、
  位置依存の合成そのものを廃止した。

- **`SceneApp` がスクロール処理を逐語コピーで持っていた**
  ([#14](https://github.com/Mutafika/sabitori/issues/14))。`patch_scroll_offsets`
  と `apply_scroll_measures` の複製を削除し、`declarative` と同じ
  `scroll_sync` の関数を呼ぶようにした。片方だけ直す事故の温床だった。

### Added（クリック処理をその場に書く）

- **`Element::click(ctx, id, handler)`** — 押されたときにアプリをどう変えるかを、
  押される要素のところに書く。

  ```rust
  div().click(ctx, "save", |app: &mut App| app.saved = true)
  ```

  従来は `.id("save")` を置いて `DeclarativeApp::on_click` で文字列を突き合わせて
  いた。 id を書く場所と受ける場所が離れていて、 型が繋いでいない:

  ```rust
  fn view(..) { div().id("save") }
  fn on_click(&mut self, id: &str) {
      if id == "sav" { self.saved = true; }   // ← タイプミス
  }
  ```

  **これはコンパイルが通り、 押しても何も起きない。** このラウンドで潰し続けた
  のとまったく同じ形の失敗が、 いちばん中心の経路に残っていた。 `click` なら
  文字列が 1 回しか出てこないので、 **食い違う場所が存在しない**。

  動的な一覧では添字を**捕まえる**。 id から切り出して `parse` する必要が無い:

  ```rust
  div().click(ctx, format!("row-{i}"), move |app: &mut App| app.selected = Some(i))
  ```

  仕組みはテキスト入力と同じ登録方式。 `ViewContext::register_action` に
  `Rc<dyn Fn(&mut dyn Any)>` を積み、 ランタイムがクリック時に降ろして呼ぶ。
  `downcast` は `click` の中だけで、 アプリ側には出てこない。

  **従来の `on_click(id)` はそのまま動く** (こちらが先に走り、 その後で呼ばれる)。
  既存のコードを書き換える必要は無い。 動的に振り分けたい場合の口としても残る。

- `DeclarativeApp` に `'static` 境界が付いた。 ハンドラが `&mut dyn Any` 経由で
  アプリ本体に降りるため。 アプリはランタイムが所有するので実質的な制約は無いが、
  借用を持つアプリ型はコンパイルエラーになる。

### Changed（破壊的・テキスト入力の配線を廃止）

- **`text_input` を `view()` に置くだけで動くようにした。** それが配線の全部。

  0.4.0 の途中まで、 `text_input(ctx, "name", ..)` を置いても**それだけでは
  動かなかった**。 別途 `on_focused_input` / `tick` / `ime_cursor_area` の 3 つを
  実装して橋渡しする必要があり、 忘れると **フォーカスは入って枠も光るのに
  打った文字がどこにも行かない**。 コンパイルは通り、 パニックもせず、 ただ何も
  起きない。 このラウンドが潰してきたのとまったく同じ形の失敗が、 いちばん
  よく使うウィジェットに残っていた。

  ```rust
  // これで全部。 他に書くことは無い。
  fn view(&self, ctx: &ViewContext) -> Element {
      text_input(ctx, "name", &self.name, &TextInputStyle::default_dark())
  }
  ```

  仕組み: `ViewContext` に登録の口 (`register_managed` /
  [`Managed`](https://docs.rs/sabitori-core)) を足し、 `text_input` が組み立て
  のときに自分を登録する。 ランタイムは登録された欄へ**アプリより先に**入力を
  配り、 毎フレーム tick し、 フォーカス状態を反映し、 IME 変換候補の位置も
  算出する。 **書き忘れる場所が存在しない。**

  型消しは core 側 (`Managed` は `as_any` だけ) — 中身は widgets、 イベント型は
  input にあり、 どちらも core に依存しているので、 core が知ると循環するため。

- **`TextInputState` が共有ハンドルになった** (`Rc<RefCell<..>>`)。
  `view(&self)` は不変借用なので、 ランタイムがそこへ書き込むには内部可変性が
  要る。 公開フィールドはアクセサに変わる:

  | 前 | 後 |
  |---|---|
  | `state.text` | `state.text()` / `state.set_text(..)` |
  | `state.focused` | `state.is_focused()` |
  | `state.cursor_pos` | `state.cursor_pos()` |
  | `state.preedit.is_active()` | `state.is_composing()` |
  | `state.on_focused_input(e)` / `on_char` / `on_key` | 不要 (ランタイムが呼ぶ) |

  標準の操作で足りない場合は `with(..)` / `with_mut(..)` で中身
  (`TextInputInner`) を借りられる。 `Clone` は同じ欄を指す (複製しない)。

- **`Harness` に IME 操作を追加**: `ime_preedit(text, cursor)` / `ime_commit(text)` /
  `ime_enabled()`。 日本語入力はこのフレームワークの主用途なのに、 テストから
  変換を再現する手段が無かった。

- **自作のテキスト欄には検出器が残る**。 `Role::TextInput` を名乗る要素に
  フォーカスがあるのに打鍵を誰も消費しなかったら `log::warn!` を 1 回。
  テストからは `Harness::unrouted_text_inputs()` で見える。 `text_input` を
  使う限りこの状況は起きない。

### Changed（破壊的・ウィジェット層）

- **`view()` から使えない retained ウィジェットを削除した**。`new(x, y, w, h)` や
  `new(bounds: Rect)` に画面座標を渡し、`hit_test(point)` で自分で当たり判定をする
  一群。`Element` を返さないので宣言的ツリーには組み込めず、examples・他 crate
  合わせて**使用箇所は 0** だった（grep のヒットは全部コメントと文字列リテラル）。
  それでいて README は「20 widgets」の一部として数えていた。

  | 消えたもの | 代わり |
  |---|---|
  | `Button` / `ButtonStyle` / `ButtonVariant` | `element::button()` |
  | `Card` / `CardStyle` | `div()` + `.bg()` / `.rounded()` / `.shadow_md()` |
  | `Tabs` / `TabStyle` | `forms::segment_control()` |
  | `Dropdown` | `DropdownState` + `DropdownStyle` |
  | `TextInput`（`bounds: Rect` を持つ方） | `text_input()` + `TextInputState` |

  `DropdownStyle` は残る（宣言版 `select` が使う）。定義は `select.rs` へ移した。

- **`Table` / `SplitPane` を宣言版に作り直した**。宣言的な等価物が無かったので
  削除では穴が開く。列幅は taffy、当たり判定は id、スクロールは `.scroll(id)` が
  持つので、widget 側に幾何演算は 1 行も要らない。

  ```rust
  table(ctx, "files", &self.files, &TableStyle::default_dark())
  split_pane(ctx, "main", &self.split, &style, sidebar, editor)
  tree_view(ctx, "tree", &self.tree, &TreeViewStyle::default_dark())
  ```

  `table` / `tree_view` / `virtual_list` は `ctx.visible_range()` で行を仮想化し、
  上下に spacer を積む。10 万行でも作る Element は viewport ぶんだけで、
  スクロール量は実データと一致する。

- **Element を返す入口の命名を統一した**。`view()` / `bar()` / `build()` /
  `render()` / `trigger()` / `to_element()` と 6 通りあり、ウィジェットごとに
  ソースを読まないと分からなかった。**`snake_case` の自由関数で、第 1 引数が
  `&ViewContext`、第 2 引数が `id`** に統一（`core::forms` と同じ形）。

- **`VirtualList::build` から `scroll_y` 引数を落とした**。出どころが doc に
  書かれておらず、素直に書くと 0 のまま動かなかった。位置はランタイムが持つ。

- **`Role` に表と木の役割を追加**: `Table` / `Row` / `Cell` / `ColumnHeader` /
  `Tree` / `TreeItem`。`Cursor` に `ResizeNs`（上下分割の仕切り）。どちらも
  網羅マッチを壊すので、下流で `match` している箇所はコンパイルエラーになる。

- **`core::forms` の 8 コントロールと宣言的ウィジェットに `.role()` / `.label()`
  を付けた**。#21 で仕組みは入れたのに使っていたのは `text_input` だけで、
  ウィジェットで組んだアプリの意味ツリーは実質空だった。

- **`Harness::tick(dt)` / `settle()` / `settle_for(n)` を追加**。ばねで動くものを
  テストするのに要る（上の Fixed 参照）。

### Changed（example と doc）

- **`examples/filer.rs` を runtime 管理スクロールへ移した**。旗艦 example が
  `ScrollView` を自前で持ち、`first = scroll_y / ROW_H` で自前に仮想化し、
  スクロールバーも `mt(top_offset)` も `on_scroll` 転送も `tick` も手書き
  していた——つまり**#14 で直してテストもある `.scroll(id)` ではない方**を
  教えていた。list / grid 両モードを `.scroll(FILE_SCROLL_ID)` へ。
  `Tab` から `ScrollView` フィールドが消え、content_height の手計算も不要に
  なった（レイアウトが測る）。

- **README を全面的に書き直した**。`0.1.0` と書いてあり、`.scroll()` も
  `testing::Harness` も role もクリップボードも——**0.4.0 で足したものが 1 つも
  書かれていなかった**。「よく間違える 4 つ」（スクロール / テキスト入力と IME /
  フォーカスとキーボード / テスト）を追加し、それぞれ正解を 1 つだけ示す形にした。

- **README のコード例をコンパイル検査で固定した**
  (`crates/sabitori/tests/readme_examples.rs`)。API を壊すと落ちるので、README を
  直し忘れてマージすることが無くなる。

- **ウィジェットをランタイム越しに動かすテストを追加した**
  (`crates/sabitori/tests/widgets_through_runtime.rs`)。依存の向きが
  `sabitori → sabitori-widgets` なので widget crate からは `Harness` に手が
  届かず、それまでの widget テストは全部「関数を直接呼んで戻り値を見る」単体
  テストだった。`table` / `tree_view` / `virtual_list` / `tooltip` / `panel` /
  `modal` はテスト 0 件。**この経路を通した瞬間に実バグが 1 件出た**（上の
  「役割だけを持つ要素が…」）。

### 移行

**`.overflow_scroll()` / `.scroll_offset()` を使っている箇所はコンパイルエラーに
なる。** 上の Changed の対応表のとおり書き換える。判断基準は 1 つだけ:

| スクロール位置を持つのは | 書き方 |
|---|---|
| ランタイム（ホイール・慣性・バウンス込み。プログラム的な移動は `scroll_intents`） | `.scroll(id)` |
| アプリ（`on_scroll_xy` を自前で実装し、値を自分で進める） | `.scroll_manual(x, y)` |

迷ったら `.scroll(id)` が正解。`.scroll_manual` は仮想リストのように「行の描画自体を
オフセットから決める」実装向け。

**`form_text_input` を使っている箇所もコンパイルエラーになる。** 引数 11 個を渡す
代わりに、`TextInputState` を持って `text_input(ctx, id, &state, &style)` を呼ぶ。
状態を持っていない場合は `TextInputState::new(placeholder)` を作り、
`DeclarativeApp::on_focused_input` で `state.on_focused_input(ev)` に流す。

⚠️ `.overflow_scroll()` を消すと rustc は `.overflow` を候補に挙げるが、**それは
違う**（管理対象にならない生の逃げ道）。`.overflow()` の doc に誘導を入れてあるが、
補完に釣られないよう注意。

`sabitori::*` の glob に `Delivery` / `InputEventKind` / `ScrollOwner` が増えるので、
下流に同名の型があれば衝突する（その場合は明示 import で回避）。

**retained ウィジェットを使っている箇所はコンパイルエラーになる。** 上の対応表の
とおり置き換える。いずれも `Element` を返さない型だったので、`view()` の中に
書いていたということは無いはず（書けなかった）。自前で矩形を計算して描いていた
場合は、宣言版に寄せると幾何計算がまるごと不要になる。

**`Role` と `Cursor` に variant が増えた。** 下流で網羅 `match` している箇所は
腕を足すこと。`_ =>` で受けていれば影響なし。

**テキスト欄の手動配線は削除する。** `on_focused_input` / `tick` /
`ime_cursor_area` に書いていたテキスト欄への橋渡しは不要になった。 残していても
二重処理にはならない (登録済みの欄はランタイムが先に消費する) が、 死にコード
なので消してよい。 `state.text` などの公開フィールドはコンパイルエラーになるので、
上の対応表のとおりアクセサに置き換える。

**`Harness` でばねを使う挙動をテストしている場合、`settle()` を足す。**
`frame()` は時間を進めない（意図的にそうしてある——テストは決定的であるべきなので）。
`scroll_intents` や慣性スクロールを見るテストは `h.frame(); h.settle();` の形にする。

## [0.3.21] - 2026-08-12

修飾キーの変化を観測できるようにした版。「⇧を押している間だけ」効かせる操作
（直交スナップ、比率固定、追加選択）が書けるようになる。

### Added
- **`InputEvent::ModifiersChanged(Modifiers)`**
  ([#12](https://github.com/Mutafika/sabitori/issues/12))。修飾キーの状態が変わった時に
  **変化後**の値が届く。ポインタが止まっていても届くので、「⇧を押した瞬間にゴム紐を
  直交へ折る」のような、動きを伴わない切り替えもこれで書ける。3 ランタイム
  （`DeclarativeApp` / `SceneApp` / `SabitoriApp`）すべてから配られる。

- **`InputEvent::PointerMoved` に `modifiers` が載った**
  ([#12](https://github.com/Mutafika/sabitori/issues/12))。`PointerPressed` /
  `PointerReleased` と揃えた。動いている最中の状態が取れないと、ゴム紐が追従している
  間に効かない。

### Fixed
- **`DeclarativeApp` / `SceneApp` がマウス移動で `PointerMoved` を出していなかった。**
  `InputEvent::PointerMoved` の doc は "For mouse, fires for both hover and drag" と
  言っているのに、この 2 ランタイムは**タッチ分しか出していなかった**（`SabitoriApp`
  は出していた）。マウスの移動でも出すようにした。

  これが無いと、上の `modifiers` を `PointerMoved` に載せてもマウス操作では一度も
  届かない — 仕組みだけ足しても症状が消えない形だった。

### Changed
- **`InputEvent::KeyInput.modifiers` は修飾キー自身のイベントでは「変化前」の値**
  である旨を doc に明記した。macOS の winit は `flagsChanged:` で `KeyboardInput` を
  先に、`ModifiersChanged` を後に積む（`platform_impl/macos/view.rs` の
  `update_modifiers` で確認）ので、⇧の押下イベントは `shift: false` を、解放イベントは
  `shift: true` を載せて届く。**挙動は変えていない** — 直すには winit のキュー順に
  手を入れる必要があり、`ModifiersChanged` を見る方が素直なため。

  修飾キー**以外**のキーでは正しい値が載る（マウスイベントも同様に正しい。winit が
  `update_modifiers` を先に呼ぶため）。

  ⚠️ **破壊的変更**: `PointerMoved` に `modifiers` が増え、`InputEvent` に variant が
  1 つ増えた。構築側と、全 variant / 全フィールドを列挙している `match` は修正が要る
  （`..` や `_ =>` で受けているなら無傷）。

## [0.3.20] - 2026-08-11

macOS で非アクティブ窓の 1 クリック目が届くようになった版。

### Fixed
- **macOS で非アクティブな窓への最初のクリックが content に届かない**。winit の
  既定が `acceptsFirstMouse = false` なので、他アプリ（Finder 等）から戻った
  1 クリック目が「窓を前面に出すだけ」で吸われていた。ダッシュボード系は他窓と
  行き来しながら操作するため、「押しても効かない」として実害が出る。
  `run_declarative` の窓生成で `WindowAttributesExtMacOS::with_accepts_first_mouse(true)`
  を渡すようにした。

## [0.3.19] - 2026-08-11

Windows でリンクが通るようになった版。

### Fixed
- **Windows (MSVC) で `sabitori-widgets` を含む実行ファイルがリンクできない**
  ([#11](https://github.com/Mutafika/sabitori/pull/11))。

  ```
  error LNK2019: unresolved external symbol localtime_s
    referenced in function sabitori_widgets::file_browser::format_modified
  ```

  `file_browser::local_utc_offset` の Windows 分岐が `time` / `localtime_s` /
  `_mkgmtime` を `extern "C"` で名指していた。**この 3 つは UCRT が輸出している
  関数ではない** — `<time.h>` の中で `__inline` ラッパとして定義されていて、
  `_USE_32BIT_TIME_T` に応じて 32/64bit 版へ振り分けているだけ。C から呼ぶと
  ラッパが呼び出し側に展開されるので通るが、Rust から名指すとリンカが一度も
  生成されていないシンボルを探しに行って落ちる。

  輸出されている `_time64` / `_localtime64_s` / `_mkgmtime64` を名指すようにした。
  接尾辞を明示したので、`time_t` が下で使っている `i64` に固定される副次効果もある。

  **リンク時にしか出ない**ので Mac と Linux のビルドは緑のまま通る。そのため、
  Windows 分岐の綴りをソースから検査するテストを足してある（どのホストでも走る）。

## [0.3.18] - 2026-08-10

tooltip がカーソルと重ならなくなり、窓の外へ伸びなくなった版。

### Fixed
- **tooltip がカーソルの矢印と重なって文頭が読めない**
  ([#9](https://github.com/Mutafika/sabitori/issues/9))。`tooltip_popup` の位置が
  `y + 14` / `x + 0` で、矢印はホットスポットが先端（左上）で本体が右下へ伸びるため、
  14pt では矢印が箱の上辺に乗る。しかも横のずらしが 0 なので、`p_px(8)` の内側にある
  **文頭がちょうど矢印の真下**に来ていた。いちばん読みたい所が読めない。

  カーソルの当たり判定ぶん `(14, 20)` 逃がして右下に出すようにした（各 OS の慣行）。
  doc コメントは "appears above the cursor" と書いてあって実装と食い違っていたので、
  実装（下）に合わせて書き直した。上に出すには箱の高さが要るが、`tooltip_popup` は
  高さを計算していなかったため。

- **窓の端で tooltip が画面外へ伸びる**
  ([#9](https://github.com/Mutafika/sabitori/issues/9))。`est_w` は最大 360pt あるのに
  位置にクランプが無く、右端の要素にホバーすると箱が窓の外へ出ていた（下端も同じ）。

  はみ出す側では位置を返すようにした — 右が足りなければカーソルの左へ、下が
  足りなければカーソルの**上**へ回し、それでも入らなければ縁で止める。高さは幅と
  同じく内容から推定する（多め側に倒してあるので、返す判断は早めに出る）。

  ⚠️ **破壊的変更**: `tooltip_popup` に `viewport_w` / `viewport_h` が増えた
  （`text, x, y, viewport_w, viewport_h, bg, text_color, border`）。「はみ出すか」を
  知っているのは窓の寸法を持つ側だけなので、消費側では直せない類の変更。
  runtime 経由（`.tooltip()`）で使っているなら影響は無い。

## [0.3.17] - 2026-08-10

コントラストを toolkit 側で計算できるようにした版。「この地の上でこの色は読めるか」に
`Color` が答えられるようになり、消費側が手書きで持っていた実測の対応表が要らなくなる。

### Added
- **`Color::luminance()` / `contrast_ratio()` / `over()` / `readable_on()`**
  ([#7](https://github.com/Mutafika/sabitori/issues/7))。WCAG 2.x の相対輝度と
  コントラスト比、source-over 合成、そして「地の上で基準を満たすまで最小限だけ寄せた色」。

  ```rust
  let fg = accent.readable_on(theme.bg, 4.5);          // 足りていれば素通し
  let on_paper = veil.with_alpha(0.85).over(paper);    // 下に別の絵がある時
  assert!(on_paper.contrast_ratio(paper) >= 4.5);
  ```

  ⚠️ **`Color` は linear 保持なので、輝度にガンマ戻しは要らない。** hex から手で
  計算するコードが `((c+0.055)/1.055).powf(2.4)` を挟むのは出発点が sRGB 符号化値
  だからで、`Color` に対して同じことをすると二重に戻る（`#808080` の輝度が 0.216 では
  なく 0.041 になる）。移植する時はここを落とすこと。

  成分は `[0, 1]` に丸めてから計算する。バネ補間は行き過ぎるので、アニメーション中の
  色は一時的に範囲外の成分を持ちうる。画面に出るのは丸めた後の色なので、比もそちらに
  合わせる（でないと 21 を超える）。

  ⚠️ **`over()` は線形空間で合成する。** サーフェスが sRGB でハードウェアが
  デコード/エンコードするため、ブレンドは線形値の上で起きる — つまりこの計算が
  実際に画面へ出る色になる。**hex を 0–255 のまま混ぜた手計算とは違う値が出る**:

  | 混ぜ方 | 黒を α0.5 で白に | `#1a1b26` を α0.85 で白に |
  |---|---|---|
  | sRGB 空間（手計算） | `#808080` / 3.98:1 | `#3c3d47` / 10.74:1 |
  | 線形空間（実際の描画） | `#BCBCBC` / 1.91:1 | `#6f6f71` / **5.01:1** |

  濃く敷いた地ほど差が大きい。手計算で「十分暗い」と見積もった覆いが、実際には
  その半分以下しか効いていないことがある。

### Fixed
- **プリセットのコントラスト検査を追加した**（`AppTheme` の 5 つすべて）。
  主文字はどのプリセットのどの面の上でも本文コントラスト (4.5) を満たすことを保証する。

  検査を入れて分かった**既知の弱点**: 選択行の上の副文字は、5 つ中 4 つで本文
  コントラストに届かない（midnight 3.86 / tokyo_night 3.68 / catppuccin 3.35 /
  dracula 3.83、nord のみ 5.46）。パレットを動かすとアプリの見た目が変わるので、
  今回は UI 部品の下限 (3.0) を割らないことの保証に留めてある。

## [0.3.16] - 2026-08-10

v0.3.15 で入れた `scale` の取りこぼしを 2 件塞いだ版。どちらも「画面 px と
レイアウト px を混ぜた」形の取り違えで、scale が 1.0 のままなら踏まない。

### Fixed
- **scale されたコンテナのクリップ枠が余計に食い込む。** クリップの content box を
  出すとき、`rect` は画面 px なのに padding を**素の px のまま引いて**いた。
  0.5 に縮んだ 100px・padding 10px のコンテナなら、正しくは `50 - 5*2 = 40` の枠が
  `50 - 10*2 = 30` になり、中身が余計に欠ける。padding も scale してから引くようにした。

- **scale 下でスクロールのクランプが壊れる。** `ScrollMeasure` の `content_*` は
  taffy のレイアウト px、`scroll_y` もレイアウト px なのに、`viewport_*` だけを
  画面 px で報告していた。縮んだパネルの中のスクロールが「まだ余地があるのに止まる」
  形になる。viewport もレイアウト px に揃えた。

  どちらも `.scaled()` か、hover / press の scale（**v0.3.15 から `button()` が既定で
  持つ**）が効いている要素の中でだけ起きる。

## [0.3.15] - 2026-08-10

押下の手応えが出る版。`.active()` / `.pressable()` が `DeclarativeApp` の上で
黙って無視されていたのを直し、その過程で「誰にも読まれていなかった」`scale` を
描画経路に通した。

### Fixed
- **`.active()` / `.pressable()` が `DeclarativeApp` で効かない**
  ([#3](https://github.com/Mutafika/sabitori/issues/3))。runtime に押されている要素を
  追う状態が無く、`Element::active_style` を読む所が declarative 経路に一つも
  無かった。コンパイルは通り hover は効くので、**押下だけが黙って無視される**
  — 消費側からは「書き方を間違えた」のか「効かない」のか区別が付かなかった。

  `pressed_id` を持ち、押下でカーソル下の要素を覚え、解放・キャンセル・ウィンドウ外
  への離脱で消す。`active_style` は hover の**後**に畳むので押下が hover に勝つ
  （`NodeStyle::effective_style` と同じ規約）。タッチでも同じく効く。

- **`StateStyle::scale` が誰にも読まれていなかった**
  ([#3](https://github.com/Mutafika/sabitori/issues/3))。`ElementStyle` に `scale`
  フィールドが無く、declarative でも scene でも参照されていなかったため、
  `.hover(|s| s.scale(1.1))` も `.active(|s| s.scale(0.95))` も無反応だった。

  つまり `pressable()`（中身が `scale` + hover bg）は **cursor と hover の bg しか
  効いていなかった**。押下状態を追うだけでは issue の例は動かないままなので、
  併せて塞いだ。

- **`apply_hover_styles` が `StateStyle` の半分を落としていた**。`scale` /
  `translate_x` / `translate_y` / `gap` / `width` / `height` / `padding` が畳まれず、
  15 フィールド中 7 つが declarative 経路では死んでいた。全フィールドを畳むようにした。
  レイアウトを変えるフィールドも扱えるのは、畳みが build の前に走るため。

### Added
- **`ElementStyle::scale`（と `Element::scaled()`）** — 要素の**中心**を軸にした
  視覚のみの拡大縮小。CSS の `transform: scale()` と同じく**レイアウトはやり直さない**
  ので、押されたボタンが縮んでも隣の行は動かない。

  subtree 全部に乗る（子の位置・寸法、文字サイズ、角丸、線幅、影、polyline の点）。
  **hit region も一緒に変換される**ので、見えている場所と押せる場所がずれない。
  `opacity` と同じく乗算で継承する。

### Changed
- **`button()` が既定で押し込みの手応えを持つようになった。** hover で 1.02、
  押下で 0.96 に scale する。色に触らないのは、正しい hover 色がパレット依存で、
  `.accent()` を付けたボタンと決め打ちの色が喧嘩するため。`.hover()` / `.active()`
  を書けば丸ごと上書きされる。

  ⚠️ **既存アプリの button の見た目が変わる**（今まで無反応だったものが動く）。

- `hover` / `active` の畳み込みを `sabitori_core::element::apply_state_styles` に
  一本化した。`DeclarativeApp` と `SceneApp` が同じ関数を呼ぶので、どちらの
  ランタイムで動かしても状態解決が一致する（`SceneApp` 側は "ported verbatim" の
  複製を持っていて、放っておくと片方だけ直って乖離する形だった）。
  呼び出し元ゼロで `scale` を落としていた `StateStyle::apply_to` も同じ実体に寄せた。

- `StyleAnimator::update` が `pressed_id` を受け取るようになった。transitions を
  持つ要素（`button()` は既定で持つ）でも `active_style` が効く。
  ⚠️ **破壊的変更**: 引数が 1 つ増えている。

## [0.3.14] - 2026-08-10

修飾キーつきのポインタ操作（⇧+クリック = 選択に足す／外す、⌥+ドラッグ = 複製）が
`DeclarativeApp` の上で書けるようになった版。値は runtime が既に握っていたのに、
façade が落としていた 2 箇所を塞ぐ。

winit のイベントループを自前で持つ利用側のアプリでは、同じことが
できていた。差は「情報が無い」ことではなく「`DeclarativeApp` に乗ると届かない」ことだった。

### Fixed
- **キーの解放がアプリに届かない**
  ([#1](https://github.com/Mutafika/sabitori/issues/1))。`DeclarativeApp` の
  `WindowEvent::KeyboardInput` が `ElementState::Pressed` で絞っていたため、
  `InputEvent::KeyInput { pressed: false, .. }` が一度も発行されていなかった。

  ⇧単独の押下は `Key::Shift` として届くのに離したことが分からないので、アプリ側で
  「押しっぱなし」を保持すると**二度と落ちない**。⇧を押している間だけオルソ、のような
  モードが成立しなかった。押下・解放の両方を転送するようにした。

  副作用（コピー・選択解除・フォーカス移動・文字入力）は従来どおり**押下でだけ**走る。
  解放でも走らせると、⇧を離しただけで選択が消える別のバグになる。

### Added
- **`InputEvent::PointerPressed` / `PointerReleased` に `modifiers` が載った**
  ([#1](https://github.com/Mutafika/sabitori/issues/1))。押した**瞬間**に握られていた
  修飾キーが読める。

  ```rust
  InputEvent::PointerPressed { position, modifiers, .. } => {
      if modifiers.shift { self.toggle_at(*position) } else { self.select_at(*position) }
  }
  ```

  押下時の状態が無いと、アプリは `KeyInput` を自前で追って状態機械を持つしかなく、
  それは上の解放イベントが来て初めて成立する。ポインタ操作にはこちらが素直。

  `PointerReleased` の値は押下時と違いうる（押してから⇧を足す／離す）ので、
  `PointerPressed` の値を使い回さないこと。3 ランタイム（`DeclarativeApp` /
  `SceneApp` / `SabitoriApp`）とも、既に保持している修飾キー状態から埋めている。

  ⚠️ **破壊的変更**: この 2 variant を**構築**しているコード、および全フィールドを
  列挙して `match` しているコードは修正が要る（`..` で受けているなら無傷）。

### Changed
- `DeclarativeApp` のキーボード処理を `AppState::handle_key_input` に切り出した。
  winit 依存が `WindowEvent::KeyboardInput` の数行だけになり、押下／解放の
  ルーティングをヘッドレスのテストで検査できるようになった。

## [0.3.13] - 2026-08-07

**下流が v0.3.12 に対してビルドできない**のを直した緊急版。`0.2` 系では通っていた
コードが `0.3` 系で通らなくなっていた。

`sabitori` のファサード re-export から `sabitori-input` の公開項目が半分ほど漏れており、
ポインタ入力をファサード経由で扱えない状態だった。`sabitori-input` を直接依存に足せば
回避できるが、それはファサードを持つ意味を失う。

### Fixed
- **`sabitori::PointerKind` 等が re-export から漏れていて、ポインタ入力が
  ファサード経由で扱えない** ([#74](https://github.com/Mutafika/sabitori/pull/74))。

  `PointerKind` は `InputEvent::PointerMoved` / `PointerPressed` / `PointerReleased` /
  `PointerCancelled` の**必須フィールドの型**。`InputEvent` 自体は re-export されて
  いるので**イベントは見えているのに構築も match もできない**、という形の漏れだった。

  並べたところ同じ漏れが他にもあったので、`sabitori-input` の公開項目を全部出した:

  | 項目 | 無いと何が困るか |
  |---|---|
  | `PointerKind` | ポインタ系イベント 4 種を構築・match できない |
  | `ActivePointer` | `PointerState::find()` の戻り値、`upsert()` の引数を名前で書けない |
  | `PointerId` | 上記の `id` フィールドの型 |
  | `BUTTON_PRIMARY` / `BUTTON_SECONDARY` / `BUTTON_MIDDLE` | `ActivePointer::buttons` のビットマスクを判定できない |
  | `MOUSE_POINTER_ID` | マウスとタッチを id で区別できない |

  `PointerState` は re-export 済みだったが、そのメソッドの入出力型が軒並み書けないため
  **ファサード越しでは実質使えない状態**だった。

### Added
- **`crates/sabitori/tests/facade.rs`** ([#74](https://github.com/Mutafika/sabitori/pull/74))
  — re-export の漏れをコンパイル時に検出する integration test。

  **integration test であることが要点。** crate の外から `use sabitori::…` するので、
  下流と全く同じ解決経路を通る。`#[cfg(test)] mod tests` では `sabitori_input::` に直接
  触れてしまい、この種の漏れは原理的に検出できない。

  この漏れがリリースまで残った理由も同じで、`sabitori` は 13 クレートを**ワークスペース
  内から直接参照**するため、`scene_app.rs` は `use sabitori_input::PointerKind` と書けて
  しまう。**ファサードに何が出ているかはワークスペースのビルドで一切検証されておらず、
  下流がリンクするまで誰も踏まない。** 項目を足したらこのテストにも足すこと。

## [0.3.12] - 2026-08-07

**要素が「警告も出さずに消える」バグを 3 つまとめて潰した版**と、Windows でリンクできない
問題の修正。

前者は全部同じ根を持っていた。`SceneApp` / サブウィンドウの描画経路が、declarative 本体の
描画順（images → rings → polylines → glyphs）を**それぞれ手書きで複製**していて、複製が
7 箇所まで増えた結果、新しい描画種別を足すたびに「どこか 1 つ書き忘れる」が起きていた。
書き忘れても**コンパイルは通り、警告も例外も出ず、ただ描かれない**ので、利用側からは
「そのプラットフォームでは image が使えないらしい」としか見えない。

今回は 3 件を個別に直すのではなく、**描画順とパイプラインの網羅を関数 1 つに集約**して
根ごと畳んだ。以後この種のバグは構造的に起きない。

### Fixed
- **`SceneApp` で `image()` / `ring()` / `polyline()` が描画されない**
  ([#72](https://github.com/Mutafika/sabitori/pull/72),
  [#73](https://github.com/Mutafika/sabitori/pull/73))。`run_scene` の描画経路には
  `ImageRenderer` も `RingRenderer` も `LineRenderer` も**そもそも存在せず**、該当要素は
  render list に積まれた時点で誰にも読まれずに捨てられていた。3 種とも配線した。

  テクスチャのアップロードは `queue.write_texture` 経由なので、render pass の encode 中に
  呼んでも次の `submit` より前に必ず反映される。描画はパスごと・種別ごとに 1 回だけ
  発行する — `queue.write_buffer` は submit ごとに 1 度しか効かないため、バッチ単位で
  ループして描くと共有の instance buffer を後続の書き込みが潰してしまう。

- **サブウィンドウの 2D 経路で `polyline()` が描画されない**
  ([#73](https://github.com/Mutafika/sabitori/pull/73))。extra window の 3D 分岐には
  `render_lines` があるのに 2D 分岐だけ抜けていた。上記の集約で解消。

- **Windows でリンクが通らない**
  ([#71](https://github.com/Mutafika/sabitori/pull/71))。`sabitori-widgets` の
  `local_utc_offset()` が `localtime_r` と `tm_gmtoff` を直接 extern していた。どちらも
  glibc/BSD の拡張で Windows の CRT には無く、`struct tm` に `tm_gmtoff` フィールドも
  無い。**`cargo check` では気づけず、リンクまで進んで初めて `undefined symbol` で落ちる。**

  Windows では `localtime_s` で local の壁時計を取り、`_mkgmtime` で UTC として解釈し直した
  値と実 timestamp の差を取る方式にした（DST は `localtime_s` が現在時刻に対して判定する
  ので織り込み済み）。unix 側は**挙動不変**。

  `_mkgmtime` に渡す前に `tm_isdst` を 0 にしている。`localtime_s` は DST 中にこれを立てるが
  `_mkgmtime` 側の扱いが仕様上はっきりしないため、無視される実装では no-op、そうでなければ
  1 時間の誤補正を防ぐ。**DST のある地域でしか顕在化しない**ので、日本国内のテストでは
  絶対に踏めない類のずれ。

- **32bit unix で更新日時が壊れる**
  ([#73](https://github.com/Mutafika/sabitori/pull/73))。`tm_gmtoff` を `i64` 決め打ちで
  宣言していたが、glibc/BSD の実体は `long` で 32bit ターゲットでは 4 バイト。構造体の
  後続フィールドがずれて別物を読んでいた。`std::ffi::c_long` に変更（64bit では同一の
  ため挙動不変）。

### Changed
- **描画レイヤの共通化** ([#73](https://github.com/Mutafika/sabitori/pull/73))。
  `sabitori::bridge` に `UiDrawLists` / `UiRenderers` / `draw_ui_layer` を追加し、
  rect レイヤより上に載る全要素の抽出と描画をここに集約した。`declarative` 5 箇所 +
  `scene_app` 2 箇所の複製を置き換え済みで、**描画種別を足すときに触るのはこの 1 箇所だけ**。

- **`sabitori_gpu::wgpu` の re-export** ([#73](https://github.com/Mutafika/sabitori/pull/73))。
  下流クレートが自前の `wgpu` 依存を足さずに wgpu 型をシグネチャに書けるようにする。
  依存を二重に持つと別バージョンに解決されて型が unify しなくなるため。

### Known limitations
- `ring()` / `polyline()` / `image()` が `SceneApp` で実際に描画されることの**目視確認は
  取れていない**。同梱の `scene_ui` example がこれらの要素を使っておらず、GPU 描画の
  自動テストも無いため、検証はビルド・型・起動スモークまで。

## [0.3.11] - 2026-08-04

テキスト選択が「操作の副作用として勝手に起きる」のを止めた版。
本文の無い業務 UI で、パネルを掴んで動かすたびにラベルが青く染まっていたのが消える。

### Fixed
- **文字の上でなくてもテキストを掴んでしまう問題**
  ([#68](https://github.com/Mutafika/sabitori/issues/68))。`hit_test_text` に距離の
  足切りが無く、全テキストをスコアして**グローバル最小のものを必ず返して**いた。
  clip されていないラベルは画面のどこを押しても候補に残るので、文字の無いキャンバスを
  押した時点で遠くのラベルに anchor が立ち、そのままドラッグすると anchor〜head の
  間のテキストが全部選択されて画面が端から端まで染まっていた。

  mouse_down では、**文字か、その行ボックス＋わずかな許容に実際に当たった時だけ**
  選択を始めるようにした。許容は縦が行高の半分（行間の中点まで）、横が行高 1 つぶん
  （行末の余白クリックを行末 caret に snap させるのに要る幅）。

  ドラッグ中の head 更新は従来どおり最近傍 snap のまま。anchor が既に実テキスト上に
  立っている以上、段落の外へ払っても選択が伸び続けるのが期待値で（ブラウザも同じ）、
  ここまで厳密にすると余白を通るドラッグで選択が途切れる。**選択の開始だけが厳密。**

### Added
- **`Element::no_select()`** — CSS の `user-select: none` 相当
  ([#67](https://github.com/Mutafika/sabitori/issues/67))。付けた要素と**その subtree
  全部**が選択の対象外になる（anchor/head にならない・選択背景を塗らない・
  clipboard 抽出でも飛ばす）。継承するので、パネルの根に 1 回書けば中は全部効く。

  ```rust
  div().no_select().children([...])   // サイドバー・ツールバー・見出し
  div().children([text(body)])        // 本文は選択できたまま
  ```

  「散文は選択させたいが chrome は選択させたくない」が同じアプリの中に普通にあるので、
  切り分けは要素側に置いた。ビューア系なら本文だけ選択可、ツールバー・サイドバーは
  不可、が既定として自然。

- **`DeclarativeApp::text_selection_enabled()`**（既定 `true`）。`false` を返すと
  アプリ全体で選択が起きなくなる。UI がほぼ全部 chrome で、選択が事故でしか起きない
  アプリ（ダッシュボード・ビューア・caret を自前で描くエディタ）向けの雑なスイッチ。
  混在するなら `no_select()` の方を使う。

  ⚠️ 既存の `selection_style()` は色だけを決める口で、選択そのものは止められない
  （`Some((bg, fg))` を返すと選択中の glyph が一律 `fg` に塗り替わるので、
  「背景 alpha=0 で見えなくする」は成立しない）。止めたい時はこちらを使う。

### Changed
- **button のラベルが選択できなくなった。** コントロールのキャプションであって本文では
  ないので、`no_select()` の指定に関係なく常に非選択。ツールバーを横断ドラッグしても
  ボタン文字がハイライトされない。

  ⚠️ **破壊的変更**: `TextDraw` を直接構築しているコードは `no_select: bool` の追加が
  要る（`false` = 従来どおり選択可能）。`Element` を直接構築している場合も同様。
  builder 経由なら無傷。

## [0.3.10] - 2026-08-02

1 つのテキストの中を 2 系統の色で塗り分けられるようにした版。
新旧対照表の見え消し（削除=赤地・追加=緑地が 1 文の中に交互に来る）が、
テキストを 1 要素に保ったまま書けるようになる。

### Changed
- **`highlight()` が上書きでなく追加になった**
  ([#64](https://github.com/Mutafika/sabitori/issues/64))。`ElementStyle.highlight` と
  `TextDraw.highlight` が `Option<HighlightSpec>` から `Vec<HighlightSpec>` になり、
  `Element::highlight()` は push する。**1 回だけ呼ぶ既存コードは挙動不変。**

  1 つの `HighlightSpec` が塗れるのは「全範囲 1 色 + `current` の 1 範囲だけ別色」で、
  find-in-page にはこれで足りていた。足りないのが**新旧対照表の見え消し**で、
  赤地 N 箇所・緑地 M 箇所が 1 つの文の中に交互に来る。spec を 2 つ重ねれば書ける:

  ```rust
  text(body)
      .highlight(HighlightSpec { ranges: deleted,  color: del_bg, ..Default::default() })
      .highlight(HighlightSpec { ranges: inserted, color: add_bg, ..Default::default() })
  ```

  spec は**呼んだ順に塗られる**ので、範囲が重なれば後の spec が上に載る。
  find-in-page と diff 塗りを同居させられる（対照表の中を検索する、が書ける）。

  回避策だった「片ごとに要素を分けて `wrap()` の flex 行に並べる」が不要になる。
  あれは片の境目でしか行が折れないので右端が不揃いになり、実データでは 1 文が
  最多 589 個の flex item に割れていた。テキストが 1 要素のままなら、折り返しも
  CJK シェーピングも素直に効く。

  ⚠️ **破壊的変更**: `ElementStyle` / `TextDraw` を直接構築しているコードは
  `highlight: None` → `highlight: Vec::new()` の修正が要る。builder 経由なら無傷。

## [0.3.9] - 2026-08-02

`overflow_scroll()` が効かない問題を、レイアウトの根から直した版。
縦（スクロール）と横（テキストの折り返し）で 2 度出ていた同じ罠が消える。

### Fixed
- **`overflow_scroll()` が効かない問題**
  ([#60](https://github.com/Mutafika/sabitori/issues/60))。コンテナの min-size を
  CSS の `min-*: auto` ではなく **`0`** に解決するようにした。

  `auto` の下では flex item が content より小さくなれないため、`grow(1.0)` の row が
  content 高さまで膨らみ、その中で高さを決める子（`h_full()` や `overflow_scroll` の
  pane）が膨らんだ数字に対して解決される。結果 pane の viewport が content と等しくなり、
  **切り取るものが無くなってスクロールだけが静かに死ぬ**（レイアウトは正しく見えるので
  気づけない）。スクロールする箱自身に `min_h(0)` を足しても直らず、膨らんだ祖先を
  探して置く必要があった。

  横でも同じ根で、flex row 内のテキストが折り返さない（row が自然幅より縮めない）。
  こちらは `min_w(0)` を祖先に置く回避策が要っていた。**どちらも回避策が不要になる。**

  `min-*: auto` はブラウザがテキストを潰さないための配慮だが、sabitori はアプリの
  ツールキットで、テキスト要素は自前の intrinsic minimum を持つ（`Text` / `Button`）。
  よってコンテナ側の `auto` は利点が無く罠だけが残っていた。テキストが min-content
  未満に潰れない性質は変わらない。

  ⚠️ 明示的な `min_w` / `min_h` は従来どおり優先される。影響を受けるのは
  「Auto サイズで縮みうるコンテナ」だけで、明示幅・`shrink(0)`・`Text` / `Button` は
  変わらない。

## [0.3.8] - 2026-08-01

> リリース当時に記載を落としていたものを後追いで復元した。タグ `v0.3.8` は
> lightweight のまま残してある（`Cargo.toml` の version も当時 `0.3.7` のまま）。

### Added
- **マウスの押下 / 解放が `on_input` に届くようになった**
  ([#62](https://github.com/Mutafika/sabitori/issues/62))。タッチと同様、左 / 中
  ボタンの押下・解放を `InputEvent::Pointer*` としてアプリへ転送する。CAD 系
  キャンバスのドラッグパンが押下状態を観測できるようになる。既存のクリック /
  フォーカス / 選択の配線は不変（転送は追加のみで、`on_input` の戻り値も見ない）。

## [0.3.7] - 2026-07-29

`run_declarative` に `on_build` を配線し、**画面外の要素の位置**を引ける probe を足した版。
長い一覧の N 行目を先頭に持ってくる（scroll-to-element）が、利用側で書けるようになる。

### Added
- **`DeclarativeApp::on_build` が `run_declarative` からも呼ばれるようになった**
  ([#57](https://github.com/Mutafika/sabitori/issues/57))。trait には前からあったが、
  実際に呼んでいたのは `run_scene` だけで、declarative アプリは `BuildResult` に
  一切触れなかった。**保存と通知を `commit_build` 1 操作に畳んだ**ので、
  「`last_build` に入れたのに app に渡し忘れる」形自体が作れなくなった。
- **`DeclarativeApp::build_probes` と `BuildResult::probe_positions`** — 申告した id の
  位置を、**画面外にあっても**返す。`hit_regions` は可視要素しか持たない（親の clip と
  交差しない要素はゼロ矩形になって捨てられる）ため、「400 行目はどこか」に答えられず
  **scroll-to-element が書けなかった**。レイアウトは culling と無関係に全要素の位置を
  知っているので、それを表に出しただけ。申告が空なら分岐ごとスキップ＝コストゼロ。
  - 記録は **clip 判定より前**に行う。clip が消す位置を答えるのが目的なので、後ろでは遅い。
  - cull 地点（スクロール範囲外の直下の子・ゼロ面積 clip）でも `record_probes` で
    位置だけ拾う。ここを落とすと「スクロールコンテナの直接の子」だけ位置が取れない、
    という気づきにくい穴が残る（追加したテストが実際にこれを捕まえた）。
- **ヘッドレスなフレーム harness**（`AppState::new` / `build_frame`）。ウィンドウも GPU も
  無しで 1 フレーム回せる。native/wasm で重複していた初期化子もこれに集約した。
  テキスト計測は決定論的な stub を使う（実シェーピングはマシンのフォント解決に依存し、
  期待 rect が環境依存になるため）。

### Changed
- 非破壊: `build_tree_probed` / `build_tree_measured_probed` を追加。既存の
  `build_tree` / `build_tree_measured` は空の probe 集合で委譲するだけなので挙動不変。

## [0.3.6] - 2026-07-28

テキスト計測をヘッドレスで呼べるようにし、**ベースライン**を返すようにした版。
CAD/DXF のようにベースライン基準で座標を持つ利用側が、画面と同じ数字を
1 か所から取れる。公開 API に破壊的変更あり（下記 Changed）。

### Added
- **`TextShaper` — GPU 非依存のテキスト計測**
  ([#54](https://github.com/Mutafika/sabitori/issues/54))。フォントスタックと、
  GPU 無しで答えられること全部を持つ公開型。`TextRenderer` はこれを内包して委譲するので、
  **画面と同じフェイス・ロケール・量子化**で計測できる。
  `TextRenderer::new` は `&wgpu::Device` を要求するため、DXF 取込・紙面レイアウト・
  PDF 書き出しのようなヘッドレス処理からは計測を**呼べなかった**。
  - **ロケール正規化がコンストラクタに入った。** cosmic-text の han-unification は
    ロケール文字列を完全一致で見るため、`ja-JP` は既定の PingFang SC（簡体字）に落ち、
    漢字だけ中国語フェイス・かなは Hiragino という分裂が起きる。自前で `FontSystem` を
    持つ利用側がこの正規化を写し忘れて実際にこれを踏んでいた。今は 1 か所にある。
- **`TextMetrics`** — 計測結果に**ベースライン**（箱の上端 → 1 行目のベースライン）が付いた。
  sabitori は**行ボックス**（既定 1.4em）の上端を要素位置に置くのに対し、DXF/CAD は
  「TOP = ベースラインの 1.0em 上」と定義するため、両者を突き合わせる術が無かった。
  - **ベースラインは定数ではない。** 解決されたフェイスに従うので、100px 実測で
    `"室名"` が **108.0**、`"R-101"` が **104.7** と**同じサイズでも違う**（CJK と Latin で
    ascent が違う）。単一のオフセットを持つと英数字だけの注記が 0.033em ずれるため、
    文字列ごとに計測する必要がある。
- **`examples/measure_headless.rs`** — ウィンドウもアダプタも作らずに、送り幅・
  ベースライン・DXF TOP との差を出す実演。

### Changed
- **破壊的: `TextMeasure::measure` の戻りが `Size` → `TextMetrics`**。レイアウトは
  `metrics.size` しか見ないので、実装側は `Size::new(w, h)` を
  `TextMetrics::new(w, h, baseline)` に替える。
- **破壊的: `TextRenderer::measure_text` の戻りが `(f32, f32)` → `TextMetrics`**。
- **破壊的: `TextRenderer` の `font_system` / `preferred_family` /
  `preferred_monospace_family` が `shaper` の下へ移動**（`tr.font_system` →
  `tr.shaper.font_system`）。`set_preferred_family` などのメソッドは名前もシグネチャも不変で、
  キャッシュ破棄の連動もそのまま。
- `FONT_SIZE_QUANTUM` / ロケール正規化 / フェイス解決が `sabitori-text::shaper` へ移動
  （`FONT_SIZE_QUANTUM` は引き続き公開）。

## [0.3.5] - 2026-07-28

テキスト選択を持つアプリが **UI 全体を毎フレーム再シェーピングしていた**のを止めた版。
描画時間の約半分を占めていたコストが、変化していないテキストについて丸ごと消える。

### Fixed
- **`prepare_text_with_hits` が shaping cache を通らず、テキスト選択を持つアプリは
  UI 全体を毎フレーム再シェーピングしていた**
  ([#49](https://github.com/Mutafika/sabitori/issues/49))。`TextRenderer` の
  `glyph_cache` は `prepare_text_styled` にしか効いておらず、hits 側は毎回
  `Buffer::new` + `set_text` + `Shaping::Advanced` を新規に走らせていた。
  `bridge.rs` の `render_list_to_gpu_with_hits` は**すべての `RenderCommand::Text`**
  をこの経路に流すため、影響は UI 全体に及ぶ。実測では**描画時間の約半分が shaping**
  で、うち `FontFallbackIter::next`（フォールバック候補の走査 + フォント名の memcmp）が
  支配的だった。最悪ケースは端末グリッドのように 1 セル = 1 text 要素を出すアプリで、
  1 文字ごとにフォールバック探索込みのフル shaping が走っていた。
  - `GlyphHit` は位置以外が原点非依存なので、既存の「原点相対で持ち、ヒット時に
    `(x, y)` を足す」方式をそのまま hits にも広げた。**キャッシュキーは変更なし**
    （shaping 入力のみをハッシュし、`x` / `y` / `color` は含まない）。
  - hits は atlas 検索の**前**に積む契約を維持。アトラスが溢れて glyph が落ちても、
    `max_width` でクリップされても、選択とキャレットは全文字の位置を知っている
    （`hits.len() >= glyphs.len()` で、2 つは添字非対応）。

### Changed
- **shaping の実体を `shape_run` 1 本に集約**。`prepare_text_styled` と
  `prepare_text_with_hits` は約 150 行を丸ごとコピペで共有しており、「両関数で同じ
  Buffer / Attrs / 設定を使うこと」というコメントだけが同期を保証していた。両者は
  キャッシュ済みの結果を平行移動して色を差し替えるだけの薄いラッパになり、
  `max_lines` の反復切り詰めロジックも 1 本になった。公開シグネチャは不変。
- **shaping 経路が GPU に依存しなくなった**（内部のみ）。`TextRenderer::new` は
  `wgpu::Device` を要求するため、`&mut self` メソッドとして書かれたコードはテストから
  到達できない。CPU 側の状態（`FontSystem` / `SwashCache` / `GlyphAtlas` のピクセル
  バッファ）を `ShapeCtx` として借用で渡す形にしたので、キャッシュ挙動をアダプタ無しで
  ユニットテストできる。
- `GlyphHit` に `Copy` を追加（全フィールドが plain な値）。

### 受け入れたトレードオフ
- `prepare_text_with_hits` はキャッシュが無かったぶん、**毎フレーム実際の `(x, y)` で
  sub-pixel bin を取り直していた**。キャッシュが効くと bin は「最初にシェープした位置」
  のものに固定されるため、**小数座標を連続的に動くテキストは sub-pixel の追従が
  わずかに落ちる**。これは `prepare_text_styled` が以前から受け入れている挙動で、
  `quantize_font_size` も同種の割り切り。再シェーピングの除去に見合うと判断した。

## [0.3.4] - 2026-07-28

テキストまわり 2 件。**注記の回転**を画面でも描けるようにし、**グリフアトラスの
全面再アップロード**（1 グリフ追加でも 16 MiB）を dirty 行だけの部分転送に変えた。

### Added
- **テキストの回転描画** ([#47](https://github.com/Mutafika/sabitori/issues/47))。
  `ElementStyle::rotation` は `RectDraw` にしか渡っておらず（コメントも「線描画用」）、
  text 要素に `.rotation()` を付けても**黙って無視されていた**。`TextDraw` と
  `GlyphInstance` に `rotation: f32` を追加し、`glyph.wgsl` でクォッドを回すようにした。
  DXF 由来の回転注記（実案件の電灯設備1階平面図では TEXT 294 件中 **41 件が回転付き**）が
  画面でも傾く。取込・PDF 出力側は対応済みで、画面だけが水平に寝たままだった。
  - **ピボットはテキスト原点**（レイアウト後の左上）。CAD の注記が挿入点まわりに回る
    仕様に合わせたため。`RectDraw` は矩形**中心**まわりなので、背景付きの要素を回すと
    箱とラベルはずれる。
  - **回転は shaping の後**に、CPU（グリフの配置＝`rotate_glyphs`）と GPU（各クォッド）で
    分担する。shaping cache は原点相対の位置を持ち**キーに角度を含まない**ので、同じ
    文字列を別角度で描いても再シェーピングは起きない。折返し（`max_width`）と
    `max_lines` の切り詰めは回転前の水平レイアウトで決まる。
  - 符号は `RectDraw::rotation` と同じ。画面座標が Y 下向きなので**正 = 画面上で時計回り**。
  - `text_cull_rect` は回転時に**回した 4 隅の AABB** で判定する。無回転の箱のままだと、
    原点まわりに振れて画面内に入ってきた注記が丸ごと消えていた。
  - 既定 `rotation = 0.0` は従来と bit 一致なので、既存アプリの見た目は不変。
- **`sabitori::rotate_glyphs`** を公開。シェーピング済みの glyph run を原点まわりに回す。
  `TextDraw` を経由せず自前で `prepare_text` している呼び出し側（`examples/text.rs` の
  回転デモが実例）が使う。**冪等ではない** — 掛け直すと曲がるので、用意した run に 1 回だけ。

### Changed
- **`TextDraw` / `GlyphInstance` に `rotation` フィールドが増えた**（どちらも `Default`
  実装なし）。構造体リテラルで直接組んでいる場合は `rotation: 0.0` の追加が必要。
  `Element` の builder API 経由なら影響なし。
- **`GlyphAtlas::dirty: bool` を廃止**し、`dirty_rows() -> Option<(u32, u32)>` /
  `mark_uploaded()` に置き換えた。`GlyphAtlas` は公開型だが、`dirty` を読み書きして
  いたのは `TextRenderer::upload_atlas` だけ。

### Fixed
- **グリフアトラスが 1 グリフ追加でも全面 16 MiB を再アップロードしていた**
  ([#48](https://github.com/Mutafika/sabitori/issues/48))。`upload_atlas` は
  `dirty` が立つたびに 2048 × 2048 × 4 = **16 MiB** のテクスチャ全体を
  `write_texture` していた。実測（利用側のターミナルに計測器を入れたもの）で **6 フレームに
  3 回**発火し、同フレームの実グリフデータ約 52 KB に対して **約 320 倍**を
  GPU に送っていた。日本語のように文字種が多いテキストは新しいグリフが延々と
  現れるため、`dirty` は落ち着かず立ち続ける。
  `GlyphAtlas` が**書き換えた行の範囲**（`min_y..=max_y` の bounding band）を持つように
  し、`upload_atlas` はその帯だけを書く。12px のグリフ 1 個なら 16 MiB → 約 96 KB。
  - **帯であって矩形ではない**。`pixels` は row-major なので行範囲なら連続した 1 スライス
    = `write_texture` 1 回で済む。x 方向も持つと行ごとのコピーかストライド転送が必要に
    なる割に、シェルフアロケータが新規グリフを幅方向にばらまくため実効はほぼ無い。
  - 帯は**和集合**で広げる。上書きすると、同じアップロード間に入った先行グリフが
    CPU 側に取り残されて空白で描画される。
  - `clear`（スケール変更・アトラス溢れの self-heal）は**全行を dirty に戻す**。
    `fill(0)` で GPU がまだ保持している行まで消えるため、保留中の帯だけを送ると
    古いビットマップがテクスチャに残り、再割り当てされたスロットで 2 つのグリフが混ざる。

### Known limitations
- **クリップ（scissor）とヒットテストは軸並行のまま**。`clip_rect` は per-instance の
  軸並行矩形なので回転テキストのクリップは近似になり、`prepare_text_with_hits` が返す
  グリフ矩形も回らない。つまり回転テキストの選択・キャレット・リンク hit-test は
  「回さなかったら在ったはずの位置」を指す。注記（非対話テキスト）が用途なので現状は許容。

## [0.3.3] - 2026-07-27

winit → 入力イベントの変換を 1 箇所に集約した版。3 ランタイムに同じ変換が
コピペで存在し、片方だけ直る事故が続いていたのを構造的に止める。

### Fixed
- **`run_scene` でテキスト入力にゲートが無く、制御文字と Cmd 併用文字が漏れていた**。
  `CharInput` を `event.text` から素通しで発火していたため、macOS で Backspace が
  届ける `"\x7f"` が**テキストとして挿入され**、`Cmd+C` の `"c"` も focus 中の
  フィールドへ漏れていた。他 2 ランタイムには入っていたフィルタが `run_scene` にだけ
  無かった。
- **`run_declarative` / `run_scene` に `F1`〜`F12` / `PageUp` / `PageDown` / `Insert`
  が配線されていなかった** ([#11](https://github.com/Mutafika/sabitori/issues/11))。
  `Key` enum には v0.2.1 で追加済みだったが、`NamedKey` → `Key` の変換が
  ランタイムごとに 3 箇所コピペで存在し、配線されたのは `sabitori-window::run`
  だけだった。残り 2 つでは `Key::Other` に落ち、**F キー・ページ送り・Insert が
  アプリに届いていなかった**（端末エミュレータや TUI で実害）。`Key::Shift` も
  `run_declarative` だけ抜けていた。

### Changed
- **`sabitori-window::keymap` を新設し、winit → `sabitori-input` の変換を集約**。
  `key_from_winit` / `modifiers_from_winit` / `char_inputs` の 3 関数に対し、
  3 ランタイムはルーティングだけを行う。ハンドラ側は正味 124 行減った。
  `sabitori-window` は winit と `sabitori-input` の両方に依存する唯一のクレートなので
  ここが最下層になる（`sabitori-input` は意図的に winit 非依存のまま）。
- **配線漏れをコンパイルエラーにした**。`keymap` のテストが `Key` の全 variant に
  対する網羅 `match` を持つため、**enum に variant を足して変換を書き忘れると
  ビルドが落ちる**。今回の「enum に足したが 3 箇所中 1 箇所しか配線しなかった」は
  この形なら起き得ない。
- テキスト入力の判定方針を `char_inputs` に明文化して統一した。押下時のみ／
  `event.text` を使う／制御文字は落とす／Cmd 押下中は全部落とす／Ctrl は制御文字
  フィルタに任せる／**Alt は通す**（Option+文字は `é`, `©` など実在のテキストを作る）。
  この過程で `sabitori-window::run` の明示的な Ctrl ゲートは外れたが、Ctrl 併用は
  制御文字として届くため挙動は変わらない。
- **ドキュメントをリリース実態に追随させた**
  ([#24](https://github.com/Mutafika/sabitori/issues/24))。
  - CHANGELOG に欠けていた 17 版（`0.1.4` / `0.2.1` / `0.2.3`〜`0.2.10` /
    `0.2.14`〜`0.2.20`）の節と compare リンクを `git log` から復元。これで
    **全タグが CHANGELOG から追える**。
  - ROADMAP の Current Status を `0.1.0` → `0.3.x` に更新し、リリースラインが
    `0.3.x` 一本であること（`0.2.x` は `v0.3.1` で合流済み）を明記。パッチごとに
    腐らないよう、具体的なパッチ番号は書かず CHANGELOG を参照させる形にした。
  - RELEASING.md の手順 2 を「`[Unreleased]` が空ならリリースしない」ゲートにし、
    全タグの記載漏れを検査するワンライナーを追加。`Cargo.lock` が `.gitignore`
    対象でコミットされない旨も注記（手順と実態のずれを解消）。

## [0.3.2] - 2026-07-27

### Fixed
- **wasm 側の `console_log` 初期化で二重初期化 panic** (#46)。3 つの `run*` の wasm 分岐が
  `console_log::init_with_level(...).expect(...)` になっており、ホストが既に logger を
  張っていると `set_boxed_logger` が `Err` を返して **canvas が出る前に panic** していた。
  v0.3.1 までで native 側は `try_init()` に揃えたが、wasm だけ取り残されていた。
  `let _ = console_log::init_with_level(...)` に変更し、native と同じ「まだ誰も張って
  いないときだけ既定を入れる」ポリシーへ統一。対象は `run_declarative` /
  `run_scene` / `sabitori-window::run` の 3 箇所。API 変更なし、ホストが何もしない
  場合の挙動も不変。

## [0.3.1] - 2026-07-27

0.2.x 保守ラインを main へ合流し、**リリースラインを 0.3.x 一本に統合**した版。
v0.3.0 と v0.2.24 は `v0.2.23` から分岐した兄弟で互いの修正を持っていなかったため、
どちらに上げても何かが欠ける状態だった。0.3.1 が初めて両方を含む。

### Fixed
- **`run_scene` / `sabitori-window::run` の `tracing_subscriber` を `init()` →
  `try_init()` に** (#45)。ホストアプリが先に subscriber を張っていると
  `SetGlobalDefaultError` で panic し、**ウィンドウが開く前にプロセスごと落ちていた**
  （クラッシュログも残らない）。v0.3.0 で `run_declarative` だけ直していた残り 2 箇所。
  これで 3 つの `run*` すべてが「まだ誰も張っていないときだけ既定を入れる」に揃った。
  ホストが何もしない場合の挙動は不変。
- **`overlay_view`（モーダル）内のスクロール修正を main に取り込み**（v0.2.24 相当、
  下記 [0.2.24] 参照）。v0.3.0 はこの修正を含んでおらず、モーダル内リストがスクロール
  せず背景が動くバグを抱えていた。

## [0.3.0] - 2026-07-21

### Added
- **polyline プリミティブ** — 折れ線を宣言的に描画する `polyline()` エレメント。
  `sabitori-core` に `polyline()`、`sabitori-gpu` に `LineInstance` / `LineRenderer` /
  `shaders/line.wgsl` を追加。bridge が `RenderList` から `Vec<LineInstance>` を生成し、
  `render_list_to_gpu_with_rings` / `_with_hits` でスレッドする（main の glyph-atlas
  自己修復 `maybe_recover_atlas` と併存）。stroke 幅・色を指定可能。2D キャンバス／CAD の
  線描画向け。
- **オフスクリーン描画の検証テスト** — headless device で polyline をオフスクリーン
  テクスチャに描画し PNG に読み戻す verify テスト（`sabitori-gpu::line_renderer` /
  `sabitori::bridge`）。

### Fixed
- `run_declarative` の `tracing_subscriber` を `init()` → `try_init()` にして
  二重初期化での panic を回避。

## [0.2.24] - 2026-07-26

> `v0.2.23` から分岐した 0.2.x 保守ラインでのリリース。日付は 0.3.0 より後だが、
> 0.3.0 には含まれない（`[Unreleased]` の合流で main に入った）。

### Fixed
- **`overlay_view`（モーダル）内のスクロールが効かず、背景も一緒に動くバグを修正**。
  `patch_scroll_offsets` / `apply_scroll_measures`（`declarative.rs`）は main の `root`
  ツリーにしか掛からず、overlay ツリーの `overflow_scroll` コンテナが `scroll_states` に
  登録されなかった。結果、(1) モーダル内リスト（分野別一覧・改正版一覧など）がスクロール
  しない、(2) full-screen scrim がスクロールを吸えず `route_wheel` が背景ツリーに落ちて
  **モーダルの裏が動く**。overlay 構築時にも main と同じ scroll 登録（offset patch →
  build → measure apply）を通すことで、overlay の scroll コンテナが `scroll_states` に
  入り、wheel/touch ルーティング（overlay hit を prepend した merged build を参照）が
  最前面のモーダルリストを正しくスクロールし、scrim が背景スクロールを吸って**背景ロック**
  される。overlay_view のまま解決＝main ツリー合成で起きる文字貫通も無し。

## [0.2.23] - 2026-07-18

### Fixed
- **glyph atlas の溢れが `lazy_render` で自己修復しない問題を修正**。atlas は固定
  2048²・eviction 無しで、長いセッションで glyph が蓄積して溢れると新規 glyph が blank に
  落ちる（CJK 大量描画で顕在化）。自己修復 `maybe_recover_atlas` は「溢れた**次フレーム**で
  flush + 再 shape」する設計だが、`lazy_render` がアイドル時に loop を park するため次
  フレームが来ず、**文字が欠けたフレームが操作するまで残る**。`TextRenderer::atlas_overflowed()`
  を追加し、render 後に溢れていたら `must_draw` を強制＝復帰フレームを 1 枚走らせる。復帰
  フレームでも溢れるなら強制を止めて busy-loop を防ぐ。

## [0.2.22] - 2026-07-18

### Fixed
- **背の高いテキスト段落がスクロールで消えるバグを修正**。`bridge.rs` の Text 可視判定
  （clip との交差テスト）が、テキスト高さを `font_size * 1.5`（≒1.5 行）と決め打ちして
  いた。複数行に折り返す背の高い段落だと、その先頭が viewport 上端を ~1.5 行ぶん超えて
  スクロールした瞬間、1.5 行分の近似 rect が viewport 外と判定され**段落まるごと cull**
  される（下の十数行はまだ画面内なのに消える）。1 行=1 要素で組む画面では出ず、長い段落を
  1 要素で描くと踏む。`TextDraw.max_height`（`build.rs` が taffy 実高さ＝`TextMeasure` の
  折り返し込み測定値から設定）を可視判定に使い、退化に備え `font_size*1.5` を下限に。
  `text_cull_rect` に共通化し hits/rings 両経路を統一。

## [0.2.21] - 2026-07-18

### Fixed
- **`max_lines` で切り詰めるラベルの中央寄せズレを修正**。`TextMeasure::measure`
  が `max_lines` を受け取らず、`.max_lines(1)` のラベルを**折り返し後の全行高**で
  レイアウトしていた（描画は 1 行）。固定高・中央寄せの親（例: 法令カード）に入れると
  長いタイトルの測定ボックスが過大になり、描画される 1 行が箱から**上へはみ出して隣の
  行と重なる**。リストを長いタイトルまでスクロールした時だけ出る（先頭の短いタイトルでは
  出ない）ため HiDPI/スクロール由来に見えていた。`measure_text` は元々 `max_lines` を
  受けるので、trait → `TextNodeContext` → taffy leaf/estimate まで配線し、measure
  キャッシュ鍵にも畳み込んだ（同一文字列の clamp 有無で衝突しないように）。

### Added
- **iOS ソフトキーボード + 日本語テキスト入力**（`run_declarative` ランタイム）。
  winit の `WinitUIView` は既に `UIKeyInput` 準拠だが marked-text 非対応で日本語が
  届かない。隠し `UITextField`（full `UITextInput`）を winit view に addSubview し、
  focus に合わせ first responder 化 → iOS がキーボードを出し、変換も駆動する。
  `editingChanged` の全文差分を `CharInput` / `Backspace` に変換し、物理キーと同じ
  経路で route（`crates/sabitori/src/ios_keyboard.rs`）。

### Fixed
- **iOS: 「キーボードは出るが 1 文字も入らない」を修正**。declarative ランタイムが
  毎フレーム無条件で `ControlFlow::WaitUntil(+16ms)` を張っていたため、iOS の
  redraw phase に定周期で再突入し **UIKit の text-input run-loop source を starve**
  していた（`insertText:` / `editingChanged` がどの view にも来ない）。idle 時は
  `ControlFlow::Wait` で完全 park するよう変更（非 iOS は従来どおり）。

## [0.2.20] - 2026-07-18

### Added
- **iOS ソフトキーボード + 日本語テキスト入力**（`run_declarative`）。

## [0.2.19] - 2026-07-17

未合流だった 4 本を v0.2.18 の上へ合流（追加・修正のためパッチ）。

### Added
- **`DeclarativeApp::ime_allowed`** — アプリのポリシーとして IME の有効/無効を宣言する。

### Fixed
- `font_size` を量子化し、シェイプ/atlas キャッシュのスラッシングを防止。
- **グリフアトラス枯渇を自己修復**（テキスト欠落の恒久バグ、
  [#30](https://github.com/Mutafika/sabitori/issues/30)）。
- sRGB と linear の境目を、名前とテストと警告で見えるようにした。

## [0.2.18] - 2026-07-17

### Added
- **interactive text link ranges** + tooltip まわりの修正。

## [0.2.17] - 2026-07-17

### Added
- 横方向にオーバーフローするコンテナに**横スクロールバー**を描画。

## [0.2.16] - 2026-07-17

### Added
- 縦ホイールを x に転送した横スクロールのステップをブースト。

## [0.2.15] - 2026-07-16

### Fixed
- 横ストリップが優位なスクロール軸を消費するように（トラックパッド）。

## [0.2.14] - 2026-07-16

### Fixed
- 横方向優位のストリップで、縦ホイールを x に転送。

## [0.2.13] - 2026-07-16

### Added
- **`DeclarativeApp::ime_allowed() -> bool`** — プラットフォーム IME の有効/無効を
  アプリのポリシーで制御するフック（毎フレームポーリング、dedup 済み、デフォルト
  `true` なので既存アプリは無変更）。`false` を返すと winit が IME を無効化し、
  **進行中の変換も破棄される**ため、変換中にダイアログを閉じても候補ウィンドウが
  画面に取り残されない。テキスト入力対象が存在する時だけ `true` を返す実装を推奨
  （ターミナルのように focused field なしで IME を受けるアプリはデフォルトのまま）。
  declarative / scene_app 両ランタイムに配線。

## [0.2.12] - 2026-07-16

### Added
- **`DeclarativeApp::on_scroll_xy(delta_x, delta_y)`** — スクロールを両軸で受け取る
  フック（logical px、デフォルト実装は no-op なので既存アプリは無変更）。従来の
  `on_scroll(delta_y)` は縦のみの convenience として併存し、両方が発火する。winit の
  `MouseWheel` ハンドラは元々 `delta_x` を計算済みだったので、managed scroll container が
  消費しなかった場合に app へ両軸を転送するだけの配線。`SceneApp` は
  `DeclarativeApp` を継承するため両パス（declarative / scene_app）で発火する。
  2D キャンバスのパン等、横スクロールが意味を持つアプリ向け。

## [0.2.11] - 2026-07-12

### Added
- **`text_input` ウィジェット** (`sabitori-widgets::text_input(id, &TextInputState, &TextInputStyle)`)
  — `TextInputState` から focusable な単一行フィールドを描画する declarative ウィジェット。
  確定済みテキスト＋IME preedit をインライン表示 (`display_text_with_preedit`)、空欄時は
  `TextInputStyle::placeholder` 色で placeholder を表示。
- **`TextInputState::on_focused_input(&InputEvent) -> bool`** — focus 中フィールド用の標準
  ルーター。`CharInput`/`KeyInput`/`ImePreedit`/`ImeCommit` を対応メソッドへ振り分け、各アプリが
  `on_focused_input` 内でコピペしてた per-field match を不要にする。
- **`TextInputStyle`** — `text_input` の配色・サイズ指定。

## [0.2.10] - 2026-07-07

### Added
- **`SizeClass` レスポンシブブレークポイント**（`ViewContext` 上）。

### Fixed
- HiDPI のグリフオフセットと、幅制約下の計測を修正。

## [0.2.9] - 2026-07-06

### Added
- **find-in-page 用の per-range background highlight**（`sabitori-text`）。
- 製品紹介 LP `sabitori_home` ＋ landing 実験群（examples）。
- GPU ネイティブ LP パターン 3 種（flow / gravity / site）（examples）。
- ギャラリーの TUI↔Modern スキン切替 / LP の多画面ルーティング化（examples）。
- `sabitori_home` のバックドロップを斜め視点オレリーに刷新（examples）。

## [0.2.8] - 2026-07-03

### Added
- **タイポグラフィ拡張** — `font_weight` / `letter_spacing` / `line_height` を配線。
- landing LP をリッチ化 — 背景グロー / trust pills / コードパネル（examples）。

### Fixed
- ウィンドウのライブリサイズ中のクラッシュを修正。

## [0.2.7] - 2026-07-03

### Fixed
- 不透明ウィンドウで surface の `alpha_mode` に `Opaque` を優先
  ([#27](https://github.com/Mutafika/sabitori/pull/27))。

## [0.2.6] - 2026-07-03

### Added
- **SceneApp ランタイムに DeclarativeApp 機能を配線**
  ([#25](https://github.com/Mutafika/sabitori/pull/25))。

## [0.2.5] - 2026-06-30

### Added
- **`Key::Shift`** — Shift 単独押下を配送（ゲームのダッシュ等で拾えるよう `Other` と分離）。
- **`present_mode` の選択** — Mailbox → Immediate → AutoVsync の順で選び、高リフレッシュに対応。
- **`SceneApp::on_raw_motion`** — 生のデバイスモーションを配送。
- **`DeclarativeApp::on_build`** フック。

## [0.2.4] - 2026-06-26

### Added
- IME 変換候補ウィンドウを caret 位置にアンカー。

### Changed
- **グリフ・シェイピングキャッシュ**で UI 再描画を高速化（`sabitori-text`）。

## [0.2.3] - 2026-06-19

### Added
- **カラー絵文字を実色で描画** — glyph シェーダにカラーグリフ分岐を追加。

## [0.2.2] - 2026-06-17

### Added
- **DockGroup** (`sabitori-widgets::DockGroup` / `DockAxis` / `drop_split`) —
  N枚のパネルを1つのフロート矩形へ束ね、単一軸(Row/Col)で並べて一体移動/
  リサイズし、ペイン間の継ぎ目をドラッグ可能なスプリッタにする純幾何ウィジェット。
  `WindowDragState` と同じく id・ヒットテスト・描画を知らない。`pane_rect`/
  `splitter_rect`/`drag_splitter`(最小幅クランプ)/`move_by`/`set_size`/
  `split_pane`/`remove`/`drop_split`。ユニットテスト18件。パネル合体
  =分割ドッキングの基盤。
- `window_drag::set_rect` — タイル配置用に位置＋寸法を上書き。
- **FocusManager** (`sabitori-widgets::FocusManager` / `FocusChange` /
  `FocusKeyResult`) — 複数 text_input のフォーカス管理の一般化。
  `HashMap<id, TextInputState>` + フォーカス中 id を所有し、
  クリックでフォーカス移動/喪失（`handle_press`）、Tab/Shift+Tab の
  順送り（登録順、`tab_navigation` で無効化可）、キー/文字/IME イベントの
  フォーカス先ルーティング（`on_key`/`on_char`/`on_ime_*`）、
  `wants_keyboard()`（egui の `wants_keyboard_input()` 相当）、
  カーソル点滅（`tick`/`cursor_visible_for`）を提供。Enter は
  `FocusKeyResult::Submit(id)`、Escape は `Escape(id)` で**ホストに委ねる**
  （勝手に確定/blur しない）。IME 変換中の Enter/Tab は解釈しない。
  埋め込みホストのダイアログ入力・検索ボックス・rename 向け。
  ユニットテスト 11 件。
- **ColorPicker** (`sabitori-widgets::ColorPickerState` / `ColorPickerStyle`) —
  プリセットパレット格子 + RGB 微調整（`NumericInputState` を 3 ch 内蔵
  再利用、0–255 sRGB 表示）+ プレビューの複合ウィジェット。スウォッチは
  `handle_click`、RGB ドラッグ/直接入力は NumericInput と同じポインタ
  プロトコル（`on_pointer_down/move/up` + `on_key`/`on_char`）。
  `Color` が線形 RGB を持つため、表示・入力は新設の `Color::to_srgb8()` /
  既存の `from_srgb8` で往復する。ユニットテスト 9 件。
- `Color::to_srgb8()` (`sabitori-core`) — 線形 → sRGB 8bit の逆変換
  （`from_srgb8` の対）。RGB 値のユーザー向け表示用。往復テスト付き。
- **DropdownState** (`sabitori-widgets::DropdownState` / `DropdownEvent`) —
  element-id 駆動の dropdown/select（egui `ComboBox` 相当）。既存の
  `Dropdown` は画面座標 `Rect` 自前管理の immediate 系で declarative/
  埋め込みホストから使いにくかった（巡回ボタン代替の原因）。MenuBar と
  同じ「state ↔ visuals 分離」方式で、`trigger()`（選択中ラベル + ▼）、
  `menu_inline()`（レイアウトフロー展開、位置計算不要）、
  `overlay_at(anchor, …)`（`BuildResult::region_rect` のアンカー矩形に
  絶対配置 + 全画面バックドロップ、下端で収まらなければ上に展開）、
  `handle_click()` → `Opened/Closed/Selected(i)/Ignored`。
  スタイルは既存 `DropdownStyle` を共用。ユニットテスト 8 件。
- **DatePicker** (`sabitori-widgets::DatePickerState` / `DatePickerStyle`) —
  年月ヘッダ（◀▶ 月送り）+ カレンダー格子の簡易日付選択（工程表・
  タイムライン用）。chrono 非依存（閏年 + Sakamoto 法の曜日計算を内蔵、
  `is_leap_year`/`days_in_month`/`weekday` も公開）。`handle_click` が
  月送りを内部処理し、日セルで `Some((y, m, d))` を返す。
  ユニットテスト 10 件。
- **slider_sync** (`sabitori::slider_sync`) — 埋め込みホスト向け Slider
  配送ヘルパー（`scroll_sync` と同系）。`SliderState` はトラックの
  スクリーン座標を要求するが、埋め込みホストはそれを `BuildResult` から
  しか知れない — これが「Slider があるのに ±ステッパーで代替」の原因
  だったので、`HashMap<id, SliderState>` × `BuildResult` の突き合わせを
  公式化: `route_press`（ヒット id のトラックでドラッグ開始）/
  `route_move`（ドラッグ中の追従、トラック外も可）/ `route_release` /
  `any_dragging`（ポインタキャプチャ判定）。GPU 不要のユニットテスト 3 件。
- `BuildResult::region_rect(id)` (`sabitori-core`) — レイアウト結果から
  id 指定で hit region の矩形を引く。Slider のトラック座標・Dropdown
  オーバーレイのアンカー等、埋め込みホストの座標取得の公式口。
- **progress_bar / labeled_progress_bar** (`sabitori-core::forms`、
  re-export は `form_progress_bar` / `labeled_progress_bar`) — div ベースの
  GUI 塗りつぶしバーの公式化（`tui::progress_bar` のテキスト版とは別物）。
  占積率・進捗率の頻出パターン。fraction は 0–1 にクランプ、fill は
  Percent 幅なので外側を `.w()` で自由にサイズできる。
- `examples/cad_widgets.rs` に Phase-2c ウィジェット一式を追加:
  FocusManager の 2 フィールド（Tab 巡回 / Enter 確定 / IME）、
  ColorPicker、DropdownState（inline モード）、DatePicker、
  SliderState + `labeled_slider`、`labeled_progress_bar`。
- **scroll_sync** (`sabitori::scroll_sync`) — declarative ランナーを使わず
  build→GPU パイプラインを直接駆動する埋め込みホスト向けの
  ScrollView 状態同期ヘルパー。`patch_scroll_offsets`（overflow_scroll
  要素への id 合成 + 状態登録 + オフセット注入）/ `apply_scroll_measures`
  （レイアウト実測の content/viewport を状態へ反映）/ `route_wheel`
  （ポインタ直下のスクロールコンテナへのホイール配送）/ `tick_all`。
  declarative ランナー内部の private 実装をこのモジュールへ抽出して
  委譲したので、ランナーと埋め込みホストの挙動は常に一致する。
  GPU 不要のユニットテスト 3 件付き。
- `MeasureCache::len()` / `is_empty()` — 「リサイズ時にクリアする」運用の
  テストと肥大診断用。
- **UiOverlayRenderer** (`sabitori-gpu::UiOverlayRenderer`) — surface /
  device を所有しない軽量 UI レンダラー。自前の winit ループ + wgpu
  パイプラインを持つホストアプリが、既存 device と surface
  texture への render pass に sabitori UI（rect 群 + glyph）を重ね描き
  するための埋め込み口。base / overlay の 2 層を 1 つの instance buffer に
  同居させ `draw_base()` / `draw_overlay()` で範囲描画する。
  `globals_bind_group()` は `TextRenderer::render_glyphs` にそのまま渡せる。
  headless GPU テスト 3 件付き。`EmbeddedRunner` と違い 2 つ目の surface を
  作らないので、同一ウィンドウ上の 3D シーンと安全に共存できる。
- **MenuBar** (`sabitori-widgets::MenuBarState` / `MenuDef` / `MenuBarStyle`) —
  水平メニューバー (File/Edit/View…)。クリックでドロップダウン展開、
  オープン中のホバーで隣メニューへ切替、1段サブメニュー（フライアウト）、
  ショートカット表示、セパレータ。`MenuItemDef` を ContextMenu と共用し、
  `submenu` フィールド + `.with_submenu()` / `.has_submenu()` を追加。
  オーバーレイは「不可視のバー複製」を同一レイアウトで重ねる方式なので、
  ウィジェットが要素の実座標を知らなくてもドロップダウンがラベル直下に揃う。
- **NumericInput** (`sabitori-widgets::NumericInputState` +
  `sabitori-core::forms::numeric_input`) — egui `DragValue` 相当。
  横ドラッグで増減（`step`/px、slop 内のクリックは値を変えない）、
  クリックでテキスト編集モード（`TextInputState` を内蔵再利用 — カーソル/
  選択/IME そのまま）、`min`/`max`/`precision`/`suffix`（"mm" 等の単位表示）、
  f64 ベース。Enter 確定 / Escape キャンセル、数値文字フィルタ付き。
- **CollapsingHeader** (`sabitori-core::forms::collapsing_header` /
  `collapsing_section`) — 折りたたみセクション。開閉状態は app 持ちの
  `bool`、ヘッダ id のクリックでトグルする stateless builder。
- **ポインタ/キーボード排他 API** — egui の `wants_pointer_input()` /
  `wants_keyboard_input()` 相当:
  - `BuildResult::hit_region_at(x, y)` / `BuildResult::wants_pointer(x, y)`
    （sabitori-core）。
  - `UiCapture { wants_pointer, wants_keyboard }` +
    `DeclarativeApp::on_ui_capture(capture)` — runtime（declarative /
    scene_app 両方）が hover・focus・drag・レイアウト変化のたびに push する
    スナップショット。3D ホスト (SceneApp) はこれを見てカメラ操作と UI を
    排他する。装飾だけの背景 div は捕捉しない — ポインタをブロックしたい
    パネルには `.id()` を付ける。
- `DeclarativeApp::on_hover_change(id)` — hover 要素が変わった瞬間の push 通知
  （`ctx.hovered` の毎フレーム read の補完）。MenuBar のホバー切替が使う。
- `Element::basis(d)` — CSS `flex-basis` の builder（`ElementStyle::flex_basis`、
  default `Auto`）。
- `Cursor::ResizeEw` — 水平リサイズカーソル（NumericInput のドラッグ表示用）。
- example `cad_widgets` — MenuBar + NumericInput + checkbox +
  collapsing_section + `flex_1().overflow_scroll()` リストの CAD 向けデモ。

### Fixed
- **高さ 0 に潰れた scroll/hidden コンテナが子を clip 無しで漏らす件** —
  `flex_1().overflow_scroll()` リストが兄弟に高さを食い潰されて 0 になると、
  `emit_commands` の zero-size 早期 return が PushClip を積まずに子へ再帰し、
  数百行が画面全体とウィンドウ下端を越えて描画されていた（利用側の
  ドックパネルで観測）。零サイズの clip コンテナはサブツリーごと cull する
  ように修正。padding が content box を零面積にするケースも同様に cull。
  併せて bridge の `is_clipped` が退化 clip（幅/高さ 0 — 重ならない入れ子
  clip の交差等）を「全てを clip」と判定するようにし、GPU インスタンスの
  `clip_rect` の `w==0||h==0` =「clip 無し」センチネルと衝突して clip が
  無効化される経路を遮断した（BUGS.md 2026-06-12 の件）。
- **`flex_1()` を Tailwind `flex-1` (`flex: 1 1 0%`) と同義に修正** —
  従来は `flex_grow: 1` のみで `flex_basis: auto` のままだったため、
  flex base size がコンテンツ高さになり、`flex_1().overflow_scroll()` が
  スロットをはみ出して兄弟を押し潰し、スクロールがロックされていた
  （BUGS.md 2026-05-10 の件、根本修正）。明示の Px 高さ workaround は不要に。
  コンテンツ起点で伸ばしたい場合は `.grow(1.0)`（basis auto のまま）を使う。
- examples: 古い `RectInstance` フィールド構成に追従（`rotation` / `clip_rect` の
  追加、`_pad0` を `f32` 化）。`anim` / `effects` / `gpu_flex` / `hello` / `layout` /
  `showcase` / `text` がコンパイル不可だった件。ライブラリ API への影響なし。

## [0.2.1] - 2026-06-15

### Added
- **端末用キーを配送** — `ArrowUp` / `ArrowDown` を追加し、`F1`〜`F12` /
  `PageUp` / `PageDown` / `Insert` を届けるようにした。

## [0.2.0] - 2026-06-06

### Added
- SceneApp ランタイムに自動スクロールを実装。`overflow_scroll` コンテナを毎フレーム
  登録し、カーソル下の領域へホイールをルーティング、慣性/スプリングと上限クランプを
  managed scroll state で管理する（DeclarativeApp ランタイム同等）。これまで SceneApp
  ではホイールが `on_scroll` に丸投げされるだけで `overflow_scroll` が効かなかった。
  アプリ側は `.overflow_scroll()` を付けるだけでよい。

## [0.1.8] - 2026-06-05

### Fixed
- 別ウィンドウから pointer が入るとカーソルが再設定されない件 (#8):
  `WindowEvent::CursorEntered` を処理して `last_cursor` を無効化し、直後の
  `CursorMoved` で必ず自分のカーソルを再設定させる。winit は macOS の cursor
  rects を使わないため OS が境界でカーソルをリセットせず、`apply_cursor` の
  dedup が stale な `last_cursor` を信じて前ウィンドウのカーソル（I-beam 等）を
  残してしまっていた。

## [0.1.7] - 2026-06-04

### Added
- Element ごとのフォント指定 `.font_family(name)` — generic / app-preferred の
  解決を上書きして、その要素のテキストを**名前付きフェイス**で shaping する。
  フォントピッカーが各行を自フォントでプレビューする（Word 方式）等に使う。
  指定フェイスに無いグリフは通常の fallback チェーンで描画。
- Framework 描画のスクロールバー `.scrollbar(color)` — `overflow_scroll`
  コンテナの右端に、コンテンツが縦に溢れている間だけ細い丸サムを描画。
  managed scroll state のアニメ済みオフセットに追従して滑らかに動く。
  hit region を追加しないため click/wheel ルーティングは不変
  （インジケータのみ・ドラッグ不可。`None` デフォルトで既存アプリは無変化）。

## [0.1.6] - 2026-06-04

### Fixed
- 日本語フォントの fallback と、DPR 変更時の glyph atlas flush。
  （リリース時に CHANGELOG 更新が漏れていたため遡って記載。）

## [0.1.5] - 2026-06-03

### Fixed
- グリッド/ターミナル状レイアウトのテキスト選択コピーを修正 (#7):
  - `selected_text()` を要素 index ではなく**視覚的ジオメトリ**で連結
    — 1 セル 1 要素のレイアウト（ターミナルグリッド等）で行コピーが
    縦書きになっていた件。行が下がった時のみ改行、行内の x-gap は
    空白に復元（空セルは要素として出ないため推定）。
  - Cmd 押下時に `event.text` の文字を `CharInput` として流さない
    — `Cmd+C`/`Cmd+V` がコピペ＋リテラル `c`/`v` 入力を両方起こしていた件
    （Option/Alt は実文字を出すため維持、Ctrl は元々 control char で除外）。
  - コピー以外のキー入力で選択を解除（裸の修飾キー `Key::Other` は除外）
    — paste 後に選択ハイライトが残り新しいテキストに重なって描画される件。

### Added
- テーマ対応の可読なテキスト選択 — `DeclarativeApp::selection_style() -> Option<(Color, Color)>`。
  選択ハイライトを app 提供の `(bg, fg)` で描画し、選択中グリフを `fg` に recolor して
  可読性を確保。`None` (default) は従来の半透明 system blue のままで後方互換 (#5)。

## [0.1.4] - 2026-06-02

### Added
- **テーマ対応の可読なテキスト選択** — `DeclarativeApp::selection_style()`。

## [0.1.3] - 2026-06-02

### Fixed
- `overflow_scroll` コンテナの子が viewport に潰されず自然なサイズを保つように
  （スクロールが効かなかった件）

## [0.1.2] - 2026-06-02

### Added
- `ViewContext.mono_advance` — 等幅セルの実 advance を計測して公開

## [0.1.1] - 2026-06-02

### Added
- 等幅フォントの family 上書き API (`preferred_monospace_family`)

### Fixed
- HiDPI でテキストがボケる — グリフを device scale factor でラスタライズ

## [0.1.0] - 初回リリース (baseline)

最初に公開するバージョン。さびとり (sabitori) は Warp 風の TUI デザインを
GPU レンダリングの GUI として表現する Rust フレームワーク。
以下は初回リリース時点での機能セット。

### Added

#### レンダリング / GPU (`sabitori-gpu`, `sabitori-scene`)
- wgpu ベースの 2D レンダラ + WASM/WebGL2 対応
- 3D シーンシェーダー + `OrbitCamera`
- linear gradient / arc・ring SDF primitive / `translate_x`・`translate_y`
- overflow clip を per-fragment scissor で実装（部分はみ出しも GPU でカット）
- backdrop blur trait + `NSVisualEffectView` attach（macOS）
- surface サイズを `max_texture_dimension_2d` でクランプ
- opacity cascade（premultiplied）

#### テキスト (`sabitori-text`, `sabitori-markdown`)
- cosmic-text ベースのテキスト整形・計測
- グリフ品質向上（サブピクセル整列 + 輝度補正コントラスト）
- 日本語 / CJK フォント対応 + Noto Sans JP Regular 同梱
- `max_lines` による切り詰め（UTF-8 境界安全）
- テキストドラッグ選択 + Cmd+C コピー（macOS）
- markdown レンダリング + 孤立マーカー除去 + 画像 fallback truncation

#### レイアウト / 宣言的 API (`sabitori-layout`, `sabitori-core`)
- taffy ベースのレイアウトエンジン
- `DeclarativeApp` 宣言的 API + `extra_windows`（複数 NSWindow）
- absolute positioning
- `target_frame_interval`（default 8ms / ~120Hz）
- extra_windows への 3D scene hooks

#### ウィジェット / UI (`sabitori-widgets`, `sabitori-anim`, `sabitori-style`)
- file manager（flat sidebar / keyboard nav / scroll）
- context menu / modal overlay / theme presets + opacity
- form controls + focus system（Tab・Shift+Tab / IME ルーティング）
- `SliderState` / `VirtualList` / `EmbeddedRunner`
- 画像レンダリング（`image_url`）
- `MotionState` + easing / `SplashPreset`（10 種の splash アニメ）
- window_icon trait / Cursor preference（opt-in）

#### 入力 (`sabitori-input`)
- IME / 日本語入力 / プログラム制御スクロールの基盤
- Pointer 抽象 — タッチ + ピンチ + 慣性 + バウンス + 2D スクロール

#### ネットワーク (`sabitori-net`)
- 127.0.0.1 宛に `SABITORI_LOCAL_BEARER` で auth 付与

#### パフォーマンス
- `lazy_render` モード — idle 時の 60fps 描画ループを停止
  （scroll spring / fling 中は redraw 継続）

#### ライセンス / ドキュメント
- MIT LICENSE + 全クレートに license フィールド統一
- cargo-deny（AGPL/GPL 系を排除）/ cargo-about / NOTICE / 第三者ライセンス html
- README / ROADMAP（英語版 + 日本語版 + 言語切替リンク）

[Unreleased]: https://github.com/Mutafika/sabitori/compare/v0.67.0...HEAD
[0.67.0]: https://github.com/Mutafika/sabitori/compare/v0.66.2...v0.67.0
[0.66.2]: https://github.com/Mutafika/sabitori/compare/v0.66.1...v0.66.2
[0.66.1]: https://github.com/Mutafika/sabitori/compare/v0.66.0...v0.66.1
[0.66.0]: https://github.com/Mutafika/sabitori/compare/v0.65.1...v0.66.0
[0.65.1]: https://github.com/Mutafika/sabitori/compare/v0.65.0...v0.65.1
[0.65.0]: https://github.com/Mutafika/sabitori/compare/v0.64.4...v0.65.0
[0.64.4]: https://github.com/Mutafika/sabitori/compare/v0.64.3...v0.64.4
[0.64.3]: https://github.com/Mutafika/sabitori/compare/v0.64.2...v0.64.3
[0.64.2]: https://github.com/Mutafika/sabitori/compare/v0.64.1...v0.64.2
[0.64.1]: https://github.com/Mutafika/sabitori/compare/v0.64.0...v0.64.1
[0.64.0]: https://github.com/Mutafika/sabitori/compare/v0.63.0...v0.64.0
[0.63.0]: https://github.com/Mutafika/sabitori/compare/v0.62.0...v0.63.0
[0.62.0]: https://github.com/Mutafika/sabitori/compare/v0.61.0...v0.62.0
[0.61.0]: https://github.com/Mutafika/sabitori/compare/v0.60.0...v0.61.0
[0.60.0]: https://github.com/Mutafika/sabitori/compare/v0.59.0...v0.60.0
[0.59.0]: https://github.com/Mutafika/sabitori/compare/v0.58.0...v0.59.0
[0.58.0]: https://github.com/Mutafika/sabitori/compare/v0.57.0...v0.58.0
[0.57.0]: https://github.com/Mutafika/sabitori/compare/v0.56.0...v0.57.0
[0.56.0]: https://github.com/Mutafika/sabitori/compare/v0.55.0...v0.56.0
[0.55.0]: https://github.com/Mutafika/sabitori/compare/v0.54.0...v0.55.0
[0.54.0]: https://github.com/Mutafika/sabitori/compare/v0.53.1...v0.54.0
[0.53.1]: https://github.com/Mutafika/sabitori/compare/v0.53.0...v0.53.1
[0.53.0]: https://github.com/Mutafika/sabitori/compare/v0.52.0...v0.53.0
[0.52.0]: https://github.com/Mutafika/sabitori/compare/v0.51.0...v0.52.0
[0.51.0]: https://github.com/Mutafika/sabitori/compare/v0.50.0...v0.51.0
[0.50.0]: https://github.com/Mutafika/sabitori/compare/v0.49.0...v0.50.0
[0.49.0]: https://github.com/Mutafika/sabitori/compare/v0.48.0...v0.49.0
[0.48.0]: https://github.com/Mutafika/sabitori/compare/v0.47.0...v0.48.0
[0.47.0]: https://github.com/Mutafika/sabitori/compare/v0.46.5...v0.47.0
[0.46.5]: https://github.com/Mutafika/sabitori/compare/v0.46.4...v0.46.5
[0.46.4]: https://github.com/Mutafika/sabitori/compare/v0.46.3...v0.46.4
[0.46.3]: https://github.com/Mutafika/sabitori/compare/v0.46.2...v0.46.3
[0.46.2]: https://github.com/Mutafika/sabitori/compare/v0.46.1...v0.46.2
[0.46.1]: https://github.com/Mutafika/sabitori/compare/v0.46.0...v0.46.1
[0.46.0]: https://github.com/Mutafika/sabitori/compare/v0.45.0...v0.46.0
[0.45.0]: https://github.com/Mutafika/sabitori/compare/v0.44.0...v0.45.0
[0.44.0]: https://github.com/Mutafika/sabitori/compare/v0.43.0...v0.44.0
[0.43.0]: https://github.com/Mutafika/sabitori/compare/v0.42.0...v0.43.0
[0.42.0]: https://github.com/Mutafika/sabitori/compare/v0.41.1...v0.42.0
[0.41.1]: https://github.com/Mutafika/sabitori/compare/v0.41.0...v0.41.1
[0.41.0]: https://github.com/Mutafika/sabitori/compare/v0.40.0...v0.41.0
[0.40.0]: https://github.com/Mutafika/sabitori/compare/v0.39.0...v0.40.0
[0.39.0]: https://github.com/Mutafika/sabitori/compare/v0.38.0...v0.39.0
[0.38.0]: https://github.com/Mutafika/sabitori/compare/v0.37.0...v0.38.0
[0.37.0]: https://github.com/Mutafika/sabitori/compare/v0.36.0...v0.37.0
[0.36.0]: https://github.com/Mutafika/sabitori/compare/v0.35.0...v0.36.0
[0.35.0]: https://github.com/Mutafika/sabitori/compare/v0.34.2...v0.35.0
[0.34.2]: https://github.com/Mutafika/sabitori/compare/v0.34.1...v0.34.2
[0.34.1]: https://github.com/Mutafika/sabitori/compare/v0.34.0...v0.34.1
[0.34.0]: https://github.com/Mutafika/sabitori/compare/v0.33.0...v0.34.0
[0.33.0]: https://github.com/Mutafika/sabitori/compare/v0.32.0...v0.33.0
[0.32.0]: https://github.com/Mutafika/sabitori/compare/v0.31.0...v0.32.0
[0.31.0]: https://github.com/Mutafika/sabitori/compare/v0.30.0...v0.31.0
[0.30.0]: https://github.com/Mutafika/sabitori/compare/v0.29.1...v0.30.0
[0.29.1]: https://github.com/Mutafika/sabitori/compare/v0.29.0...v0.29.1
[0.29.0]: https://github.com/Mutafika/sabitori/compare/v0.28.0...v0.29.0
[0.28.0]: https://github.com/Mutafika/sabitori/compare/v0.27.0...v0.28.0
[0.27.0]: https://github.com/Mutafika/sabitori/compare/v0.26.0...v0.27.0
[0.26.0]: https://github.com/Mutafika/sabitori/compare/v0.25.0...v0.26.0
[0.25.0]: https://github.com/Mutafika/sabitori/compare/v0.24.0...v0.25.0
[0.24.0]: https://github.com/Mutafika/sabitori/compare/v0.23.0...v0.24.0
[0.23.0]: https://github.com/Mutafika/sabitori/compare/v0.22.1...v0.23.0
[0.22.1]: https://github.com/Mutafika/sabitori/compare/v0.22.0...v0.22.1
[0.22.0]: https://github.com/Mutafika/sabitori/compare/v0.21.0...v0.22.0
[0.21.0]: https://github.com/Mutafika/sabitori/compare/v0.20.1...v0.21.0
[0.20.1]: https://github.com/Mutafika/sabitori/compare/v0.20.0...v0.20.1
[0.20.0]: https://github.com/Mutafika/sabitori/compare/v0.19.0...v0.20.0
[0.19.0]: https://github.com/Mutafika/sabitori/compare/v0.18.0...v0.19.0
[0.18.0]: https://github.com/Mutafika/sabitori/compare/v0.17.0...v0.18.0
[0.17.0]: https://github.com/Mutafika/sabitori/compare/v0.16.1...v0.17.0
[0.16.1]: https://github.com/Mutafika/sabitori/compare/v0.16.0...v0.16.1
[0.16.0]: https://github.com/Mutafika/sabitori/compare/v0.15.0...v0.16.0
[0.15.0]: https://github.com/Mutafika/sabitori/compare/v0.14.2...v0.15.0
[0.14.2]: https://github.com/Mutafika/sabitori/compare/v0.14.1...v0.14.2
[0.14.1]: https://github.com/Mutafika/sabitori/compare/v0.14.0...v0.14.1
[0.14.0]: https://github.com/Mutafika/sabitori/compare/v0.13.0...v0.14.0
[0.13.0]: https://github.com/Mutafika/sabitori/compare/v0.12.0...v0.13.0
[0.12.0]: https://github.com/Mutafika/sabitori/compare/v0.11.2...v0.12.0
[0.11.2]: https://github.com/Mutafika/sabitori/compare/v0.11.1...v0.11.2
[0.11.1]: https://github.com/Mutafika/sabitori/compare/v0.11.0...v0.11.1
[0.11.0]: https://github.com/Mutafika/sabitori/compare/v0.10.0...v0.11.0
[0.10.0]: https://github.com/Mutafika/sabitori/compare/v0.9.0...v0.10.0
[0.9.0]: https://github.com/Mutafika/sabitori/compare/v0.8.0...v0.9.0
[0.8.0]: https://github.com/Mutafika/sabitori/compare/v0.7.0...v0.8.0
[0.7.0]: https://github.com/Mutafika/sabitori/compare/v0.6.2...v0.7.0
[0.6.2]: https://github.com/Mutafika/sabitori/compare/v0.6.1...v0.6.2
[0.6.1]: https://github.com/Mutafika/sabitori/compare/v0.6.0...v0.6.1
[0.6.0]: https://github.com/Mutafika/sabitori/compare/v0.5.1...v0.6.0
[0.5.1]: https://github.com/Mutafika/sabitori/compare/v0.5.0...v0.5.1
[0.5.0]: https://github.com/Mutafika/sabitori/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/Mutafika/sabitori/compare/v0.3.21...v0.4.0
[0.3.21]: https://github.com/Mutafika/sabitori/compare/v0.3.20...v0.3.21
[0.3.20]: https://github.com/Mutafika/sabitori/compare/v0.3.19...v0.3.20
[0.3.19]: https://github.com/Mutafika/sabitori/compare/v0.3.18...v0.3.19
[0.3.18]: https://github.com/Mutafika/sabitori/compare/v0.3.17...v0.3.18
[0.3.17]: https://github.com/Mutafika/sabitori/compare/v0.3.16...v0.3.17
[0.3.16]: https://github.com/Mutafika/sabitori/compare/v0.3.15...v0.3.16
[0.3.15]: https://github.com/Mutafika/sabitori/compare/v0.3.14...v0.3.15
[0.3.14]: https://github.com/Mutafika/sabitori/compare/v0.3.13...v0.3.14
[0.3.13]: https://github.com/Mutafika/sabitori/compare/v0.3.12...v0.3.13
[0.3.12]: https://github.com/Mutafika/sabitori/compare/v0.3.11...v0.3.12
[0.3.11]: https://github.com/Mutafika/sabitori/compare/v0.3.10...v0.3.11
[0.3.10]: https://github.com/Mutafika/sabitori/compare/v0.3.9...v0.3.10
[0.3.9]: https://github.com/Mutafika/sabitori/compare/v0.3.8...v0.3.9
[0.3.8]: https://github.com/Mutafika/sabitori/compare/v0.3.7...v0.3.8
[0.3.7]: https://github.com/Mutafika/sabitori/compare/v0.3.6...v0.3.7
[0.3.6]: https://github.com/Mutafika/sabitori/compare/v0.3.5...v0.3.6
[0.3.5]: https://github.com/Mutafika/sabitori/compare/v0.3.4...v0.3.5
[0.3.4]: https://github.com/Mutafika/sabitori/compare/v0.3.3...v0.3.4
[0.3.3]: https://github.com/Mutafika/sabitori/compare/v0.3.2...v0.3.3
[0.3.2]: https://github.com/Mutafika/sabitori/compare/v0.3.1...v0.3.2
[0.3.1]: https://github.com/Mutafika/sabitori/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/Mutafika/sabitori/compare/v0.2.23...v0.3.0
[0.2.24]: https://github.com/Mutafika/sabitori/compare/v0.2.23...v0.2.24
[0.2.23]: https://github.com/Mutafika/sabitori/compare/v0.2.22...v0.2.23
[0.2.22]: https://github.com/Mutafika/sabitori/compare/v0.2.21...v0.2.22
[0.2.21]: https://github.com/Mutafika/sabitori/compare/v0.2.20...v0.2.21
[0.2.20]: https://github.com/Mutafika/sabitori/compare/v0.2.19...v0.2.20
[0.2.19]: https://github.com/Mutafika/sabitori/compare/v0.2.18...v0.2.19
[0.2.18]: https://github.com/Mutafika/sabitori/compare/v0.2.17...v0.2.18
[0.2.17]: https://github.com/Mutafika/sabitori/compare/v0.2.16...v0.2.17
[0.2.16]: https://github.com/Mutafika/sabitori/compare/v0.2.15...v0.2.16
[0.2.15]: https://github.com/Mutafika/sabitori/compare/v0.2.14...v0.2.15
[0.2.14]: https://github.com/Mutafika/sabitori/compare/v0.2.13...v0.2.14
[0.2.13]: https://github.com/Mutafika/sabitori/compare/v0.2.12...v0.2.13
[0.2.12]: https://github.com/Mutafika/sabitori/compare/v0.2.11...v0.2.12
[0.2.11]: https://github.com/Mutafika/sabitori/compare/v0.2.10...v0.2.11
[0.2.10]: https://github.com/Mutafika/sabitori/compare/v0.2.9...v0.2.10
[0.2.9]: https://github.com/Mutafika/sabitori/compare/v0.2.8...v0.2.9
[0.2.8]: https://github.com/Mutafika/sabitori/compare/v0.2.7...v0.2.8
[0.2.7]: https://github.com/Mutafika/sabitori/compare/v0.2.6...v0.2.7
[0.2.6]: https://github.com/Mutafika/sabitori/compare/v0.2.5...v0.2.6
[0.2.5]: https://github.com/Mutafika/sabitori/compare/v0.2.4...v0.2.5
[0.2.4]: https://github.com/Mutafika/sabitori/compare/v0.2.3...v0.2.4
[0.2.3]: https://github.com/Mutafika/sabitori/compare/v0.2.2...v0.2.3
[0.2.2]: https://github.com/Mutafika/sabitori/compare/v0.2.1...v0.2.2
[0.2.1]: https://github.com/Mutafika/sabitori/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/Mutafika/sabitori/compare/v0.1.8...v0.2.0
[0.1.8]: https://github.com/Mutafika/sabitori/compare/v0.1.7...v0.1.8
[0.1.7]: https://github.com/Mutafika/sabitori/compare/v0.1.6...v0.1.7
[0.1.6]: https://github.com/Mutafika/sabitori/compare/v0.1.5...v0.1.6
[0.1.5]: https://github.com/Mutafika/sabitori/compare/v0.1.4...v0.1.5
[0.1.4]: https://github.com/Mutafika/sabitori/compare/v0.1.3...v0.1.4
[0.1.3]: https://github.com/Mutafika/sabitori/compare/v0.1.2...v0.1.3
[0.1.2]: https://github.com/Mutafika/sabitori/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/Mutafika/sabitori/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/Mutafika/sabitori/releases/tag/v0.1.0
