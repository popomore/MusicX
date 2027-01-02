import type { ProductCopy } from "../site-kit/types";

export const messages = {
  copy: {
    title: "MusicX | Mac 菜单栏音乐播放器，支持 MCP 控制",
    description:
      "用 MusicX 在 macOS 菜单栏播放音乐、查看同步歌词、管理本地歌单。通过 MyGo 插件接入音乐源，还可以让智能体通过 MCP 点歌和调整播放队列。",
    eyebrow: "MusicX for macOS",
    headline: ["Mac 菜单栏", "音乐播放器"],
    intro: "在菜单栏控制播放，用智能体搜索和选歌，通过插件接入不同音乐平台。",
    imageAlt: "MusicX 播放器，显示专辑封面、歌曲信息、同步歌词、进度条和播放控制。",
    imageCaption: "macOS 上的 MusicX 播放器。",
    highlights: [
      {
        title: "菜单栏播放",
        description: "通过播放器或 macOS 媒体键控制播放。",
      },
      {
        title: "智能体控制",
        description: "通过 MCP 搜索、播放歌曲和管理队列。",
      },
      {
        title: "音乐源插件",
        description: "使用兼容的 MyGo 插件连接不同音乐平台。",
      },
    ],
    story: {
      label: "智能体控制",
      title: "通过智能体\n控制播放",
      paragraphs: [
        "支持通过 MCP 客户端搜索歌曲、开始播放、添加队列和调整音量。",
        "在「设置 → 智能体」中配置 Codex 或 Claude Code。其他 MCP 客户端也可以使用 MusicX 提供的连接信息。",
      ],
      quoteLabel: "指令示例",
      quote: "播放一首周杰伦的歌，再加两首到队列。",
    },
    featuresTitle: "播放功能",
    features: [
      {
        title: "关闭窗口后继续播放",
        description:
          "关闭播放器窗口不会停止播放。点击菜单栏图标可重新打开，也能用媒体键和 macOS「正在播放」控制音乐。",
      },
      {
        title: "封面、歌词和音质",
        description: "查看专辑封面和同步歌词，浏览专辑与艺人，选择可用音质。具体内容由音乐源提供。",
      },
      {
        title: "歌单与播放历史",
        description: "收藏歌曲、创建本地歌单、查看播放历史。部分音乐源支持导入歌单。",
      },
    ],
    detail: {
      title: "音乐源插件",
      description:
        "MusicX 支持兼容的 MyGo 音乐插件。从目录或 GitHub 仓库添加音乐源，需要时再登录对应账号。",
      items: ["歌曲搜索", "专辑与艺人信息", "账号登录", "歌单导入", "同步歌词"],
      note: "具体功能、可播放内容、音质和账号要求取决于音乐源，部分来源仅提供试听。MusicX 初次启动不附带默认音乐源。",
    },
    stepsTitle: "安装与设置",
    steps: [
      {
        title: "安装 MusicX",
        description: "下载 macOS 预览版，打开磁盘映像，将 MusicX 拖到「应用程序」。",
      },
      {
        title: "添加一个音乐源",
        description: "打开「设置 → 音乐源」，添加兼容插件，并按需要连接账号。",
      },
      {
        title: "连接智能体",
        description: "打开「设置 → 智能体」配置客户端，然后重启客户端。",
      },
    ],
    faqTitle: "常见问题",
    faq: [
      {
        question: "MusicX 自带音乐服务吗？",
        answer:
          "初次启动不附带默认音乐源，需要自行添加兼容的 MyGo 插件。账号、订阅、地区和播放要求由各音乐服务决定。",
      },
      {
        question: "连不上音乐源怎么办？",
        answer:
          "先确认音乐源插件已安装，并按需登录。如果连服务商的官网也打不开，可以用公开域名检查 DNS 和 TLS。不要粘贴播放链接、账号信息或令牌。",
        link: { href: "https://chuo.me/network", label: "用 Network 检查域名（英文）" },
      },
      {
        question: "哪些智能体可以控制 MusicX？",
        answer:
          "macOS 应用提供 Codex 和 Claude Code 自动配置。其他支持 Streamable HTTP 的 MCP 客户端，可使用「设置 → 智能体」中的连接配置。",
      },
      {
        question: "关闭播放器窗口后会怎样？",
        answer: "音乐继续播放。点击菜单栏图标可重新打开播放器；选择「退出 MusicX」会结束播放。",
      },
      {
        question: "有 iPhone 版本下载吗？",
        answer:
          "源码项目包含 iPhone 应用。本页提供的是 macOS 预览版，iPhone 构建说明可在源码仓库查看。",
      },
    ],
    downloadTitle: "下载 MusicX",
    downloadDescription: "下载 macOS 预览版，或在 GitHub 查看源码。",
  } satisfies ProductCopy,
  mcp: {
    link: "连接 Codex 或 Claude Code",
    title: "在 Mac 上用 Codex 或 Claude Code 控制 MusicX｜MCP 配置指南",
    description:
      "在 macOS 上给 MusicX 添加音乐源，通过 MCP 连接 Codex 或 Claude Code。用对话查看播放状态、搜索歌曲并加入队列。",
    headline: "用智能体控制 MusicX",
    intro:
      "在 Codex 或 Claude Code 里问一句正在播放什么，再搜一首歌加入队列。MusicX 通过 Mac 本机的 MCP 连接接收这些指令。",
    setup: "在 Mac 上建立连接",
    steps: [
      {
        title: "添加音乐源",
        description: "打开 MusicX，在「设置 → 音乐源」添加兼容的 MyGo 插件。按音乐源的要求登录。",
      },
      {
        title: "配置客户端",
        description:
          "进入「设置 → 智能体」，在 Codex 或 Claude Code 旁选择自动配置。重启刚配置的客户端，让它读取连接信息。保持 MusicX 在菜单栏运行。",
      },
      {
        title: "确认连接成功",
        description:
          "让智能体查询 MusicX 当前的播放状态。如果它能读到播放器处于空闲状态，也说明连接成功。接下来可以试试下面的指令。",
      },
    ],
    examples: "试一段对话",
    prompts: [
      "查一下 MusicX 现在正在播放什么。",
      "用 MusicX 搜索「歌手名」的歌曲，列出三条结果，等我选择。",
      "把第二首加入播放队列，继续播放当前这首。",
    ],
    hint: "把「歌手名」换成你想听的歌手名字。想立即切歌时，直接让智能体播放选中的歌曲。",
    questions: "遇到问题怎么办？",
    faq: [
      {
        question: "为什么智能体找不到 MusicX？",
        answer:
          "先确认 MusicX 仍在运行，再重启刚配置的客户端。关掉播放器窗口后，后台服务仍在运行。选择「退出 MusicX」会结束当前会话。",
      },
      {
        question: "为什么搜不到歌？",
        answer:
          "MusicX 初次启动时没有默认音乐源。先在「设置 → 音乐源」确认已安装插件，按需登录，再让智能体在这个音乐源里重新搜索。",
      },
      {
        question: "可以用其他 MCP 客户端吗？",
        answer:
          "在「设置 → 智能体」复制 MCP 配置，粘贴到支持 Streamable HTTP 的客户端。请妥善保管连接令牌。",
      },
    ],
    tools: "MCP 工具参考",
  },
  page: {
    player: "播放器",
    agent: "智能体",
    plugins: "音乐插件",
    native: "菜单栏播放器",
    control: "智能体控制",
    sources: "多平台音乐源",
    listening: "播放功能",
    agentTitle: ["通过智能体", "控制播放"],
    pluginsLabel: "多平台音乐源，通过插件接入",
    pluginsTitle: ["多平台", "音乐源插件"],
    examples: "社区插件示例",
    pluginCaption: "插件能力",
    playerCaption: "播放与队列",
    start: "安装与设置",
    questions: "常见问题",
    ending: "下载 MusicX",
    footer: "macOS 菜单栏音乐播放器",
    neteaseCloudMusic: "网易云音乐",
  },
  actions: {
    get: "下载预览版",
    source: "查看源码",
    releases: "所有版本",
    guide: "使用指南",
    requirements: "macOS 14 及以上 · Apple Silicon",
    image: "查看完整截图",
    unavailable: "当前提供源码，尚无公开安装包。",
    available: "当前提供预览版。下载由 GitHub Releases 提供。",
    notes: "此版本说明",
    license: "MIT 开源",
    back: "返回顶部",
  },
  accessibility: {
    home: "首页",
    mainNavigation: "主导航",
    footerLinks: "页脚链接",
    languageLabel: "Read this page in English",
    languageName: "English",
    skipToContent: "跳到正文",
  },
  notFound: {
    title: "未找到页面",
    description: "未找到页面，请返回首页。",
    home: "中文首页 →",
  },
};
