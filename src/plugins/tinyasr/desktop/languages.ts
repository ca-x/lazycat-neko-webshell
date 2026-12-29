// The native JS runtime has no CLDR. Preserve upstream language IDs on the wire.
const names: Record<string, string> = {
  "zh-Hans": "简体中文", "zh-Hant": "繁体中文", yue: "粤语", en: "英语", es: "西班牙语", it: "意大利语", pt: "葡萄牙语",
  ja: "日语", "ja-Hira": "日语（平假名）", "ja-Kana": "日语（片假名）", ko: "韩语", fr: "法语", de: "德语", am: "阿姆哈拉语",
  ar: "阿拉伯语", be: "白俄罗斯语", bg: "保加利亚语", sr: "塞尔维亚语", sr_latn: "塞尔维亚语（拉丁）", hr: "克罗地亚语",
  bs: "波斯尼亚语", sl: "斯洛文尼亚语", mk: "马其顿语", bn: "孟加拉语", el: "希腊语", fa: "波斯语", km: "高棉语",
  ru: "俄语", uk: "乌克兰语", gu: "古吉拉特语", pa: "旁遮普语", si: "僧伽罗语", or: "奥里亚语", as: "阿萨姆语",
  he: "希伯来语", hi: "印地语", mr: "马拉地语", ur: "乌尔都语", hu: "匈牙利语", fi: "芬兰语", et: "爱沙尼亚语",
  id: "印尼语", ms: "马来语", ka: "格鲁吉亚语", hy: "亚美尼亚语", kk: "哈萨克语", ky: "吉尔吉斯语", ku: "库尔德语",
  lt: "立陶宛语", lv: "拉脱维亚语", mn: "蒙古语", my: "缅甸语", nl: "荷兰语", sv: "瑞典语", no: "挪威语", da: "丹麦语",
  is: "冰岛语", af: "南非荷兰语", pl: "波兰语", cs: "捷克语", sk: "斯洛伐克语", ro: "罗马尼亚语", sq: "阿尔巴尼亚语",
  ta: "泰米尔语", te: "泰卢固语", kn: "卡纳达语", ml: "马拉雅拉姆语", tg: "塔吉克语", th: "泰语", lo: "老挝语",
  tk: "土库曼语", tr: "土耳其语", az: "阿塞拜疆语", tt: "鞑靼语", ba: "巴什基尔语", uz: "乌兹别克语", vi: "越南语",
};
export function language(code: string) {
  if (names[code]) return names[code];
  const [base, ...parts] = code.split("-");
  return names[base] ? `${names[base]}（${parts.join("-")}）` : code;
}
