# Kraken Collector
IoTのためのデータ収集/ブローカー アプリケーション

![logo](./assets/kraken-logo-300.png)

# Introduction
Kraken CollectorはIoT向けのデータ収集アプリケーションとして開発されました。[Kraken Broker](https://github.com/bathtimefish/kraken_broker_python/)と組み合わせて利用することができます。

Kraken Collector/Brokerを利用するとエッジIoTセンサからHTTPやMQTT経由で送信されるデータをクラウドおよびオンプレミスな環境で受け取り、データの加工、データベースへの格納、ユーザーへの通知等の業務に応じた処理をデータドリブンで実現することができます。

Krakenでできることをよく使われている既存のサービスに例えるならば、AWS IoTとLambdaのシンプルな組み合わせに似ています。Kraken Collector/Brokerはそれをオープンソースでコンパクトに実装できます。

# Why Kraken?
私は長年クライアントのニーズに応じたIoTシステムの開発に携わってきました。その多くはAWS IoTやAzure IoT Hubなどのクラウドサービスが持つ豊富な機能によって開発可能なものでしたが、いくつかのプロジェクトにはそれらクラウドサービスがフィットしないものがありました。

"サブスクリプションコストを最小化したい"、"クラウドサービスが未だに信用できない"、"すべてのリソースを作業現場内で管理したい"など、クラウドサービスが持つスケーラビリティや安定性よりも運用コストや専有性を優先するニーズは特定の業種では未だに多くあります。

そして、そのような業種ほどセンシングテクノロジーやデータ蓄積を導入するメリットが大きい場合がありますが、クラウドサービスを利用した時点でそれらのニーズを叶えることができません。IoTをスタートするためにはセンサー、クラウド、アプリケーションなどに複数のコストと準備期間を費やす必要があり、特にクラウドの仕組みが大掛かりで too muchとなるケースが多くあります。

Krakenはこの問題を解決し、小さくIoTをスタートするために開発されました。Kraken Collector/BrokerはAWS IoTやLamdaを使って実現できるIoTの仕組みをRaspberry Piのような低リソースなコンピュータ上でオンプレミスに小さく動作させることができます。

Krakenの各機能は、私がIoTシステムを開発してきた中で利用してきた機能や体験の中でよく使ったもののみをコンパクトに実装しました。多機能性よりもIoTバックグランドシステムに必要最低限の機能を迅速に構築できることにフォーカスしています。

今までIoTが行き届いていなかった業務に対して、Krakenがそのメリットを届けられることを期待しています。

# Kraken Collector
[Kraken Collector](https://github.com/bathtimefish/kraken_collector)はエッジIoTセンサからデータを収集するためのアプリケーションで、複数の通信プロトコルとデータソースをサポートしています。

- HTTP Webhooks
- MQTT
- Websocket
- iBeacon (Bluetooth Low Energy)
- Serial Communication（シリアル通信）
- TextFile Monitoring（テキストファイル監視）
- Camera（USBカメラキャプチャ）
- Email（SMTPサーバー）
- BraveJIG（IoTエッジルーター） - 有償サポート
- TCP Server（TCPサーバー）
- gRPC Server（gRPCサーバー）

もしあなたの仕事に他のプロトコルが必要な場合、新しい[collector](https://github.com/bathtimefish/kraken_collector/tree/main/src/collectors)を開発することでKraken Collectorを拡張することができます。

Kraken CollectorはRustで開発されており、[Kraken Broker](https://github.com/bathtimefish/kraken_broker_python)に対応するgRPCクライアントとして軽量/スケーラブルに動作します。

# Getting started
ここでは最初のチュートリアルとして、Kraken Collector/Broker をセットアップして起動し、最初のデータを受信してみます。

## Setup Broker
Brokerをcloneします
```bash
git clone https://github.com/bathtimefish/kraken_broker_python
cd kraken_broker_python
```

BrokerをSlackブローカーとして起動するための環境変数を設定します
```bash
export PYTHONDONTWRITEBYTECODE=1 export KRAKENB_DEBUG=1 export KRAKENB_GRPC_HOST=[::]:50051 export KRAKENB_SLACK_URL=[YOUR_SLACK_WEBHOOK_URL]
```

```bash
sudo apt update
sudo apt install -y protobuf-compiler libudev-dev libssl-dev libdbus-1-dev pkg-config
```

Brokerを起動します
```bash
python ./src/main.py
```

以下のようなログが表示されると起動が成功しています
```plaintext
INFO:root:gRPC server was started on `[::]:50051`
INFO:root:KRAKEN BROKER is running as debug mode.
```

## Setup Collector
リポジトリをクローンします
```bash
git clone https://github.com/bathtimefish/kraken_collector
cd kraken_collector
```

Collectorをビルドします
```bash
sudo apt install -y protobuf-compiler libudev-dev libssl-dev libdbus-1-dev pkg-config clang
cargo build
```

CollectorをWebhookレシーバとして起動するための環境変数を設定します
```bash
export KRKNC_BROKER_HOST=http://[::1]:50051 export KRKNC_WEBHOOK_PATH=webhook export KRKNC_WEBHOOK_PORT=3000
```

Collectorを起動します
```bash
RUST_LOG=error,main=debug cargo run --bin main
```

以下のようなログが表示されると起動が成功しています
```plaintext
[2024-01-01T00:00:00Z INFO  main] KRAKEN Collector -- The Highlevel Data Collector -- boot sequence start.
[2024-01-01T00:00:00Z DEBUG main::service] starting webhook collector service...
[2024-01-01T00:00:00Z DEBUG main::service] collector service started.
[2024-01-01T00:00:00Z DEBUG main::collectors::webhook] Webhook server was started and is listening on http://0.0.0.0:3000
```

## Send data to Collector
Collectorにデータを送信します
```bash
curl -X POST -H "Content-Type: application/json" -d '{"id":"101", "name":"env-sensor", "temp":"25.6", "hum":"52.4"}' http://localhost:3000/webhook
```

Slackで以下のようなメッセージが受信できたなら、Kraken Collector/Brokerは正常に動作しています
```plaintext
kind=collector, provider=webhook, payload={"id":"101", "name":"env-sensor", "temp":"25.6", "hum":"52.4"}
```

# Collector settings
Collectorの機能は環境変数で設定します。現在以下の環境変数が定義されています

- `KRKNC_BROKER_HOST`
- `KRKNC_BROKER_EXTRA_HOSTS`
- `KRKNC_WEBHOOK_PATH`
- `KRKNC_WEBHOOK_PORT`
- `KRKNC_MQTT_TOPIC`
- `KRKNC_MQTT_CONFIG_PATH`
- `KRKNC_WEBSOCKET_HOST`
- `KRKNC_IBEACON_FILTER_DURATION_SEC`
- `KRKNC_IBEACON_ALLOWED_UUID_FILTER_PATH`
- `KRKNC_SERIAL_DEVICE_NAME`
- `KRKNC_SERIAL_PORT`
- `KRKNC_SERIAL_BAUDRATE`
- `KRKNC_SERIAL_TIMEOUT_SEC`
- `KRKNC_TEXTFILE_TARGET_FILE_PATH`
- `KRKNC_TEXTFILE_MONITOR_DIR_PATH`
- `KRKNC_TEXTFILE_GET_INTERVAL_SEC`
- `KRKNC_TEXTFILE_MONITORING_MODE`
- `KRKNC_TEXTFILE_ALLOW_CREATE`
- `KRKNC_TEXTFILE_ALLOW_MODIFY`
- `KRKNC_TEXTFILE_REMOVE_CREATED_FILE_AFTER_READ`
- `KRKNC_TEXTFILE_REMOVE_FILES_EXCEPT_MODIFIED_AFTER_READ`
- `KRKNC_TEXTFILE_REMOVE_ALL_FILES_AFTER_READ`
- `KRKNC_TEXTFILE_REMOVE_ALL_FOLDER_AFTER_READ`
- `KRKNC_CAMERA_CAPTURE_INTERVAL_SEC`
- `KRKNC_CAMERA_NAME`
- `KRKNC_CAMERA_JPEG_QUALITY`
- `KRKNC_CAMERA_INDEX`
- `KRKNC_EMAIL_HOST_ADDR`
- `KRKNC_EMAIL_SMTP_PORT`
- `KRKNC_EMAIL_MAX_MESSAGE_SIZE`
- `KRKNC_EMAIL_MAX_ATTACHMENT_SIZE`
- `KRKNC_EMAIL_DOMAIN`
- `KRKNC_EMAIL_AUTH_REQUIRED`
- `KRKNC_EMAIL_ALLOWED_SENDERS`
- `KRKNC_EMAIL_TLS_ENABLED`
- `KRKNC_EMAIL_TLS_CERT_PATH`
- `KRKNC_EMAIL_TLS_KEY_PATH`
- `KRKNC_EMAIL_TLS_REQUIRE`
- `KRKNC_TCP_HOST`
- `KRKNC_TCP_PORT`
- `KRKNC_TCP_BUFFER_SIZE`
- `KRKNC_GRPC_HOST`
- `KRKNC_GRPC_PORT`

## for Broker
### KRKNC_BROKER_HOST
BrokerのURLを指定します。多くの場合次のような設定で良いはずです。

```bash
KRKNC_BROKER_HOST=http://[::1]:50051
```

### KRKNC_BROKER_EXTRA_HOSTS
コレクタが送るものすべての写しを受け取るBrokerを、カンマ区切りのURLで指定します（任意）。役目の違うBrokerを並べるときに使います。例えば、アラートを出すBrokerと履歴を貯めるBroker:
```bash
KRKNC_BROKER_HOST=http://127.0.0.1:50051
KRKNC_BROKER_EXTRA_HOSTS=http://127.0.0.1:50061
```
- 主のBrokerは `KRKNC_BROKER_HOST` のままです。コレクタが使う応答はこのBrokerのものです（WebhookやgRPCの送り手への返事、デバイスへ返すアクションなど）。
- 追加のBrokerへは、主のBrokerが受け取ってから写しを送ります。主のBrokerが止まっている間は、追加のBrokerにも送りません（送信の失敗を知らされた送り手は送り直すことがあり、そのとき追加のBrokerに同じものが2度貯まるため）。
- 追加のBrokerの応答は使いません。追加のBrokerが止まっていても遅くても、主のBrokerへの送信は待たされず、失敗にもなりません。追加のBrokerごとに最大1024件・64 MiBの待ち行列を持ち、1本の接続で順番どおりに送ります（接続は5秒、応答は30秒まで待つ）。それを超えた写しは捨てます。受け取られなかった写しは送り直しません。失敗と捨てた数は、1分に1回まで警告としてログに出します。
- 主のBrokerと重複したURLは除くので、同じBrokerに同じものを2度送ることはありません。大文字と小文字、既定のポート、末尾の `/`、ループバックの呼び方（`localhost`・`127.0.0.1`・`[::1]`）だけが違うURLも同じBrokerとみなします。スキームとホストのないURL（例: `127.0.0.1:50061`）と、ポートが数でないURLは、起動時にログに出して除きます。
- 送ったものを自分で記録しているコレクタのサポートは、その記録から各Brokerへ送り、追加のBrokerが止まっていた間の分も後から届けることがあります。各サポートの文書を参照してください。

## Webhooks
Webhook機能は `KRKNC_WEBHOOK_PATH` `KRKNC_WEBHOOK_PORT`を設定することで利用可能となります。
### KRKNC_WEBHOOK_PATH
Webhook URLのパスを設定します。`KRKNC_WEBHOOK_PATH=webhook` の場合、 `http://localhost/webhook` がWebhook URLとなります。
### KRKNC_WEBHOOK_PORT

Webhookのポート番号を設定します（既定: 2792）。
## MQTT
MQTT Broker機能は `KRKNC_MQTT_CONFIG_PATH`（と `KRKNC_MQTT_TOPIC`）を設定することで利用可能となります。MQTT Brokerの待ち受けアドレスは環境変数ではなく、rumqttdのコンフィグファイル（`[v4.1]` の `listen`、例: `0.0.0.0:1883`）で設定します。

**注意:** TLSには対応していません。MQTT BrokerはTLSなしでビルドされており、コンフィグファイルにTLSの設定（`[v4.N.tls]`・`[v5.N.tls]`・`[ws.N.tls]`・`[bridge.transport.tls]`）があると、コレクタはMQTT Brokerを起動しません（TLSのつもりの待ち受けが平文を受け付けないようにするため）。他のネットワーク系コレクタと同様に、信頼できないネットワークでは `127.0.0.1` で待ち受けるか、ポートを保護してください。
### KRKNC_MQTT_TOPIC
MQTTトピック名を設定します。

### KRKNC_MQTT_CONFIG_PATH
CollectorのMQTT Broker機能は[rumqttd](https://github.com/bytebeamio/rumqtt/tree/main/rumqttd)をベースにしています。`KRKNC_MQTT_CONFIG_PATH`はrumqttdのカスタムコンフィグファイルのパスを指定します。
## Websocket
Websocket Server機能は `KRKNC_WEBSOCKET_HOST` を設定することで利用可能となります。
### KRKNC_WEBSOCKET_HOST
Websocket Serverのホストアドレスを指定します。多くの場合、次のような設定で良いはずです。

```bash
KRKNC_WEBSOCKET_HOST=0.0.0.0:2794
```

## iBeacon
iBeacon機能は `KRKNC_IBEACON_ALLOWED_UUID_FILTER_PATH` を設定することで利用可能となります。
### KRKNC_IBEACON_FILTER_DURATION_SEC
重複したビーコン検出を防ぐためのフィルタ期間を秒単位で設定します。
### KRKNC_IBEACON_ALLOWED_UUID_FILTER_PATH
フィルタリング用の許可されたビーコンUUIDを含むYAMLファイルのパスを指定します。

## シリアル通信
シリアル通信機能は `KRKNC_SERIAL_DEVICE_NAME` を設定することで利用可能となります。
### KRKNC_SERIAL_DEVICE_NAME
シリアルデバイスの説明的な名前を設定します。
### KRKNC_SERIAL_PORT
シリアルポートのパスを指定します。多くの場合、次のような設定で良いはずです。
```bash
KRKNC_SERIAL_PORT=/dev/ttyACM0
```
### KRKNC_SERIAL_BAUDRATE
シリアル通信のボーレートを設定します（デフォルト: 9600）。
### KRKNC_SERIAL_TIMEOUT_SEC
シリアル読み取り操作のタイムアウトを秒単位で指定します。

## テキストファイル監視
テキストファイル監視機能は `KRKNC_TEXTFILE_MONITOR_DIR_PATH` を設定することで利用可能となります。

### KRKNC_TEXTFILE_TARGET_FILE_PATH
読み取り対象のファイルパスを指定します（デフォルト: "data/data.txt"）。

### KRKNC_TEXTFILE_MONITOR_DIR_PATH
ファイル変更を監視するディレクトリパスを指定します（デフォルト: "data/"）。

### KRKNC_TEXTFILE_GET_INTERVAL_SEC
時間ベースの監視の間隔を秒単位で設定します（デフォルト: 10）。

### KRKNC_TEXTFILE_MONITORING_MODE
監視モードを設定します: "time_interval" または "event_driven"（デフォルト: "time_interval"）。

### KRKNC_TEXTFILE_ALLOW_CREATE
ファイル作成イベントの監視を有効にします（デフォルト: true）。

### KRKNC_TEXTFILE_ALLOW_MODIFY
ファイル更新イベントの監視を有効にします（デフォルト: true）。

### KRKNC_TEXTFILE_REMOVE_CREATED_FILE_AFTER_READ
作成されたファイルを読み取り後に削除します（デフォルト: false）。

### KRKNC_TEXTFILE_REMOVE_FILES_EXCEPT_MODIFIED_AFTER_READ
読み取り後に変更されたファイル以外をすべて削除します（デフォルト: false）。

### KRKNC_TEXTFILE_REMOVE_ALL_FILES_AFTER_READ
読み取り後にすべてのファイルを削除します（デフォルト: false）。

### KRKNC_TEXTFILE_REMOVE_ALL_FOLDER_AFTER_READ
読み取り後にフォルダ全体を削除します（デフォルト: false）。

## Camera
Camera機能は `KRKNC_CAMERA_CAPTURE_INTERVAL_SEC` を設定することで利用可能となります。

撮影したフレームは JPEG にしてブローカーに送ります。

| 項目 | 内容 |
|---|---|
| `content_type` | `image/jpeg` |
| `metadata` | `{"format": "image/jpeg", "camera_name": "...", "width": 1920, "height": 1080}`（`width` / `height` は送ったフレームの大きさ） |
| `payload` | JPEG のバイト列 |

> 3.0.0 で `payload` を無圧縮の RGB24 から JPEG に変更しました。2.x の `payload` を RGB として扱っていたブローカーは、JPEG として読むように変更してください。

### KRKNC_CAMERA_CAPTURE_INTERVAL_SEC
カメラスナップショットの間隔を秒単位で設定します。多くの場合、次のような設定で良いはずです。
```bash
KRKNC_CAMERA_CAPTURE_INTERVAL_SEC=5
```

### KRKNC_CAMERA_NAME
`metadata` の `camera_name` に入れる名前を設定します（省略時はカメラの製品名）。同じ型番のカメラを付けた複数の collector をブローカー側で区別するときに使います。
```bash
KRKNC_CAMERA_NAME=dock
```

### KRKNC_CAMERA_JPEG_QUALITY
JPEG の品質を 1〜100 で設定します（デフォルト: 85）。小さくするとデータ量が減り、画質が下がります。
```bash
KRKNC_CAMERA_JPEG_QUALITY=85
```

### KRKNC_CAMERA_INDEX
使うカメラの番号を設定します（Linux では `/dev/videoN` の N）。省略時は番号の小さい順に試し、最初に開けたカメラを使います。Linux の USB カメラは映像用の装置（例: `/dev/video0`）のほかに映像を取り込めない付加情報用の装置（例: `/dev/video1`）も作りますが、省略時はこれを飛ばします。カメラを複数つないでいて、どれを使うかを決めたいときに設定します。
```bash
KRKNC_CAMERA_INDEX=0
```

## Email (SMTP Server)
Emailコレクタは組み込みSMTPサーバーを実行し、メールを受信してブローカーに転送します。この機能は `KRKNC_EMAIL_HOST_ADDR` と `KRKNC_EMAIL_SMTP_PORT` を設定することで利用可能となります。

コレクタは受信メールを解析し、以下の情報を抽出します:
- 送信者IPアドレス
- From/To/Cc/Bccアドレス
- 件名と本文（テキストおよびHTML）
- 添付ファイル（Base64エンコーディング）
- メタデータ（タイムスタンプ、メッセージID）

### KRKNC_EMAIL_HOST_ADDR
SMTPサーバーがリッスンするホストアドレスを指定します（デフォルト: "0.0.0.0"）。
```bash
KRKNC_EMAIL_HOST_ADDR=0.0.0.0
```

### KRKNC_EMAIL_SMTP_PORT
SMTPサーバーのポート番号を設定します（デフォルト: 587）。
```bash
KRKNC_EMAIL_SMTP_PORT=587
```

### KRKNC_EMAIL_MAX_MESSAGE_SIZE
メールメッセージの最大サイズをバイト単位で設定します（デフォルト: 10485760 = 10MB）。
```bash
KRKNC_EMAIL_MAX_MESSAGE_SIZE=10485760
```

### KRKNC_EMAIL_MAX_ATTACHMENT_SIZE
添付ファイルの最大サイズをバイト単位で設定します（デフォルト: 5242880 = 5MB）。この制限を超える添付ファイルはスキップされます。
```bash
KRKNC_EMAIL_MAX_ATTACHMENT_SIZE=5242880
```

### KRKNC_EMAIL_DOMAIN
SMTPサーバーのドメイン名を設定します（デフォルト: "localhost"）。将来の実装のために予約されています。
```bash
KRKNC_EMAIL_DOMAIN=localhost
```

### KRKNC_EMAIL_AUTH_REQUIRED
SMTP認証要件を有効にします（デフォルト: false）。将来の実装のために予約されています。
```bash
KRKNC_EMAIL_AUTH_REQUIRED=false
```

### KRKNC_EMAIL_ALLOWED_SENDERS
許可された送信者のメールアドレスまたはドメインをカンマ区切りで指定します。空の場合、すべての送信者が許可されます。
```bash
KRKNC_EMAIL_ALLOWED_SENDERS=trusted@example.com,admin@example.org
```

### KRKNC_EMAIL_TLS_ENABLED
TLS/SSL暗号化を有効にします（デフォルト: false）。将来の実装のために予約されています。
```bash
KRKNC_EMAIL_TLS_ENABLED=false
```

### KRKNC_EMAIL_TLS_CERT_PATH
TLS証明書ファイルのパスを指定します。将来の実装のために予約されています。
```bash
KRKNC_EMAIL_TLS_CERT_PATH=/path/to/cert.pem
```

### KRKNC_EMAIL_TLS_KEY_PATH
TLS秘密鍵ファイルのパスを指定します。将来の実装のために予約されています。
```bash
KRKNC_EMAIL_TLS_KEY_PATH=/path/to/key.pem
```

### KRKNC_EMAIL_TLS_REQUIRE
すべての接続でTLSを必須にします（デフォルト: false）。将来の実装のために予約されています。
```bash
KRKNC_EMAIL_TLS_REQUIRE=false
```

**メールペイロードの例:**
```json
{
  "ipaddr": "192.168.1.100",
  "from": "sender@example.com",
  "to": ["recipient@example.com"],
  "subject": "Test Email",
  "body": "This is a test email.",
  "timestamp": "2024-01-01T12:00:00+00:00",
  "message_id": "<abc123@example.com>",
  "attachments": [
    {
      "name": "document.pdf",
      "mime_type": "application/pdf",
      "size": 1024,
      "data": "Base64EncodedData..."
    }
  ]
}
```

## BraveJIG（IoTエッジルーター）
BraveJIGコレクタは、ワイヤレスセンサネットワーク向けの高性能IoTエッジルーターであるBraveJIG USBルーターとの統合を提供します。

**注意:** BraveJIGサポートは有償機能として提供されています。セットアップ方法およびアクセスについてはメンテナーにお問い合わせください。

## TCP Server（TCPサーバー）
TCP Serverコレクタは受信したTCP接続を待ち受け、受信したrawバイトデータをブローカーに転送します。この機能は `KRKNC_TCP_HOST` を設定することで利用可能となります。

コレクタは複数のTCPクライアントへの同時接続を受け付け、受信した各データチャンクをバイナリペイロード（`application/octet-stream`）としてブローカーに転送します。主な用途はIoTセンサからのrawバイナリデータの受信です。

**注意:** TCPはストリーム指向のプロトコルであり、メッセージの境界を保証しません。クライアントがバッファサイズを超えるデータを送信した場合、複数のgRPCメッセージに分割されてブローカーに届きます。バッファサイズ以内の小さなセンサーデータの場合は実用上問題ありません。

### KRKNC_TCP_HOST
TCPサーバーがリッスンするホストアドレスを指定します。この変数を設定するとTCPコレクタが有効になります（デフォルト: "0.0.0.0"）。
```bash
KRKNC_TCP_HOST=0.0.0.0
```

### KRKNC_TCP_PORT
TCPサーバーのポート番号を設定します（デフォルト: 9000）。
```bash
KRKNC_TCP_PORT=9000
```

### KRKNC_TCP_BUFFER_SIZE
接続ごとの読み取りバッファサイズをバイト単位で設定します（デフォルト: 4096）。1回の送信で大きなデータを受け取る場合はこの値を増やしてください。
```bash
KRKNC_TCP_BUFFER_SIZE=4096
```

**ブローカーに送信されるメタデータ:**
```json
{
  "peer_addr": "192.168.1.100:54321"
}
```

**netcatを使った利用例:**
```bash
echo "sensor data" | nc 127.0.0.1 9000
printf '\x00\x01\x02\x03\xFF' | nc 127.0.0.1 9000
```

## gRPC Server（gRPCサーバー）
gRPCコレクタはgRPCでデータを受信し、ブローカーに転送します。この機能は `KRKNC_GRPC_HOST` を設定することで利用可能となります。

コレクタはブローカーと同じ `kraken.KrakenService`（`proto/kraken.proto`）を提供します。送信側はブローカーに対するのと同じように、コレクタの `ProcessKrakenRequest` を呼び出します。リクエストはそのままブローカーに転送され、ブローカーのレスポンスが送信側に返されます。そのため、すでにブローカーへ送信しているプログラムは、変更なしでコレクタに向けることができます。

他のコレクタと異なり、`collector_name`・`content_type`・`metadata` は送信側が設定します。ブローカーは `collector_name` で処理を振り分けるため、指定された値のまま転送します。空の場合は `grpc` が使われます。

ブローカーがエラーを返した場合は、同じステータスコードとメッセージが送信側に返されます。ブローカーに接続できない場合、送信側は `UNAVAILABLE` を受け取ります。

**注意:** 他のネットワーク系コレクタと同様に、サーバーは認証なしの平文gRPCです。信頼できないネットワークでは `127.0.0.1` で待ち受けるか、ポートを保護してください。メッセージサイズの上限は4 MiB（gRPCのデフォルト）です。`KRKNC_BROKER_HOST` にコレクタ自身のgRPCポートを指定しないでください。

### KRKNC_GRPC_HOST
gRPCサーバーがリッスンするホストアドレスを指定します。この変数を設定するとgRPCコレクタが有効になります。
```bash
KRKNC_GRPC_HOST=0.0.0.0
```

### KRKNC_GRPC_PORT
gRPCサーバーのポート番号を設定します（デフォルト: 50052）。
```bash
KRKNC_GRPC_PORT=50052
```

**[grpcurl](https://github.com/fullstorydev/grpcurl)を使った利用例:**（grpcurlのJSONでは `payload` はbase64）
```bash
grpcurl -plaintext -import-path proto -proto kraken.proto \
  -d '{"collector_name":"my-sensor","content_type":"application/json","metadata":"{}","payload":"eyJ0ZW1wIjoyNS42fQ=="}' \
  127.0.0.1:50052 kraken.KrakenService/ProcessKrakenRequest
```
