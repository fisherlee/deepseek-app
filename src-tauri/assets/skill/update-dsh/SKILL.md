---
name: update-dsh
description: 更新 DeepSeek Harness 的 dsh 运行环境到最新版或指定版本。当用户说「更新 dsh」「更新 deepseek harness」「更新 deepseek」「update dsh」「update deepseek harness」「update deepseek」或类似含义时，使用本技能执行更新。
whenToUse: 用户要求更新 dsh / deepseek / deepseek harness（或英文 update dsh / update deepseek / update deepseek harness）时
---

# 更新 DeepSeek Harness（dsh）

1. 执行更新命令（脚本会自动读取发布清单并校验版本；不传版本号 = 更新到最新版，传版本号 = 更新到指定版本）：
   ```bash
   DSH_ENV_FILE="{{ENV_FILE}}" "{{NODE}}" "{{SCRIPT}}" [版本号]
   ```
2. 根据脚本输出向用户说明结果：
   - 输出「当前已是最新版本 X，无需更新」→ 告诉用户当前已是最新
   - 输出「已请求更新到 X，服务将自动重启」→ 告诉用户更新已开始，服务会自动重启，稍后即可使用新版本
   - 其他输出/报错 → 原样转述给用户
