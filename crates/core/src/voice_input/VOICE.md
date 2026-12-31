# 篝火本地语音包 / Campfire offline speech pack

Windows x64，仅在手动开启、游戏前台时使用。模型、推理库均为独立第三方资源，不适用篝火源码许可证。安装请求只下载下列公开发布物，不发送录音、转写、游戏信息或身份。下载约 181 MB，解开约 258 MB，建议预留 550 MB。

离线安装时将下列五个文件和许可说明放入 `%LOCALAPPDATA%\Campfire\v1\voice-pack`。完全退出篝火后可以从这个路径移除语音包。若仅在 campfire-core.exe 旁放置 voice-pack，更新程序时可能丢失。两份同时存在时优先用户目录。启动语音前匹配每个文件的 SHA-256。校验值固定在篝火源码 pack.rs，来自开发时下载的上游文件，不表示作者提供了数字签名。

- [SenseVoiceSmall](https://huggingface.co/FunAudioLLM/SenseVoiceSmall) by FunAudioLLM / FunASR, Alibaba Tongyi Speech Lab. [FunASR Model License v1.1 and SenseVoiceSmall clarification](https://github.com/QwenAudio/SenseVoice/blob/995f3f014d60436dd3f0272b1cad4daa6a46d35c/MODEL_LICENSE.md). [k2-fsa INT8 ONNX conversion, 2024-07-17](https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-sense-voice-zh-en-ja-ko-yue-int8-2024-07-17.tar.bz2). Copy model.int8.onnx and tokens.txt.
- [sherpa-onnx 1.12.23](https://github.com/k2-fsa/sherpa-onnx/releases/download/v1.12.23/sherpa-onnx-v1.12.23-win-x64-shared-MD-Release.tar.bz2) by k2-fsa contributors. [Apache 2.0](https://github.com/k2-fsa/sherpa-onnx/blob/v1.12.23/LICENSE). Copy lib/sherpa-onnx-c-api.dll, lib/onnxruntime.dll and lib/onnxruntime_providers_shared.dll into the same folder.
- [ONNX Runtime 1.23.2](https://github.com/microsoft/onnxruntime/tree/v1.23.2) by Microsoft Corporation. [MIT](https://github.com/microsoft/onnxruntime/blob/v1.23.2/LICENSE) and [third-party notices](https://github.com/microsoft/onnxruntime/blob/v1.23.2/ThirdPartyNotices.txt).

No voice binaries are included in Campfire's source distribution. If redistributing the optional pack, include the corresponding license texts and third-party notices.
