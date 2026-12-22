export interface ChangelogEntry {
  version: string;
  date: string;
  title: string;
  items: string[];
}

export const APP_CHANGELOG: ChangelogEntry[] = [
  {
    version: "0.4.0",
    date: "2026-12-22",
    title: "稳定桌面阅读与采集",
    items: [
      "收藏论文自动查找开放获取 PDF，失败后支持逐次重试",
      "新增跨平台系统代理自动检测并支持 SOCKS 代理",
      "AI 服务支持 OpenCode Go 并随代理变化自动重建连接",
      "优化桌面无边框窗口与 PDF 独立窗口标题栏",
    ],
  },
  {
    version: "0.3.0",
    date: "2026-12-18",
    title: "PDF 阅读器与首次引导",
    items: [
      "支持本地 PDF 阅读、文本选区标注与备注",
      "支持 PDF 分离为独立窗口并恢复阅读视图",
      "新增首次启动引导与数据目录迁移",
    ],
  },
];

export const UNRELEASED_CHANGELOG: ChangelogEntry = {
  version: "开发中",
  date: "",
  title: "PDF 阅读与设置中心改进",
  items: [
    "PDF 左侧新增页面缩略图侧栏，可拖拽调宽、自动隐藏与拖出",
    "PDF 页码支持输入数字跳转，工具栏精简移除适应宽度按钮",
    "数据目录选择改为系统文件夹选择器",
    "设置页重构为分类导航布局，并新增应用、外观、采集与推荐设置",
    "支持配置中心、开机自启与最小化到托盘",
  ],
};
