# FishMeeting for Windows

Windows 11 x64 便携版。下载对应版本的 ZIP，完整解压到本地文件夹，双击 fishmeeting.exe。请将所有 DLL 和声纹模型留在程序旁边。如果系统提示缺少运行库，请安装 [Microsoft Visual C++ x64 运行库](https://aka.ms/vs/17/release/vc_redist.x64.exe)。

## 第一次记录

1. 进入「模型与服务」，使用邀请码，或填写豆包语音密钥和兼容 OpenAI 接口的文本模型配置。
2. 回到「会议库」，填写可选的会议名称和项目。默认录制电脑声音，麦克风按需勾选。
3. 需要记录演示画面时选择窗口。结束录制后，可在会议详情查看转写、纪要与行动项。

程序使用本地目录 %LOCALAPPDATA%\FishMeeting 保存会议、声纹和配置。API 密钥保存在本机 settings.json 中，请勿分享该文件。使用云服务时，相应的音频、文字或选定的截图会发送到配置的服务商。录制前请征得参会者同意。

## 使用邀请码

在「模型与服务」粘贴与安装包对应的完整 `FM2-` 邀请码，点「启用」。旧版 `FM1-` 码仅适用于旧安装包。

默认只在本次运行期间生效。在个人电脑上可勾选「在这台电脑上记住授权」，应用只缓存这份配置的加密授权。点击「退出邀请」清除授权并恢复自己的模型。

## 从源码构建

在安装了 Rust stable MSVC、Windows SDK 和 Visual Studio C++ Build Tools 的 Windows x64 电脑上，从仓库根目录运行以下 PowerShell 命令。

~~~powershell
cd Windows
cargo test --release --locked
.\prepare.ps1
.\package.ps1
~~~

便携包和 SHA256SUMS 位于 target\dist。脚本会校验模型及 Microsoft ONNX Runtime 下载文件的 SHA-256，并从解压后的目录运行合成音频声纹推理和首页布局自检。系统音频采集、蓝牙设备切换和窗口捕获仍需在有真实设备的电脑上验证。

## 组件

- [ReDimNet2+ ONNX](https://huggingface.co/suprim/redimnet2-plus-onnx) 使用 Apache 2.0 许可。
- [Microsoft ONNX Runtime 1.22.0](https://www.nuget.org/packages/Microsoft.ML.OnnxRuntime/1.22.0) 使用 MIT 许可，随附第三方声明。
