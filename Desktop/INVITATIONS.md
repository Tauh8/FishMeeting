# 制作邀请版安装包

Mac 和 Windows 使用同一份邀请密文。发行者在 Mac 上生成随机邀请码，用它加密当前选中的模型连接、语音参数和对应的 API Key。通用词典、项目、声纹索引、TOS 密钥、点名名单、个人提示词和会议内容不参与分享。共享语音密钥的用户使用同一个火山引擎语音账户，可能拥有该账户下的声纹管理权限。两个平台使用相同的连接和模型选择逻辑。

## 邀请包格式

当前格式为 FM2。每次生成时，系统随机数发生器分别生成 32 字节邀请码密钥、32 字节盐和 12 字节随机数。邀请码由 `FM2-` 及未填充的 Base64URL 密钥组成。使用 [HKDF-SHA-256](https://www.rfc-editor.org/rfc/rfc5869) 按盐及邀请用途派生独立的包密钥，再使用 [AES-256-GCM-SIV](https://www.rfc-editor.org/rfc/rfc8452) 加密并认证配置。

`profile.fm` 仅包含 `FM2.` 和 Base64URL 编码的盐、随机数、密文与认证标签。接收端先验证再使用配置。已有的 FM2 邀请文件与原邀请码可以继续配对使用。FM1 不兼容。请通过不同渠道提供文件与邀请码。

## 准备凭据

只把邀请码交给信任的人。持有安装包和邀请码的人能够取得配置中的 API Key，调用会记在这些密钥的账户上。建议为邀请单独创建服务商密钥，并设置额度上限。要停止旧邀请的访问，请在服务商后台撤销或轮换对应密钥。重新打包或删除旧版下载链接无法撤回已发出的凭据。

## 生成与核对

在安装了 Rust 版的 Mac 上设置好要分享的模型。以下操作在仓库根目录执行。给每批新邀请码指定不同的本地目录。

```bash
private_dir="$HOME/Library/Application Support/FishMeeting/Invitations"
mkdir -p "$private_dir"
out="$private_dir/$(date +%Y%m%d-%H%M%S)"
cargo build --locked --release --manifest-path Desktop/Cargo.toml
Desktop/target/release/fishmeeting --create-invitation "$out"
cp "$out/profile.fm" Desktop/src/invite/profile.fm
Desktop/package.sh
build/macos-rust/FishMeeting.app/Contents/MacOS/fishmeeting-rust --verify-invitation "$out"
Desktop/dmg.sh
```

如果接收方使用新版公开客户端，只需执行到 `--create-invitation`，把生成的 `profile.fm` 和对应的邀请码分开发送即可。

若希望收到邀请码即可使用，请用独立的本地工作区制作邀请包。完成后还原空白的 `profile.fm`，公开构建仅接受空文件。生成的 `邀请码.txt` 留在本地，勿放入仓库、安装包、日志或 CI 变量。Windows 构建会读取同一份密文。可在后续版本继续使用这份文件，或将文件清空以停止内置这份配置。

## 在接收端使用

打开「设置 → 模型与服务 → 使用邀请码」。如果安装包未附带邀请配置，先选择收到的 `profile.fm`。粘贴邀请码并启用。应用在本地解密，不向服务商发送邀请码。默认只在当前进程使用。退出邀请后恢复个人配置。

勾选「在这台电脑上记住授权」才会保存加密的包密钥。如果手动选择了邀请文件，勾选后还会在应用数据目录保存一份密文 `model-invite-profile.fm`。Windows 使用当前用户的 DPAPI。Mac 使用随机本机密钥，分别保存加密的授权记录和受文件权限限制的密钥，不使用钥匙串。Mac 上若同时取得这两个文件和安装包，仍能使用该配置。公共电脑请保持默认设置。

- 授权记录在应用数据目录中的 `model-invite-v2.json`。
- Mac 的本机密钥在 `~/Library/Application Support/FishMeeting/LocalAccess/invite-v2.key`，权限为 0600。
- 「退出邀请」会清除本机缓存和对应的本机密钥。新版不读取旧版的明文记住记录，成功启用新版邀请或主动清除记录时会移除旧记录。
- 生成者的 `邀请码.txt` 供本人分发，请与安装包分开保管。个人模型配置的存储方式不变。
