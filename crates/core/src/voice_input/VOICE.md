# 篝火本地语音包 / Campfire offline speech pack

Windows x64，仅在手动开启、游戏前台时使用。模型、推理库均为独立第三方资源，不适用篝火源码许可证。安装请求只下载下列公开发布物，不发送录音、转写、游戏信息或身份。下载约 181 MB，解开约 258 MB，建议预留 550 MB。

## 从篝火安装

点输入框右下角的麦克风，选「下载并校验 · 181 MB」。可以关掉面板，稍后再看进度、速度和预计剩余时间。只有点「开启语音输入」才启用收音。下载、安装和更新都不会修改麦克风权限。

- 连接超时为 20 秒。连续 60 秒没有下载进展会中断本次请求。每份压缩包最多尝试 3 次，整次安装限时 60 分钟。服务器支持有效的分段请求时，同次安装可接着下载。
- 点「取消安装」后可再次下载，未装好且报错时可点「重试安装」。下次安装只复用已经完整下载且重新校验通过的压缩包，未完成的一份从头下载。安装成功后会清理这两份缓存。
- 提示「重新安装未完成」且仍有原语音包时，可直接点「开启语音输入」。若启动时提示「语音包校验未通过」，请补齐正确的离线文件或点「重新安装」。
- 只有安装需要联网时，下载器才查询代理。优先使用现有 `HTTPS_PROXY`，其次为 `ALL_PROXY`，未配置时读取当前用户的 Windows HTTPS 静态代理。支持 `NO_PROXY` 和部分系统绕行规则，不会修改代理设置。
- 若只勾选了 Windows 自动检测，系统确认未发现自动代理后可直接下载。无法确认时会提示 `V-WPAD`，可稍后再试。篝火不会执行自动配置脚本或代填代理凭据。遇到 `V-AUTO`、`V-PROXY` 或 `V-H407` 可改用离线安装。

## 离线安装和移除

从下方两个 k2-fsa 发布包解出五个文件，与本说明 `VOICE.md` 一起直接放入 `%LOCALAPPDATA%\Campfire\v1\voice-pack`，不要保留压缩包外层目录或 `lib` 子目录。下载失败后补齐文件，再打开语音面板，检测到更新的文件后会重新校验。看到「开启语音输入」即可使用。

完全退出篝火后可以从这个路径移除语音包。若仅在 campfire-core.exe 旁放置 voice-pack，更新程序时可能丢失。两份同时存在时优先用户目录。启动语音前匹配每个运行文件的 SHA-256。校验值固定在篝火源码 pack.rs，来自开发时下载的上游文件，不表示作者提供了数字签名。

## 来源与许可

- [SenseVoiceSmall](https://huggingface.co/FunAudioLLM/SenseVoiceSmall) by FunAudioLLM / FunASR, Alibaba Tongyi Speech Lab. [FunASR Model License v1.1 and SenseVoiceSmall clarification](https://github.com/QwenAudio/SenseVoice/blob/995f3f014d60436dd3f0272b1cad4daa6a46d35c/MODEL_LICENSE.md). [k2-fsa INT8 ONNX conversion, 2024-07-17](https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-sense-voice-zh-en-ja-ko-yue-int8-2024-07-17.tar.bz2). Copy model.int8.onnx and tokens.txt.
- [sherpa-onnx 1.12.23](https://github.com/k2-fsa/sherpa-onnx/releases/download/v1.12.23/sherpa-onnx-v1.12.23-win-x64-shared-MD-Release.tar.bz2) by k2-fsa contributors. [Apache 2.0](https://github.com/k2-fsa/sherpa-onnx/blob/v1.12.23/LICENSE). Copy lib/sherpa-onnx-c-api.dll, lib/onnxruntime.dll and lib/onnxruntime_providers_shared.dll into the same folder.
- [ONNX Runtime 1.23.2](https://github.com/microsoft/onnxruntime/tree/v1.23.2) by Microsoft Corporation. [MIT](https://github.com/microsoft/onnxruntime/blob/v1.23.2/LICENSE) and [third-party notices](https://github.com/microsoft/onnxruntime/blob/v1.23.2/ThirdPartyNotices.txt).

No voice binaries are included in Campfire's source distribution. If redistributing the optional pack, include the corresponding license texts and third-party notices.
