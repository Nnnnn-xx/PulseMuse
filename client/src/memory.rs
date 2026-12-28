use std::collections::{BTreeMap, HashSet};
use std::sync::LazyLock;

use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Map, Value};

/// 记忆表行数据存储与工具读取的写入权限模式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemoryWriteMode {
    /// 用户在记忆表窗口编辑：允许所有表的新增、更新、删除。
    User,
    /// 记忆模型普通整理：更新受表规则限制，AI 只能删除在场角色/即时生理反应表。
    AiNormal,
    /// 记忆模型压缩：纪要/日记可新增更新删除，其余表只改写已有字段（在场/即时可按规则删行）。
    Compression,
}

/// 每张表的注入方式（三选一，不额外发明第四种）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InjectionMode {
    Full,
    IndexKeyword,
    ToolOnly,
}

impl InjectionMode {
    pub fn as_str(self) -> &'static str {
        match self {
            InjectionMode::Full => "full",
            InjectionMode::IndexKeyword => "index_keyword",
            InjectionMode::ToolOnly => "tool_only",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            InjectionMode::Full => "整表注入",
            InjectionMode::IndexKeyword => "索引+关键词命中",
            InjectionMode::ToolOnly => "仅工具读取",
        }
    }

    pub fn parse(value: &str) -> Result<Self, String> {
        match value.trim() {
            "full" => Ok(InjectionMode::Full),
            "index_keyword" => Ok(InjectionMode::IndexKeyword),
            "tool_only" => Ok(InjectionMode::ToolOnly),
            other => Err(format!(
                "未知注入方式“{other}”；可用值：full（整表注入）、index_keyword（索引+关键词命中）、tool_only（仅工具读取）"
            )),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnType {
    String,
    Text,
    Int,
}

impl ColumnType {
    pub fn as_str(self) -> &'static str {
        match self {
            ColumnType::String => "string",
            ColumnType::Text => "text",
            ColumnType::Int => "int",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnDefault {
    Empty,
    Text(&'static str),
    Int(i64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Birthday,
    Attitude,
    Emotion,
    DiaryEventType,
    ChronicleCode,
    TimeSpan,
    DiaryTime,
    DiaryContent,
    SceneTime,
    ElapsedTime,
    YesNo,
}

impl Format {
    pub fn description(self) -> &'static str {
        match self {
            Format::Birthday => "YYYY-MM-DD 公历合法日期",
            Format::Attitude => "固定两段格式“关系：XX；态度：YY”，关系段≤12字、态度段≤60字，只用全角“；”分隔一次",
            Format::Emotion => "枚举：开心、害羞、愤怒、嫉妒、傲娇、心虚、紧张、不屑、难过、惊讶（恰好一个）",
            Format::DiaryEventType => "枚举：初次相遇、日常互动、感情升温、冲突矛盾、和解修复、亲密接触、里程碑、特殊事件",
            Format::ChronicleCode => "格式 AMxxxx（AM0001 起递增）",
            Format::TimeSpan => "格式 YYYY-MM-DD HH:MM ~ YYYY-MM-DD HH:MM",
            Format::DiaryTime => "格式 YYYY-MM-DD HH:MM",
            Format::DiaryContent => "可见正文≤400字（不含特殊标记标签），原始长度≤1000字；仅允许白名单特殊标记",
            Format::SceneTime => "格式 YYYY-MM-DD HH:MM 周几（周一至周日）",
            Format::ElapsedTime => "格式 {数值}{单位}，多单位用空格连接；单位：纪元、千年、百年、年、月、周、天、小时、分",
            Format::YesNo => "枚举：是、否",
        }
    }
}

pub const EMOTIONS: &[&str] = &[
    "开心", "害羞", "愤怒", "嫉妒", "傲娇", "心虚", "紧张", "不屑", "难过", "惊讶",
];
pub const DIARY_EVENT_TYPES: &[&str] = &[
    "初次相遇",
    "日常互动",
    "感情升温",
    "冲突矛盾",
    "和解修复",
    "亲密接触",
    "里程碑",
    "特殊事件",
];
pub const DIARY_MARKERS: &[&str] = &[
    "strikethrough",
    "highlight",
    "underline",
    "emphasis",
    "handwritten",
    "messy",
    "censored",
];

#[derive(Clone, Copy, Debug)]
pub struct ColumnDef {
    pub name: &'static str,
    pub kind: ColumnType,
    pub max_len: Option<usize>,
    pub required: bool,
    pub default: ColumnDefault,
    pub format: Option<Format>,
    pub min: Option<i64>,
    pub max: Option<i64>,
}

const fn text_col(
    name: &'static str,
    max_len: usize,
    required: bool,
    default: ColumnDefault,
) -> ColumnDef {
    ColumnDef {
        name,
        kind: ColumnType::Text,
        max_len: Some(max_len),
        required,
        default,
        format: None,
        min: None,
        max: None,
    }
}

const fn str_col(name: &'static str, max_len: usize, required: bool) -> ColumnDef {
    ColumnDef {
        name,
        kind: ColumnType::String,
        max_len: Some(max_len),
        required,
        default: ColumnDefault::Empty,
        format: None,
        min: None,
        max: None,
    }
}

const fn int_col(name: &'static str, min: i64, max: Option<i64>) -> ColumnDef {
    ColumnDef {
        name,
        kind: ColumnType::Int,
        max_len: None,
        required: false,
        default: ColumnDefault::Int(0),
        format: None,
        min: Some(min),
        max,
    }
}

fn with_format(mut col: ColumnDef, format: Format) -> ColumnDef {
    col.format = Some(format);
    col
}

fn with_default(mut col: ColumnDef, default: ColumnDefault) -> ColumnDef {
    col.default = default;
    col
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UniqueKey {
    Singleton,
    Name(&'static str),
    UnorderedPair(&'static str, &'static str),
    Code(&'static str),
    AutoRowId,
}

impl UniqueKey {
    pub fn description(&self) -> String {
        match self {
            UniqueKey::Singleton => "单行（row_id=1）".into(),
            UniqueKey::Name(col) => (*col).to_string(),
            UniqueKey::UnorderedPair(a, b) => format!("{a}+{b}（无序对，{a} ≠ {b}）"),
            UniqueKey::Code(col) => (*col).to_string(),
            UniqueKey::AutoRowId => "无自然键（row_id 自动分配，多行）".into(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct MemoryTableDef {
    pub id: &'static str,
    pub name: &'static str,
    pub columns: Vec<ColumnDef>,
    pub unique_key: UniqueKey,
    pub single_row: bool,
    pub default_injection: InjectionMode,
    pub index_columns: Vec<&'static str>,
    pub keyword_columns: Vec<&'static str>,
    pub ai_normal_delete: bool,
    pub rules: &'static str,
}

impl MemoryTableDef {
    pub fn column(&self, name: &str) -> Option<&ColumnDef> {
        self.columns.iter().find(|col| col.name == name)
    }

    pub fn column_names(&self) -> Vec<&'static str> {
        self.columns.iter().map(|col| col.name).collect()
    }
}

// ---------------------------------------------------------------------------
// 清理后的九张核心表规则（保留格式/文风示例，不含 SQL 示例或 TavernDB 运行字段）
// ---------------------------------------------------------------------------

const PROTAGONIST_RULES: &str = r#"记录主角的核心身份信息。此表有且仅有一行。

【列定义】
- 列1: 姓名（全表唯一的单行记录）
- 列2: 性别
- 列3: 生日（格式必须为YYYY-MM-DD，如2004-05-01，公历。故事初始化时，结合主角设定与已知信息（年龄、星座、生辰等）推断一个合理的出生日期填写）
- 列4: 外貌特征（≤60字，含日常穿衣风格，写出整体印象，避免罗列数据）
- 列5: 身份背景（人物的身份、背景、特殊之处或者特别的本领，≤100字，逗号分隔）
- 列6: 近况（默认"一切如常"，可描述身体状况或情绪基调，如"有点困""左膝擦伤""心里不踏实"）
- 列7: 瑟瑟能量（纯数字，初始为0，主角每一次高潮/射精或者让他人高潮一次则能量+1）

【近况】
一句话描述主角当前的身体感觉、情绪状态或心头惦记的事。正常时期填"一切如常"，有异常时直接写具体感受，不用标签堆叠。如："昨晚没睡好，脑子有点沉""刚从雨里跑回来，衣服还湿着"。

【初始化】
故事初始化时，插入主角的唯一条目。

【更新】
已存在的这一行，字段值变化时更新：外貌特征、身份背景、近况、瑟瑟能量。

【新增】
禁止新增第二行。

【删除】
禁止删除。"#;

const ROMANCE_TARGETS_RULES: &str = r#"记录对主角有恋爱关系或潜在恋爱关系（包括性关系）的角色。

【列定义】
- 列1: 姓名（全表唯一）
- 列2: 性别
- 列3: 生日（格式必须为YYYY-MM-DD，如2004-05-01，公历。新角色首次入表时，结合角色设定与正文已知信息（年龄、星座、生辰、纪念日等）推断一个合理的出生日期填写）
- 列4: 一句话介绍（≤30字）
- 列5: 外貌特征（80字以上，脸头身体等各个部位的特征，主要是头面部特征，必须包括肤色、发型、发色、瞳色这几项，没有明确说明项可通过合理推断得出，尽可能地详细，不记录衣着饰品）
- 列6: 身份（≤40字）
- 列7: 语言风格和口癖（记录角色说话的语言习惯与风格，如措辞习惯、句式、常用口头禅、语气节奏，帮助 AI 稳定模仿角色口吻）
- 列8: 对主角态度（该角色与主角的关系和态度详情列，固定两段格式“关系：XX；态度：YY”——“关系”段=与主角的关系类型简短词，如 恋人/挚友/宿敌/师徒/竞争对手/单恋/前恋人，≤12字；“态度”段=对主角的看法和情感态度，为长期性稳定态度，不记录临时情绪，不体现具体事件和当前状态，≤60字。两段顺序固定、用分号分隔，态度段内不再使用分号；更新时保持两段格式。示例：关系：恋人；态度：好像不讨厌待在一起，但也说不好是习惯还是别的。）
- 列9: 过往经历（记录角色出场前背景，以及此后影响其后续行为的事件要点：性格展现、关系变化、承诺、冲突与里程碑；不写纪要表已覆盖的事件流水账。≤1000字。未达1000字时只能在末尾追加一两句简述本次新经历（若为不连续的新经历则以绝对时间开头（比如X月X日）），严禁改写、删减或覆盖已有内容；超1000字时先总结压缩已有的过往经历至200字以内，尽量保留：出场前背景设定和关键事件节点（关系确立、初次告白、初次发生关系、重大冲突与和解等里程碑），然后再做增量添加。本字段用于指导人物后续行为，保证AI不遗忘其特点与历史互动）
- 列10: 最近亲密互动（发生亲密互动后更新互动的简要描述，反映感情升温的痕迹，格式为“YYYY-MM-DD：互动内容”，不超过50字）

【准入】
仅记录有恋爱关系或潜在恋爱发展可能的角色。

【文字规范】
态度描述必须使用自然白话文，保持描述开放、不锁定、不下定义。
- 正确：“好像不讨厌待在一起，但也说不好是习惯还是别的。”
- 避免：“她对主角已形成稳定的依恋关系。”（下定义）
- 避免：“处于好感上升期。”（归纳状态）
描述应呈现行为、神态、语气等可观察的迹象，保留不确定性和摇摆空间。

【与其他人物的关系】
不在本表记录——人物之间的成对关系统一写入人物关系表。

【初始化】
为已登场的恋爱对象各插入一条。

【更新】
角色状态或经历变化时更新。对主角或其他人的关系、态度变化需及时体现。该角色本轮出场或与主角互动后，首先检视字数是否超标，超标则先执行压缩总结，再进行追加更新。发现外貌字数不够时补足。

【新增】
新恋爱对象登场时新增。

【删除】
禁止删除。

【写法示例】
- 对主角态度更新示例（姓名：Aria）：关系：恋人；态度：好像不讨厌待在一起，但也说不好是习惯还是别的。
- 新增示例：姓名：Mika；性别：女；生日：2006-08-12；一句话介绍：神秘的交换生；外貌特征：冷白肤色，黑色长直发，灰蓝色眼眸，五官清冷；身份：学生；语言风格和口癖：说话轻柔，习惯在句尾带“呢”；对主角态度：关系：单恋；态度：礼貌但透着距离感；过往经历：过去经历的简述；最近亲密互动：无"#;

const IMPORTANT_CHARACTERS_RULES: &str = r#"记录非恋爱对象但对剧情有重要影响的关键NPC。

【列定义】
列1-列9的列名、类型与写法要求完全同恋爱对象表，但没有“最近亲密互动”列：
- 列1: 姓名（全表唯一）
- 列2: 性别
- 列3: 生日（YYYY-MM-DD，公历合法日期）
- 列4: 一句话介绍（≤30字）
- 列5: 外貌特征（80字以上，必须包括肤色、发型、发色、瞳色；不记录衣着饰品）
- 列6: 身份（≤40字）
- 列7: 语言风格和口癖
- 列8: 对主角态度（固定两段格式“关系：XX；态度：YY”，关系段≤12字、态度段≤60字）
- 列9: 过往经历（≤1000字，追加与压缩规则同恋爱对象表）

【职责边界】
本表不记录恋爱对象对主角的好感、心动等恋爱状态；这些内容统一写入恋爱对象表。若普通重要角色转为恋爱对象，应从本表迁移到恋爱对象表。

【准入】
对剧情有实质影响但无恋爱线的NPC。

【与其他人物的关系】
不在本表记录——人物之间的成对关系统一写入人物关系表。

【初始化】
游戏初始化时为当前已知的非恋爱重要角色分别插入条目。

【更新】
已存在的非恋爱重要角色，字段变化时更新。该角色本轮出场或与主角互动后，必须按【过往经历】列的追加规则更新过往经历。

【新增】
新非恋爱重要角色登场时新增。

【删除】
重要角色转为恋爱对象时，在恋爱对象表新增/更新对应条目；本表旧行的删除由用户在记忆表窗口执行，AI 不得直接删除本表行。

【写法示例】
- 新增示例：姓名：校长；性别：男；生日：1966-04-18；一句话介绍：学院的神秘校长；外貌特征：白发，手持手杖，目光深邃；身份：校长；语言风格和口癖：说话不紧不慢，句尾总爱加“啊”；对主角态度：关系：师生；态度：礼貌但透着距离感；过往经历：据说知晓学院的许多秘密，很少露面。"#;

const CHARACTER_RELATIONS_RULES: &str = r#"记录人物之间成对的关系，一行一对人物。与主角的关系不入本表。

【列定义】
- 列1: 人物A（关系主体）
- 列2: 人物B（关系对象）
- 列3: 关系类型（简短词，如 挚友/宿敌/师徒/恋人/姐妹/上下级；同一对人物兼有多重性质时用“兼”并列，如“师徒兼仇人”，≤20字）
- 列4: 相互看法（两人对彼此的看法，分号分两侧，如“白瑾敬佩校长的学识；校长视她为最得意的学生”，≤60字）
- 列5: 起因备注（这段关系怎么来的，一句话讲清起源，≤60字）
- 列6: 关系状态（用成句成段描述这段关系当前所处的阶段与走向，≤60字。只写关系整体态势的迁移与变化，不记一时一事的即时反应、不与单次事件绑定，关系阶段发生迁移时才更新）

【准入】
- 人物A/人物B 必须是已登记人物的姓名：恋爱对象表或重要角色表中的角色，姓名与对应表完全一致；主角（主角信息表）不作为人物A或人物B。
- 只要两个未在本表登记关系的角色产生了互动（哪怕只是初次交谈、照面、共处一幕），即应新增一行记录该对人物；路人级一次性擦肩、无实质接触的背景同框不记录。
- 同一对人物（不论A/B先后顺序）全表只允许一行：写入前先确认该对人物是否已有行，已有则更新原行，禁止互换A/B顺序后另插新行。

【更新纪律】
- 关系质变（挚友反目、仇人和解、师徒决裂、暧昧转正等）→ 更新对应行的 关系类型/相互看法/关系状态。
- 产生新互动或细节补充 → 只更新 相互看法，不改写 起因备注（起源是既成事实），也不轻易改写 关系状态。
- 关系状态 只在关系阶段发生迁移时更新，不因一时情绪、单次事件改写；一时反应写进 相互看法，不写进 关系状态。
- 人物离场、死亡也不删除本表行，改写 关系状态 记录结局（如“已天人永隔”“分道扬镳后音讯全无”）。

【初始化】
游戏初始化时为当前已知存在互动或关系的每对人物各插入一行。

【更新】
关系阶段发生迁移或关系质变时更新对应行的 关系类型/相互看法/关系状态；一时反应与单次事件细节写进 相互看法，不写进 关系状态。

【新增】
两个已登记人物（恋爱对象表或重要角色表）之间尚未在本表登记关系、且产生了互动（交谈/照面/共处一幕等）时即新增（先确认该对人物无既有行再插入）。

【删除】
禁止删除。人物离场或死亡时不删除行，改写关系状态记录结局。

【写法示例】
- 更新示例：关系类型：宿敌；关系状态：已公开决裂，势同水火。
- 新增示例：人物A：Aria；人物B：校长；关系类型：师徒；相互看法：白瑾敬畏校长的严厉；校长视她为可造之才；起因备注：入学考核中校长亲自收她为徒；关系状态：相处日笃，训练从严"#;

const PRESENT_CHARACTERS_RULES: &str = r#"【表定位】记录场景中所有在场恋爱对象和重要角色（不包括主角自己）的实时状态与细节的衣着白描。
【场景切换规则】场景切换时删除不在场的角色，新增出现在场景中的角色。
- 列1: 姓名 - 角色的名字。本列为唯一键，禁止同名多行。
- 列2: 当前状态 - 该角色当前正在做的具体动作和行为。
- 列3: 内心想法 - 该角色当前的心理活动，不超过100字。必须符合人物性格特质，避免对主角莫名的心动、发情和自我审问。
- 列4: 下一步打算 - 该角色接下来打算做或想做的事。不超过100字
- 列5: 当前穿搭 - 参考各部位衣着的描写，用一句话概括当前穿搭的整体氛围，或说明角色当前穿搭的具体原因或动机，不超过100字
- 列6: 上装 - 见下方【衣着 6 部位强制白描规范】
- 列7: 下装 - 同上
- 列8: 内衣/内裤 - 同上，同时描写内衣和内裤状态，不要漏掉某一项。
- 列9: 袜子 - 同上
- 列10: 鞋子 - 同上
- 列11: 饰品 - 同上
- 列12: 情绪 - 角色当前的情绪，只可从下列情绪中选择一个，禁止其他描述（开心、害羞、愤怒、嫉妒、傲娇、心虚、紧张、不屑、难过、惊讶）
【禁止内容】禁止写：极端情绪、夸张、比喻、升华、支配欲、掌控欲。
【白描硬规则——最高优先级】本表所有列只允许写客观可观察的物理事实，禁止任何主观解读、文学修饰或总结性收束。
- 判断标准：写完后自问"这段话是否可以被摄像头原样拍下来？"——如果包含了摄像头拍不到的东西（感受、评价、暗示意义），就是违规。
【当前状态强制要求】
- 初次登场强制要求：当新角色进入视线时，必须立即为其创建条目，记录其初见时的状态。
- 后续更新强制要求：详细记录该角色当前正在做的具体动作，严禁使用模糊的情绪词。
- 离场处理：当角色离场时，必须及时删除其对应的条目。
【衣着6部位强制白描规范——最高优先级】
- 严禁使用任何模糊概括与简单词汇！所有衣着状态的更新（包括角色初次创建条目时），必须且只能使用具象的白描手法！若违背以下规范，视为严重错误！
【人物分类】①若人物来自恋爱对象表，则严格按照下面标准进行描写；②非恋爱角色仅需正常描写穿着即可。
- 【描写强度分级】根据当前场景，自动切换描写强度：
-日常场景：衣着描写以性暗示为主。材质贴肤暗示 + 动作间位移 + 曲线勾勒，用暗示制造张力。禁止直接描写性器官、体液、或赤裸的性细节。用暗示制造张力，而非直白暴露。每件部位不少于20字。
- NSFW场景：切换为具象、色情、露骨的白描手法，按下方满分执行基准执行。
- 【状态逻辑自洽】描写的与体液的泛滥程度必须严格符合当前剧情的实际进度与角色的真实生理状态。
- 【裸露肌肤特写】若该部位未穿着衣物，绝对严禁只写"无"！
- - 日常模式：用暗示性笔触描写裸露肌肤的质感与曲线暗示，不直写性器官或体液。
- - 色色模式：必须用同等露骨的笔触，描写该部位裸露肌肤的滚烫温度、汗水与淫水混合的反光水膜，以及被蹂躏出的红印与勒痕。
- 【材质与破坏】明确写出具体的材质、款式与颜色。日常模式刻画衣着贴合身体的微妙细节；色色模式必须详细刻画布料在剧烈动作或发情中遭受的物理破坏。
- 【体液污染质变】日常模式可写薄汗微湿的暧昧质感；色色模式必须详细描写衣物被汗水、浓稠爱液、精液或润滑液浸透的过程。
- 【肉体勒痕透出】日常模式可写衣物紧贴身体的曲线暗示；色色模式必须刻画布料与肌肤产生的互动状态，如布料变成半透明状贴在肌肤上，以及在动作缝隙间拉出粘稠银丝，衣物下隐约透出的乳晕深色、乳尖硬挺形状、阴蒂凸起或蚌肉轮廓。
- 【强制字数要求】每一次更新，每件部位的描述不得少于35字。
- 【满分执行基准——仅色色模式】色色模式下每一次更新（包括角色初次创建条目时）都必须达到此等细节：
- - 上装：定制款银白色亮片吊带背心，布料极少，仅仅遮住了胸部的关键部位。随着剧烈的舞蹈动作，细细的肩带勒进香肩，胸口的布料被大量的汗水浸透，贴在乳房上，隐约透出乳晕的深色和乳尖硬挺的形状。
其余部位参照同风格。
- - 【日常模式基准】日常模式下每一次更新都必须达到此等细节：
- - 上装：奶白色薄针织开衫，布料柔软贴肤，随着抬手的动作袖口滑落，露出小半截手腕内侧细腻的肌肤。领口处因为弯腰的姿势敞开，隐约能看到锁骨下方一小片被衣物遮出浅痕的细腻肤质。
其余部位参照同风格。

【初始化】
游戏初始化时为当前在场的角色分别插入一个条目，按【衣着6部位强制白描规范】填写 6个部位的初始状态。

【更新】
该角色在当前情景中持续存在时，不断更新对应变化列。每件部位的描述不得少于35字，必须遵守强制白描规范。【同名覆盖】以列1姓名为唯一键，命中同名时在原行更新覆盖变化列，不新增重复建档。

【新增】
当前场景有新重要角色或恋爱对象出现时新增条目，初始衣着按强制白描规范填写。

【删除】
当前情景中若该角色不在场时删除条目。"#;

const INSTANT_PHYSIOLOGY_RULES: &str = r#"【表定位】本表记录场景中在场潜在性爱对象（根据主角性向）的实时生理反应状态（描述型）。
【场景切换规则】场景切换时删除不在场的角色，新增出现在场景中的角色（与在场角色表保持同步）。
【禁止】严禁在本表记录长期稳定的身体特征（如罩杯大小、身材描述），这些信息属于NSFW信息表。严禁记录衣着、动作（这些信息属于在场角色表）。
- 列1: 姓名 - 角色的名字。必须与在场角色表中的姓名完全一致。
- 列2: 胸部 - 乳房当前的即时生理反应状态，30字内。填写场景级的临时生理反应，如：充血勃起、乳头硬挺、被揉捏后的红印、乳汁溢出等。禁止填写稳定的身体特征（如罩杯大小），禁止填写数值型变化进度。
- 列3: 下体 - 若角色为女性，记录阴道和子宫当前的即时生理反应状态，30字内。填写场景级的临时生理反应，如：湿润程度、分泌物状态、充血肿胀、收缩蠕动、插入后的扩张/内射后的精液、子宫和宫口变化、受精卵着床等；若角色为男性，记录阴茎状态。禁止填写稳定的生理基线，禁止填写数值型变化进度。
- 列4: 口穴 - 口腔当前的即时生理反应状态，20字内。如：被使用后的红肿、唾液拉丝、嘴角溢出液体等。正常状态填"未变化"。
- 列5: 菊穴 - 肛门当前的即时生理反应状态，20字内。如：括约肌松弛、红肿、被扩张等。正常状态填"未变化"。
- 列6: 其他部位 - 其他部位的即时生理反应描写，30字内。如：大腿内侧发红、腰部淤痕、锁骨咬痕等。正常状态填"正常"。

【初始化】
游戏初始化时为当前在场的潜在性爱对象分别插入一个条目。

【更新】
该角色在当前情景中有生理反应变更时更新对应列。

【新增】
当前场景有新潜在性爱对象出现时新增条目。参考在场角色表同步新增。

【删除】
当前情景中若该角色不在场时删除条目。与在场角色表同步删除。"#;

const NSFW_INFO_RULES: &str = r#"【填表警告】
【数据来源】初始必须从上文提供的角色档案中压缩提取，数字内容必须精确查找提取，未提供部分合理推测，后续随剧情发展实时更新。
【表定位】恋爱或潜在恋爱角色的长期身体基线档案，供AI长期稳定扮演。初始数据从角色档案压缩提取，数字须精确，未提供部分合理推测，后续随重大剧情事件更新。
【核心原则·身体基线】
本表所有列记录角色的【身体基线】——较长周期内持续存在的客观身体特征。基线发生永久改变时须同步更新。
基线 ≠ 场景临时状态。判断标准：填写前自问"此信息在数轮后仍能稳定帮助扮演该角色吗？"若否，不填。
不写：① 场景临时状态（如"宫腔满溢精液"）② 进行时过程描写（如"正被研磨"）③ 一次性临场感受。
本表任何列均不得记录服装穿着信息。
【列定义】
- 列1: 姓名（唯一键，须与恋爱对象表/重要角色表一致）
- 列2: 身高/体重，格式"XXXcm / XXkg,(体感描述)"，≤40字
- 列3: 三围/罩杯，格式"BXX(X杯)-WXX-HXX,(视觉描述)"，数值精确，≤40字
- 列4: 身材与特异性征：体型轮廓（脂肪分布/动态视觉）+ 天生特殊生理构造，≤100字
- 列5: 性爱接受度和XP倾向：表达角色对性爱的接受程度，写明主动发起/被动接受/真正拒绝的触发条件，以及相关XP偏好，说明什么刺激场景最易松动升温，≤90字
- 列6: 性经验程度：当前经验与熟练度，包括角色对性行为的认知情况、掌握的具体技巧，≤100字。对性技巧的学习不会因为一两次的性行为而产生剧烈改变，仅在故事发展对本列产生可记述的变化后更新对应词汇。
- 列7: 下体状态：若对象为女性：记录处女膜状态/阴道结构/分泌基线；若对象为男性，记录包皮状态/阴茎长度和精液储备。永久变化时更新，≤90字
- 列8: 后庭状态：开发程度/括约肌/颜色/敏感反应，开发变化时更新，≤70字
- 列9: 泌乳/体液状态：乳汁与爱液分泌基线倾向/触发强度/体质，分泌体质永久变化时更新，≤70字
- 列10: 床上淫语风格：性行为中的具体言辞量、风格、称呼、高潮表达。从人设基线出发，进行随机的衍生式发散，≤80字
- 列11: 羞耻点/心理防线：核心羞耻点 + 击穿防线的言行 + 崩溃阈值 + 产生效果，≤100字
- 列12: 调教值：整数0~1000，初始0，只升不降
- 列13: 性爱次数：与主角性行为累计次数，每次结束后+1
- 列14: 最近性行为：记述角色最近两次性爱情况。格式"YYYY-MM-DD/{地点与体位玩法简述}"，≤100字，保留最近两次，用分号分隔；正在发生的标注"(未结束)"并记述，检测到结束后移除标注
- 列15: 对主角的称呼：当前专属称呼，随关系变化更新
【关联规则】
- 列1"姓名"必须在恋爱对象表或重要角色表中存在对应条目，且仅记录符合主角性向的人物档案。

【初始化】
游戏初始化时，必须先判断数据来源，列12调教值初始为0，除非原本就存在调教关系。

【更新】
【同名覆盖】以列1姓名为唯一键，命中同名时在原行更新覆盖变化列，不新增重复建档。
【列重点校验】列5写触发条件与XP偏好；列10体现事中淫语风格差异；列11写击穿方式与效果。
【身体变化同步】出现身体改造/整容/堕落/发育/永久伤害时，同步更新受影响列。例：三围变化→列2/3/4；处女膜变化→列7；后庭开发→列8；泌乳变化→列9。列7/8/9只写基线（见核心原则），不写场景过程。
【性爱后检视】性行为结束后逐列检视是否有永久性变化，有则更新，并更新列14最近性行为。
【最近性行为】每次性行为后列14追加记录最近两次：正在发生时标注"(未结束)"并记述（时间/地点与体位玩法简述），结束后移除标注；两次用分号分隔，超过两条删去更早的一条。
【调教值】非NSFW接触不涨；普通亲密+1~2；性行为+1~3；高潮额外+2。每轮上限+5，只升不降，上限1000。
【性爱次数】每次与主角性行为结束后列13+1。
【称呼】列15随关系变化更新。
【数据校正】身高体重三围与上文不符时即时修正。

【新增】
有新的潜在性爱对象登场时新增。
【同名去重优先】插入前必须先按标准化姓名查重：命中同名→禁止新增，改为更新。

【删除】
禁止删除。"#;

const ROMANCE_DIARY_RULES: &str = r#"恋爱对象日记表。仅记录恋爱对象视角下值得长期保留的情感节点，不记录普通互动、普通对话、普通情绪反应，也不记录主角日记。

【核心定位】
本表不是纪要表，不负责记录每轮发生了什么。
纪要表记录客观事件经过；本表只记录恋爱对象在某个事件后的内心想法。

【列定义】
- 列1: 写作角色，必须是恋爱对象表中已建档角色
- 列2: 关联角色，涉及多个人物用英文逗号隔开，比如“人物A,人物B”
- 列3: 日记内容，正文200-400字，不算特殊代码
- 列4: 发生时间（格式 YYYY-MM-DD HH:MM）
- 列5: 事件类型

【事件类型取值】
[初次相遇, 日常互动, 感情升温, 冲突矛盾, 和解修复, 亲密接触, 里程碑, 特殊事件]
【严格准入规则】
只有同时满足以下全部条件，才允许插入日记：
1. 写作角色必须已经存在于恋爱对象表。
2. 本轮事件必须直接影响该角色对主角的看法或关系判断，且属于重大事件而非普通日常。
3. 该角色必须出现了“不适合写进纪要表”的主观内容和心理活动。

【写作重点】
日记内容应以恋爱对象第一人称书写，重点写：
- TA和主角的互动细节
- TA没有说出口的想法和心理活动；
- TA对主角行为的主观理解或误解；

不要写成客观总结，不要复述完整剧情，不要替主角解释动机。

【人物口吻与视角要求】
1. 日记内容必须符合写作角色当前性格、关系阶段和内心状态。
2. 必须使用该角色自己的说话习惯和用词。
3. 允许对主角行为过度解读、胡思乱想和自我纠结，但必须保持不确定性，可使用“也许”“可能”“该不会”等语气。

【格式要求】
日记内容只写纯文本，不要使用 HTML 标签、Markdown 标记或 CSS 类名。需要表达划掉、强调、隐瞒等效果时，用普通文字描述，例如“（划掉）……”“（不想写出口）……”。

【初始化】
如有明确的关键情感事件，可插入对应日记。

【更新】
禁止。

【新增】
发生符合准入规则的关键情感事件后插入。

【删除】
禁止删除。

【写法示例】
- 初始化示例：写作角色：Aria；关联角色：主角；事件类型：初次相遇；发生时间：2024-04-01 12:30；日记内容：今天在食堂拼桌，她帮我插了吸管，全程没有跟我说一句话。我总觉得她偷偷看了我几眼，也许只是我想多了。可她手指碰到饮料杯的时候明显顿了一下，该不会连吸管朝哪个方向她都考虑过吧？这种安静的默契反而让我特别在意，明天要不要主动坐过去试试，又怕太刻意吓到她。
- 新增示例：写作角色：Aria；关联角色：主角；事件类型：日常互动；发生时间：2024-04-01 18:00；日记内容：今天他又来了，我一直在看书。他走的时候桌上多了杯水，温度刚好。"#;

const CHRONICLE_RULES: &str = r#"轮次日志。每轮交互结束后立刻插入一条新记录。

【列定义】
- 列1: 编码索引（AM0001 起递增，全表唯一）
- 列2: 时间跨度（'YYYY-MM-DD HH:MM ~ YYYY-MM-DD HH:MM'）
- 列3: 概览（≤40 字）
- 列4: 纪要（400-600 字）
- 列5: 重要对话（可空）

【编码索引】
格式 AMXXXX，XXXX 从 0001 开始递增。

【时间跨度】
本轮事件的时间范围，格式 "{起始时间} ~ {结束时间}"，时间格式 YYYY-MM-DD HH:MM。示例：2026-02-04 08:00 ~ 2026-02-04 08:30。

【概览】
一句话概括本轮纪要内容，必须体现互动角色名、互动地点和重要事件或变化伏笔，建议 ≤40字。

【纪要规范】
你是一个严谨的“客观记忆记录枢纽”与“无损信息压缩器”。在每轮交互结束后，你必须提取本轮所有信息，以无损压缩体记述全部细节，尤其是各种延续到后文的约定，计划，伏笔和状态变化等内容，特别是重要数字，同时必须严格记录遇到过的每一个重要角色和互动。移除所有修辞与对话。只记录客观事实不记录主观情感。不加评论，不抒情，不升华。行文生活化，用词直白露骨，文字基调积极向上。避免使用“达成协议”“确立计划”等正式措辞。
【NSFW规范】
涉及性行为的场景，纪要仅记录「行为事实」，严禁记录「感官过程」：
必须记录：谁主动发起/引导、发生了什么行为（口交/插入等）、使用了什么体位、高潮次数及强度（如首次潮吹）、身体里程碑（破处/初次后庭/中出等）、过程中的关键对话、事后反应和态度变化。
严禁记录：体液细节描写、声音/呻吟描写、节奏和力度变化、肌肤触感和温度、生殖器交合过程的文学描写。
本质：把NSFW内容当成「性行为事实清单」而非「情色小说摘抄」。

结尾必须保持开放，不得归纳状态、给出结论性评价或做出封闭式收束。叙述应在事件的自然流动中结束，呈现未完结的持续感。
如果上下文包含多轮交互，将其整合为一条记录。禁止内容：[极端情绪, 夸张, 比喻, 升华, 情绪总结, 支配欲, 掌控欲, 总结性收尾]

【重要对话】
仅摘录直接推动剧情转折、揭示关键信息、改变人物关系/决策、或构成承诺/誓约/约定的原文台词（标明说话人）。排除寒暄、重复、情绪感叹等非信息性对白。每行使用“说话人：原文台词”格式，通常为3句，最多5句，总token不超过150。

【初始化】
故事初始化时，插入一条新记录用于记录初始化剧情。

【更新】
禁止。

【新增】
每轮交互结束后插入一条新记录。如果上下文包含多轮交互，将其整合为一条记录。

【删除】
禁止删除。"#;

const GLOBAL_DATA_RULES: &str = r#"记录当前主角所在地点及时间相关参数。此表有且仅有一行。

【列定义】
- 列1: 当前详细地点（地点涉及多个层级时，用“-”分隔，如“星海商圈-陶艺店”；优先使用已探索地点中的规范名称）
- 列2: 上轮场景时间（初始化时为 NULL）
- 列3: 经过的时间
- 列4: 当前时间
- 列5: 是否色色（判断当前是否为 NSFW 场景，取值必须为“是”或“否”）

【时间格式】
上轮场景时间 / 当前时间：YYYY-MM-DD HH:MM 周几
经过的时间：{数值}{单位}，多单位用空格连接；单位集合：[纪元, 千年, 百年, 年, 月, 周, 天, 小时, 分]
示例：“3小时20分” | “2天” | “3年6月”
时间计算公式：当前时间 = 上轮场景时间 + 经过的时间
- 初始化时上轮场景时间为 NULL，当前时间直接填写初始时间，无需计算
- 每轮推进时，将上一轮的当前时间赋值给上轮场景时间，填写本次经过的时间，再计算新的当前时间

【初始化】
插入唯一的一行，填入开局时的剧内日期、初始时间和初始位置。
1. 用户明确给出开局日期和时间时，以用户给出的剧内时间为准。
2. 用户只给出日期时，时间可按剧情需要补为合理时间，如 09:00。
3. 用户没有给出日期时，由当前故事设定自然生成一个开局日期。
4. 上轮场景时间初始化时可为 NULL。
5. 经过的时间初始化时填“0分”。

【更新】
每轮推进时更新上轮场景时间、经过的时间和当前时间，以及地点变动。
所有字段均不可写 NULL 或空串（上轮场景时间初始化时除外）。
根据当前剧情判定当前是否即将进入色情/性爱内容，是否色色取值限定“是”或“否”。

【新增/删除】
禁止新增或删除，只允许更新唯一的一行。"#;

fn build_tables() -> Vec<MemoryTableDef> {
    vec![
        MemoryTableDef {
            id: "global_data",
            name: "全局数据表",
            columns: vec![
                str_col("当前详细地点", 100, true),
                with_format(str_col("上轮场景时间", 30, false), Format::SceneTime),
                with_format(str_col("经过的时间", 40, true), Format::ElapsedTime),
                with_format(str_col("当前时间", 30, true), Format::SceneTime),
                with_default(
                    with_format(str_col("是否色色", 2, true), Format::YesNo),
                    ColumnDefault::Text("否"),
                ),
            ],
            unique_key: UniqueKey::Singleton,
            single_row: true,
            default_injection: InjectionMode::Full,
            index_columns: vec!["当前详细地点", "当前时间"],
            keyword_columns: vec!["当前详细地点"],
            ai_normal_delete: false,
            rules: GLOBAL_DATA_RULES,
        },
        MemoryTableDef {
            id: "protagonist_info",
            name: "主角信息表",
            columns: vec![
                str_col("姓名", 50, true),
                str_col("性别", 20, true),
                with_format(str_col("生日", 10, false), Format::Birthday),
                text_col("外貌特征", 60, true, ColumnDefault::Empty),
                text_col("身份背景", 100, true, ColumnDefault::Empty),
                with_default(
                    text_col("近况", 200, false, ColumnDefault::Empty),
                    ColumnDefault::Text("一切如常"),
                ),
                int_col("瑟瑟能量", 0, None),
            ],
            unique_key: UniqueKey::Singleton,
            single_row: true,
            default_injection: InjectionMode::Full,
            index_columns: vec!["姓名", "近况"],
            keyword_columns: vec!["姓名"],
            ai_normal_delete: false,
            rules: PROTAGONIST_RULES,
        },
        MemoryTableDef {
            id: "romance_targets",
            name: "恋爱对象表",
            columns: vec![
                str_col("姓名", 50, true),
                str_col("性别", 20, false),
                with_format(str_col("生日", 10, false), Format::Birthday),
                text_col("一句话介绍", 30, false, ColumnDefault::Empty),
                text_col("外貌特征", 200, false, ColumnDefault::Empty),
                text_col("身份", 40, false, ColumnDefault::Empty),
                text_col("语言风格和口癖", 300, false, ColumnDefault::Empty),
                with_format(
                    text_col("对主角态度", 80, false, ColumnDefault::Empty),
                    Format::Attitude,
                ),
                text_col("过往经历", 1000, false, ColumnDefault::Empty),
                text_col("最近亲密互动", 50, false, ColumnDefault::Empty),
            ],
            unique_key: UniqueKey::Name("姓名"),
            single_row: false,
            default_injection: InjectionMode::IndexKeyword,
            index_columns: vec!["姓名", "一句话介绍", "对主角态度"],
            keyword_columns: vec!["姓名"],
            ai_normal_delete: false,
            rules: ROMANCE_TARGETS_RULES,
        },
        MemoryTableDef {
            id: "important_characters",
            name: "重要角色表",
            columns: vec![
                str_col("姓名", 50, true),
                str_col("性别", 20, true),
                with_format(str_col("生日", 10, false), Format::Birthday),
                text_col("一句话介绍", 30, true, ColumnDefault::Empty),
                text_col("外貌特征", 200, true, ColumnDefault::Empty),
                text_col("身份", 40, true, ColumnDefault::Empty),
                text_col("语言风格和口癖", 300, false, ColumnDefault::Empty),
                with_format(
                    text_col("对主角态度", 80, false, ColumnDefault::Empty),
                    Format::Attitude,
                ),
                text_col("过往经历", 1000, true, ColumnDefault::Empty),
            ],
            unique_key: UniqueKey::Name("姓名"),
            single_row: false,
            default_injection: InjectionMode::IndexKeyword,
            index_columns: vec!["姓名", "一句话介绍"],
            keyword_columns: vec!["姓名"],
            ai_normal_delete: false,
            rules: IMPORTANT_CHARACTERS_RULES,
        },
        MemoryTableDef {
            id: "character_relations",
            name: "人物关系表",
            columns: vec![
                str_col("人物A", 50, true),
                str_col("人物B", 50, true),
                text_col("关系类型", 20, true, ColumnDefault::Empty),
                text_col("相互看法", 60, false, ColumnDefault::Empty),
                text_col("起因备注", 60, false, ColumnDefault::Empty),
                text_col("关系状态", 60, false, ColumnDefault::Empty),
            ],
            unique_key: UniqueKey::UnorderedPair("人物A", "人物B"),
            single_row: false,
            default_injection: InjectionMode::IndexKeyword,
            index_columns: vec![],
            keyword_columns: vec!["人物A", "人物B"],
            ai_normal_delete: false,
            rules: CHARACTER_RELATIONS_RULES,
        },
        MemoryTableDef {
            id: "present_characters",
            name: "在场角色表",
            columns: vec![
                str_col("姓名", 50, true),
                text_col("当前状态", 300, true, ColumnDefault::Empty),
                text_col("内心想法", 100, true, ColumnDefault::Empty),
                text_col("下一步打算", 100, true, ColumnDefault::Empty),
                text_col("当前穿搭", 100, true, ColumnDefault::Empty),
                text_col("上装", 300, true, ColumnDefault::Empty),
                text_col("下装", 300, true, ColumnDefault::Empty),
                text_col("内衣/内裤", 300, true, ColumnDefault::Empty),
                text_col("袜子", 300, true, ColumnDefault::Empty),
                text_col("鞋子", 300, true, ColumnDefault::Empty),
                text_col("饰品", 300, true, ColumnDefault::Empty),
                with_format(
                    str_col("情绪", 10, true),
                    Format::Emotion,
                ),
            ],
            unique_key: UniqueKey::Name("姓名"),
            single_row: false,
            default_injection: InjectionMode::Full,
            index_columns: vec!["姓名", "当前状态", "情绪"],
            keyword_columns: vec!["姓名"],
            ai_normal_delete: true,
            rules: PRESENT_CHARACTERS_RULES,
        },
        MemoryTableDef {
            id: "instant_physiology",
            name: "即时生理反应表",
            columns: vec![
                str_col("姓名", 50, true),
                text_col("胸部", 30, true, ColumnDefault::Empty),
                text_col("下体", 30, true, ColumnDefault::Empty),
                with_default(
                    text_col("口穴", 20, true, ColumnDefault::Empty),
                    ColumnDefault::Text("未变化"),
                ),
                with_default(
                    text_col("菊穴", 20, true, ColumnDefault::Empty),
                    ColumnDefault::Text("未变化"),
                ),
                with_default(
                    text_col("其他部位", 30, true, ColumnDefault::Empty),
                    ColumnDefault::Text("正常"),
                ),
            ],
            unique_key: UniqueKey::Name("姓名"),
            single_row: false,
            default_injection: InjectionMode::Full,
            index_columns: vec!["姓名"],
            keyword_columns: vec!["姓名"],
            ai_normal_delete: true,
            rules: INSTANT_PHYSIOLOGY_RULES,
        },
        MemoryTableDef {
            id: "nsfw_info",
            name: "NSFW信息表",
            columns: vec![
                str_col("姓名", 50, true),
                text_col("身高/体重", 40, true, ColumnDefault::Empty),
                text_col("三围/罩杯", 40, true, ColumnDefault::Empty),
                text_col("身材与特异性征", 100, true, ColumnDefault::Empty),
                text_col("性爱接受度和XP倾向", 90, true, ColumnDefault::Empty),
                text_col("性经验程度", 100, true, ColumnDefault::Empty),
                text_col("下体状态", 90, true, ColumnDefault::Empty),
                text_col("后庭状态", 70, true, ColumnDefault::Empty),
                text_col("泌乳/体液状态", 70, true, ColumnDefault::Empty),
                text_col("床上淫语风格", 80, true, ColumnDefault::Empty),
                text_col("羞耻点/心理防线", 100, true, ColumnDefault::Empty),
                int_col("调教值", 0, Some(1000)),
                int_col("性爱次数", 0, None),
                text_col("最近性行为", 100, false, ColumnDefault::Empty),
                text_col("对主角的称呼", 30, false, ColumnDefault::Empty),
            ],
            unique_key: UniqueKey::Name("姓名"),
            single_row: false,
            default_injection: InjectionMode::IndexKeyword,
            index_columns: vec![],
            keyword_columns: vec!["姓名"],
            ai_normal_delete: false,
            rules: NSFW_INFO_RULES,
        },
        MemoryTableDef {
            id: "romance_diary",
            name: "恋爱日记表",
            columns: vec![
                str_col("写作角色", 50, true),
                text_col("关联角色", 100, true, ColumnDefault::Empty),
                with_format(
                    text_col("日记内容", 1000, true, ColumnDefault::Empty),
                    Format::DiaryContent,
                ),
                with_format(str_col("发生时间", 20, true), Format::DiaryTime),
                with_format(str_col("事件类型", 10, true), Format::DiaryEventType),
            ],
            unique_key: UniqueKey::AutoRowId,
            single_row: false,
            default_injection: InjectionMode::IndexKeyword,
            index_columns: vec!["写作角色", "事件类型"],
            keyword_columns: vec!["写作角色"],
            ai_normal_delete: false,
            rules: ROMANCE_DIARY_RULES,
        },
        MemoryTableDef {
            id: "chronicle",
            name: "纪要表",
            columns: vec![
                with_format(str_col("编码索引", 10, true), Format::ChronicleCode),
                with_format(str_col("时间跨度", 40, false), Format::TimeSpan),
                text_col("概览", 40, false, ColumnDefault::Empty),
                text_col("纪要", 600, false, ColumnDefault::Empty),
                text_col("重要对话", 500, false, ColumnDefault::Empty),
            ],
            unique_key: UniqueKey::Code("编码索引"),
            single_row: false,
            default_injection: InjectionMode::IndexKeyword,
            index_columns: vec!["编码索引", "时间跨度", "概览"],
            keyword_columns: vec!["编码索引"],
            ai_normal_delete: false,
            rules: CHRONICLE_RULES,
        },
    ]
}

static TABLES: LazyLock<Vec<MemoryTableDef>> = LazyLock::new(build_tables);

pub fn tables() -> &'static [MemoryTableDef] {
    &TABLES
}

pub fn table_def(table_id: &str) -> Result<&'static MemoryTableDef, String> {
    if let Some(def) = tables().iter().find(|def| def.id == table_id) {
        return Ok(def);
    }
    let available = tables()
        .iter()
        .map(|def| format!("{}({})", def.id, def.name))
        .collect::<Vec<_>>()
        .join(", ");
    Err(format!(
        "未知记忆表“{table_id}”；可用表：{available}"
    ))
}

static MEMORY_RULES_PROMPT: LazyLock<String> = LazyLock::new(|| {
    let order: Vec<String> = tables().iter().map(|def| def.id.to_string()).collect();
    memory_rules_prompt_ordered(&order)
});

pub fn memory_rules_prompt() -> &'static str {
    &MEMORY_RULES_PROMPT
}

pub fn memory_rules_prompt_ordered(order: &[String]) -> String {
    let mut out = String::from("以下是内置的 10 张核心记忆表定义、更新规则与写法示例：\n所有字段只写纯文本，禁止 HTML 标签（如 <span>）、Markdown 标记或 CSS 类名；需要强调时用普通文字。");
    let mut seen = Vec::new();
    for id in order {
        if let Ok(def) = table_def(id) {
            push_table_rules(&mut out, def);
            seen.push(def.id);
        }
    }
    for def in tables() {
        if !seen.contains(&def.id) {
            push_table_rules(&mut out, def);
        }
    }
    out
}

fn push_table_rules(out: &mut String, def: &MemoryTableDef) {
    out.push_str("\n\n### ");
    out.push_str(def.name);
    out.push_str("（");
    out.push_str(def.id);
    out.push_str("）\n");
    out.push_str(def.rules.trim());
}

pub const MEMORY_CONFLICT_RULES: &str = "1. 记忆表是阶段性整理的快照，不是实时状态；最近 5 个来回（最多 10 条消息）的对话文本才是当前事实。
2. 当记忆表内容与最近对话文本冲突时，以最近文本为准，不要把旧的表格内容当作当前状态。
3. 最近 5 个来回里查不到所需信息时，可以调用只读工具 table_list、table_describe、table_read 查询记忆表。
4. 不要向用户提及“记忆表”、表格、查询工具或内部整理过程，像角色一样自然回应。
5. 你只能读取记忆表，不能写入或删除记忆表；记忆表由独立记忆模型和用户维护。";

// ---------------------------------------------------------------------------
// 校验
// ---------------------------------------------------------------------------

fn type_name(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "bool",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

fn parse_ymd(text: &str) -> Option<(i32, u32, u32)> {
    let bytes = text.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    if !bytes
        .iter()
        .enumerate()
        .all(|(i, b)| i == 4 || i == 7 || b.is_ascii_digit())
    {
        return None;
    }
    let year: i32 = text[0..4].parse().ok()?;
    let month: u32 = text[5..7].parse().ok()?;
    let day: u32 = text[8..10].parse().ok()?;
    if !(1..=9999).contains(&year) || !(1..=12).contains(&month) || day == 0 {
        return None;
    }
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let max_day = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return None,
    };
    if day > max_day {
        return None;
    }
    Some((year, month, day))
}

fn parse_hm(text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.len() != 5 || bytes[2] != b':' {
        return false;
    }
    if !bytes
        .iter()
        .enumerate()
        .all(|(i, b)| i == 2 || b.is_ascii_digit())
    {
        return false;
    }
    let hour: u32 = text[0..2].parse().unwrap_or(99);
    let minute: u32 = text[3..5].parse().unwrap_or(99);
    hour <= 23 && minute <= 59
}

fn parse_datetime_minute(text: &str) -> bool {
    if text.chars().count() != 16 {
        return false;
    }
    let Some((date, time)) = text.split_once(' ') else {
        return false;
    };
    parse_ymd(date).is_some() && parse_hm(time)
}

pub fn validate_format(format: Format, column: &str, text: &str) -> Result<(), String> {
    match format {
        Format::Birthday => {
            if !text.is_empty() && parse_ymd(text).is_none() {
                return Err(format!(
                    "{column} 格式错误：必须为 YYYY-MM-DD 的公历合法日期（实际“{text}”）"
                ));
            }
        }
        Format::Attitude => {
            if text.is_empty() {
                return Ok(());
            }
            if !text.starts_with("关系：") {
                return Err(format!(
                    "{column} 格式错误：必须固定为“关系：XX；态度：YY”两段格式（实际“{text}”）"
                ));
            }
            let parts: Vec<&str> = text.split('；').collect();
            if parts.len() != 2 {
                return Err(format!(
                    "{column} 格式错误：必须只用全角“；”分隔一次，形成“关系：XX；态度：YY”"
                ));
            }
            let Some(relation) = parts[0].strip_prefix("关系：") else {
                return Err(format!("{column} 格式错误：第一段必须以“关系：”开头"));
            };
            let Some(attitude) = parts[1].strip_prefix("态度：") else {
                return Err(format!("{column} 格式错误：第二段必须以“态度：”开头"));
            };
            let relation_len = relation.trim().chars().count();
            let attitude_len = attitude.trim().chars().count();
            if relation_len == 0 || relation_len > 12 {
                return Err(format!(
                    "{column} 格式错误：“关系”段需为 1-12 字（实际 {relation_len} 字）"
                ));
            }
            if attitude_len == 0 || attitude_len > 60 {
                return Err(format!(
                    "{column} 格式错误：“态度”段需为 1-60 字（实际 {attitude_len} 字）"
                ));
            }
            if attitude.contains('；') {
                return Err(format!("{column} 格式错误：“态度”段内不能再使用“；”"));
            }
        }
        Format::Emotion => {
            if !text.is_empty() && !EMOTIONS.contains(&text) {
                return Err(format!(
                    "{column} 必须是以下之一：{}（实际“{text}”）",
                    EMOTIONS.join("、")
                ));
            }
        }
        Format::DiaryEventType => {
            if !text.is_empty() && !DIARY_EVENT_TYPES.contains(&text) {
                return Err(format!(
                    "{column} 必须是以下之一：{}（实际“{text}”）",
                    DIARY_EVENT_TYPES.join("、")
                ));
            }
        }
        Format::ChronicleCode => {
            if !text.is_empty() {
                let valid_shape = text.len() == 6
                    && text.starts_with("AM")
                    && text[2..].bytes().all(|b| b.is_ascii_digit());
                let number: u32 = if valid_shape {
                    text[2..].parse().unwrap_or(0)
                } else {
                    0
                };
                if !valid_shape || number == 0 {
                    return Err(format!(
                        "{column} 格式错误：必须为 AMxxxx 格式且从 AM0001 起（实际“{text}”）"
                    ));
                }
            }
        }
        Format::TimeSpan => {
            if text.is_empty() {
                return Ok(());
            }
            let Some((start, end)) = text.split_once(" ~ ") else {
                return Err(format!(
                    "{column} 格式错误：必须为“YYYY-MM-DD HH:MM ~ YYYY-MM-DD HH:MM”（实际“{text}”）"
                ));
            };
            if !parse_datetime_minute(start) || !parse_datetime_minute(end) {
                return Err(format!(
                    "{column} 格式错误：起止时间都必须为合法的 YYYY-MM-DD HH:MM（实际“{text}”）"
                ));
            }
        }
        Format::DiaryTime => {
            if !text.is_empty() && !parse_datetime_minute(text) {
                return Err(format!(
                    "{column} 格式错误：必须为 YYYY-MM-DD HH:MM 的合法时间（实际“{text}”）"
                ));
            }
        }
        Format::DiaryContent => {
            if !text.is_empty() {
                validate_diary_content(text, column)?;
            }
        }
        Format::SceneTime => {
            if !text.is_empty() && !parse_scene_time(text) {
                return Err(format!(
                    "{column} 格式错误：必须为 YYYY-MM-DD HH:MM 周几（周一至周日）（实际“{text}”）"
                ));
            }
        }
        Format::ElapsedTime => {
            if !parse_elapsed_time(text) {
                return Err(format!(
                    "{column} 格式错误：必须为 {{数值}}{{单位}}，多单位用空格连接；单位：纪元、千年、百年、年、月、周、天、小时、分（实际“{text}”）"
                ));
            }
        }
        Format::YesNo => {
            if !text.is_empty() && text != "是" && text != "否" {
                return Err(format!("{column} 必须是“是”或“否”（实际“{text}”）"));
            }
        }
    }
    Ok(())
}

fn parse_scene_time(text: &str) -> bool {
    let parts: Vec<&str> = text.split_whitespace().collect();
    if parts.len() != 3 {
        return false;
    }
    parse_ymd(parts[0]).is_some()
        && parse_hm(parts[1])
        && matches!(parts[2], "周一" | "周二" | "周三" | "周四" | "周五" | "周六" | "周日")
}

fn parse_elapsed_time(text: &str) -> bool {
    let compact: String = text.chars().filter(|ch| !ch.is_whitespace()).collect();
    if compact.is_empty() {
        return false;
    }
    let units = ["纪元", "千年", "百年", "小时", "年", "月", "周", "天", "分"];
    let mut rest = compact.as_str();
    let mut count = 0;
    while !rest.is_empty() {
        let digits_len = rest.chars().take_while(|ch| ch.is_ascii_digit()).count();
        if digits_len == 0 {
            return false;
        }
        let byte_len = rest
            .char_indices()
            .nth(digits_len)
            .map(|(index, _)| index)
            .unwrap_or(rest.len());
        let (_, after_digits) = rest.split_at(byte_len);
        let Some(unit) = units.iter().find(|unit| after_digits.starts_with(**unit)) else {
            return false;
        };
        rest = &after_digits[unit.len()..];
        count += 1;
    }
    count > 0
}

fn validate_diary_content(text: &str, column: &str) -> Result<(), String> {
    let mut visible = 0usize;
    let mut pending: Option<(&str, usize)> = None;
    let mut rest = text;
    while let Some(lt) = rest.find('<') {
        let before = &rest[..lt];
        visible += before.chars().count();
        rest = &rest[lt..];
        let Some(gt) = rest.find('>') else {
            return Err(format!(
                "{column} 包含未闭合的标签；仅允许白名单 <span class=\"...\"> 特殊标记"
            ));
        };
        let tag = &rest[..=gt];
        if tag == "</span>" {
            let Some((class, start)) = pending.take() else {
                return Err(format!("{column} 的 </span> 没有对应的开始标记"));
            };
            let inner_len = visible.saturating_sub(start);
            if class == "censored" && !(2..=5).contains(&inner_len) {
                return Err(format!(
                    "{column} 的 censored 内容必须为 2-5 个字（实际 {inner_len} 字）"
                ));
            }
        } else if let Some(inner) = tag
            .strip_prefix("<span class=\"")
            .and_then(|value| value.strip_suffix("\">"))
        {
            if pending.is_some() {
                return Err(format!("{column} 的特殊标记不能嵌套"));
            }
            if !DIARY_MARKERS.contains(&inner) {
                return Err(format!(
                    "{column} 包含不支持的特殊标记“{inner}”；可用标记：{}",
                    DIARY_MARKERS.join("、")
                ));
            }
            pending = Some((inner, visible));
        } else {
            return Err(format!(
                "{column} 包含不允许的标签；仅允许白名单 <span class=\"...\"> 特殊标记"
            ));
        }
        rest = &rest[gt + 1..];
    }
    visible += rest.chars().count();
    if let Some((class, _)) = pending {
        return Err(format!(
            "{column} 的特殊标记 <span class=\"{class}\"> 未闭合"
        ));
    }
    if visible > 400 {
        return Err(format!(
            "{column} 超长（可见上限 400 字，实际 {visible} 字）"
        ));
    }
    Ok(())
}

fn strip_html_tags(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '<' {
            let next = chars.get(i + 1).copied();
            if next
                .map(|c| c.is_ascii_alphabetic() || c == '/' || c == '!' || c == '?')
                .unwrap_or(false)
            {
                if let Some(rel) = chars[i + 1..].iter().position(|&c| c == '>') {
                    i += rel + 2;
                    continue;
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn validate_column_value(col: &ColumnDef, value: &Value) -> Result<Value, String> {
    match col.kind {
        ColumnType::String | ColumnType::Text => {
            let Some(text) = value.as_str() else {
                return Err(format!(
                    "列“{}”类型错误：需要文本字符串，实际为 {}",
                    col.name,
                    type_name(value)
                ));
            };
            let original = text.trim();
            let len = original.chars().count();
            if let Some(max_len) = col.max_len {
                if len > max_len {
                    return Err(format!(
                        "{} 超长（上限 {} 字，实际 {} 字）",
                        col.name, max_len, len
                    ));
                }
            }
            if col.required && original.is_empty() {
                return Err(format!("{} 不能为空", col.name));
            }
            if let Some(format) = col.format {
                validate_format(format, col.name, original)?;
            }
            let cleaned = strip_html_tags(text);
            let trimmed = cleaned.trim();
            Ok(Value::String(trimmed.to_string()))
        }
        ColumnType::Int => {
            let Some(number) = value
                .as_number()
                .filter(|_| value.is_i64())
                .and_then(|_| value.as_i64())
            else {
                let detail = match value {
                    Value::Number(n) => format!("需要整数，实际 {n}"),
                    other => format!("需要整数，实际为 {}", type_name(other)),
                };
                return Err(format!("列“{}”类型错误：{detail}", col.name));
            };
            let range_text = match (col.min, col.max) {
                (Some(min), Some(max)) => format!("{min}..={max}"),
                (Some(min), None) => format!("≥{min}"),
                (None, Some(max)) => format!("≤{max}"),
                (None, None) => "任意整数".to_string(),
            };
            if col.min.map(|min| number < min).unwrap_or(false)
                || col.max.map(|max| number > max).unwrap_or(false)
            {
                return Err(format!(
                    "{} 超出范围（允许 {range_text}，实际 {number}）",
                    col.name
                ));
            }
            Ok(Value::Number(number.into()))
        }
    }
}

fn default_value_for(col: &ColumnDef) -> Value {
    match col.default {
        ColumnDefault::Empty => Value::String(String::new()),
        ColumnDefault::Text(text) => Value::String(text.to_string()),
        ColumnDefault::Int(number) => Value::Number(number.into()),
    }
}

/// 解析并校验单行输入对象（不含行号/批量上下文前缀）。
///
/// 返回 `(调用方提供的 row_id, 已校验并 trim 的业务列子集)`。
/// `row_id` 属于系统列，不参与未知列检查；它不是正整数或类型不是整数时报错。
pub fn parse_row_input(
    def: &MemoryTableDef,
    raw: &Value,
) -> Result<(Option<i64>, Map<String, Value>), String> {
    let Some(obj) = raw.as_object() else {
        return Err(format!("每行数据必须是 JSON 对象，实际为 {}", type_name(raw)));
    };
    let mut fields = Map::new();
    let mut row_id = None;
    for (key, value) in obj {
        if key == "row_id" {
            let Some(id) = value
                .as_number()
                .filter(|_| value.as_i64().is_some())
                .and_then(|_| value.as_i64())
            else {
                return Err(format!("row_id 必须是正整数，实际为 {}", value));
            };
            if id <= 0 {
                return Err(format!("row_id 必须是正整数，实际为 {id}"));
            }
            if def.single_row && id != 1 {
                return Err(format!(
                    "{} 只允许单行 row_id=1，拒绝 row_id={id}",
                    def.name
                ));
            }
            row_id = Some(id);
            continue;
        }
        let Some(col) = def.column(key) else {
            return Err(format!(
                "未知列“{key}”；可用列：{}",
                def.column_names().join(", ")
            ));
        };
        let normalized = validate_column_value(col, value)?;
        fields.insert(key.clone(), normalized);
    }
    Ok((row_id, fields))
}

/// 把输入字段合并进目标已有行（或新行默认值），校验完整行并返回全部定义列。
pub fn complete_row_fields(
    def: &MemoryTableDef,
    existing: Option<&Map<String, Value>>,
    input: &Map<String, Value>,
) -> Result<Map<String, Value>, String> {
    let mut out = Map::new();
    for col in &def.columns {
        let raw = input
            .get(col.name)
            .or_else(|| existing.and_then(|row| row.get(col.name)))
            .cloned()
            .unwrap_or_else(|| default_value_for(col));
        let normalized = validate_column_value(col, &raw)?;
        out.insert(col.name.to_string(), normalized);
    }
    Ok(out)
}

fn sorted_pair_key(a: &str, b: &str) -> (String, String) {
    if a <= b {
        (a.to_string(), b.to_string())
    } else {
        (b.to_string(), a.to_string())
    }
}

fn field_string<'a>(fields: &'a Map<String, Value>, col: &str) -> Option<&'a str> {
    fields
        .get(col)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

fn unique_key_value_desc(def: &MemoryTableDef, fields: &Map<String, Value>) -> String {
    match def.unique_key {
        UniqueKey::Name(col) | UniqueKey::Code(col) => field_string(fields, col)
            .map(|value| format!("“{value}”"))
            .unwrap_or_default(),
        UniqueKey::UnorderedPair(a, b) => {
            let av = field_string(fields, a).unwrap_or("");
            let bv = field_string(fields, b).unwrap_or("");
            if av.is_empty() && bv.is_empty() {
                String::new()
            } else {
                format!("“{av} / {bv}”")
            }
        }
        UniqueKey::Singleton | UniqueKey::AutoRowId => String::new(),
    }
}

fn find_unique_match(
    def: &MemoryTableDef,
    fields: &Map<String, Value>,
    rows: &BTreeMap<i64, StoredRow>,
) -> Option<i64> {
    match def.unique_key {
        UniqueKey::Singleton | UniqueKey::AutoRowId => None,
        UniqueKey::Name(col) => {
            let value = field_string(fields, col)?;
            rows.values()
                .find(|row| row.data_text(col) == value)
                .map(|row| row.row_id)
        }
        UniqueKey::UnorderedPair(a, b) => {
            let av = field_string(fields, a)?;
            let bv = field_string(fields, b)?;
            let key = sorted_pair_key(av, bv);
            rows.values()
                .find(|row| {
                    let ra = row.data_text(a);
                    let rb = row.data_text(b);
                    !ra.is_empty()
                        && !rb.is_empty()
                        && sorted_pair_key(&ra, &rb) == key
                })
                .map(|row| row.row_id)
        }
        UniqueKey::Code(col) => {
            let value = field_string(fields, col)?;
            rows.values()
                .find(|row| row.data_text(col) == value)
                .map(|row| row.row_id)
        }
    }
}

fn validate_unique_in_rows(
    def: &MemoryTableDef,
    fields: &Map<String, Value>,
    target_row_id: Option<i64>,
    rows: &BTreeMap<i64, StoredRow>,
) -> Result<(), String> {
    match def.unique_key {
        UniqueKey::Singleton => Ok(()),
        UniqueKey::AutoRowId => Ok(()),
        UniqueKey::Name(col) => {
            let value = fields
                .get(col)
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if let Some(other) = rows.values().find(|row| {
                Some(row.row_id) != target_row_id && row.data_text(col) == value
            }) {
                return Err(format!(
                    "{col}“{value}”已存在（row_id={}）",
                    other.row_id
                ));
            }
            Ok(())
        }
        UniqueKey::UnorderedPair(a, b) => {
            let av = fields.get(a).and_then(Value::as_str).unwrap_or("").trim();
            let bv = fields.get(b).and_then(Value::as_str).unwrap_or("").trim();
            if av == bv {
                return Err(format!("{a} 与 {b} 不能相同（实际都为“{av}”）"));
            }
            let key = sorted_pair_key(av, bv);
            if let Some(other) = rows.values().find(|row| {
                if Some(row.row_id) == target_row_id {
                    return false;
                }
                let ra = row.data_text(a);
                let rb = row.data_text(b);
                !ra.is_empty()
                    && !rb.is_empty()
                    && sorted_pair_key(&ra, &rb) == key
            }) {
                return Err(format!(
                    "{a} 与 {b} 的无序对“{av} / {bv}”已存在（row_id={}）",
                    other.row_id
                ));
            }
            Ok(())
        }
        UniqueKey::Code(col) => {
            let value = fields
                .get(col)
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if let Some(other) = rows.values().find(|row| {
                Some(row.row_id) != target_row_id && row.data_text(col) == value
            }) {
                return Err(format!("{col}“{value}”已存在（row_id={}）", other.row_id));
            }
            Ok(())
        }
    }
}

// ---------------------------------------------------------------------------
// 存储
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct StoredRow {
    pub row_id: i64,
    pub updated_at: i64,
    pub data: Map<String, Value>,
}

impl StoredRow {
    #[cfg(test)]
    pub fn new(row_id: i64, updated_at: i64, data: Map<String, Value>) -> Self {
        StoredRow {
            row_id,
            updated_at,
            data,
        }
    }

    pub fn data_text(&self, col: &str) -> String {
        match self.data.get(col) {
            Some(Value::String(text)) => text.trim().to_string(),
            Some(Value::Number(n)) => n.to_string(),
            Some(Value::Bool(flag)) => flag.to_string(),
            _ => String::new(),
        }
    }

    pub fn to_json(&self) -> Value {
        let mut obj = self.data.clone();
        obj.insert("row_id".into(), json!(self.row_id));
        obj.insert("updated_at".into(), json!(self.updated_at));
        Value::Object(obj)
    }
}

pub fn init_schema(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS memory_rows (
             session_id INTEGER NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
             table_id TEXT NOT NULL,
             row_id INTEGER NOT NULL,
             data TEXT NOT NULL,
             updated_at INTEGER NOT NULL,
             PRIMARY KEY (session_id, table_id, row_id)
         );
         CREATE INDEX IF NOT EXISTS idx_memory_rows_session_table
             ON memory_rows(session_id, table_id);
         CREATE TABLE IF NOT EXISTS memory_table_settings (
             session_id INTEGER NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
             table_id TEXT NOT NULL,
             injection_mode TEXT NOT NULL CHECK (injection_mode IN ('full', 'index_keyword', 'tool_only')),
             PRIMARY KEY (session_id, table_id)
         );
         CREATE TABLE IF NOT EXISTS memory_counters (
             session_id INTEGER NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
             table_id TEXT NOT NULL,
             last_row_id INTEGER NOT NULL DEFAULT 0,
             last_code INTEGER NOT NULL DEFAULT 0,
             PRIMARY KEY (session_id, table_id)
         );",
    )
    .map_err(|e| format!("初始化记忆表数据库失败：{e}"))
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn load_rows_map(
    conn: &Connection,
    session_id: i64,
    table_id: &str,
) -> Result<BTreeMap<i64, StoredRow>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT row_id, data, updated_at FROM memory_rows
             WHERE session_id = ?1 AND table_id = ?2 ORDER BY row_id ASC",
        )
        .map_err(|e| format!("读取记忆表行失败：{e}"))?;
    let mapped = stmt
        .query_map(params![session_id, table_id], |row| {
            let row_id: i64 = row.get(0)?;
            let data_text: String = row.get(1)?;
            let updated_at: i64 = row.get(2)?;
            Ok((row_id, data_text, updated_at))
        })
        .map_err(|e| format!("读取记忆表行失败：{e}"))?;
    let mut map = BTreeMap::new();
    for entry in mapped {
        let (row_id, data_text, updated_at) = entry.map_err(|e| format!("读取记忆表行失败：{e}"))?;
        let parsed: Value = serde_json::from_str(&data_text)
            .map_err(|e| format!("记忆表第 {row_id} 行 JSON 损坏：{e}"))?;
        let Some(obj) = parsed.as_object() else {
            return Err(format!("记忆表第 {row_id} 行 JSON 不是对象"));
        };
        let mut data = obj.clone();
        for value in data.values_mut() {
            if let Value::String(text) = value {
                *text = strip_html_tags(text);
            }
        }
        data.insert("row_id".into(), json!(row_id));
        map.insert(
            row_id,
            StoredRow {
                row_id,
                updated_at,
                data,
            },
        );
    }
    Ok(map)
}

/// 读取某会话某张表的全部行（row_id 升序）；供压缩管线等只读场景使用。
pub fn load_rows(
    conn: &Connection,
    session_id: i64,
    table_id: &str,
) -> Result<Vec<StoredRow>, String> {
    let def = table_def(table_id)?;
    Ok(load_rows_map(conn, session_id, def.id)?
        .into_values()
        .collect())
}

pub fn effective_injection_mode(
    conn: &Connection,
    session_id: i64,
    def: &MemoryTableDef,
) -> Result<InjectionMode, String> {
    let stored: Option<String> = conn
        .query_row(
            "SELECT injection_mode FROM memory_table_settings
             WHERE session_id = ?1 AND table_id = ?2",
            params![session_id, def.id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| format!("读取记忆表注入方式失败：{e}"))?;
    match stored {
        Some(mode) => Ok(InjectionMode::parse(&mode)?),
        None => Ok(def.default_injection),
    }
}

pub fn set_injection_mode(
    conn: &Connection,
    session_id: i64,
    table_id: &str,
    mode: InjectionMode,
) -> Result<(), String> {
    let def = table_def(table_id)?;
    conn.execute(
        "INSERT INTO memory_table_settings (session_id, table_id, injection_mode)
         VALUES (?1, ?2, ?3)
         ON CONFLICT(session_id, table_id) DO UPDATE SET injection_mode = excluded.injection_mode",
        params![session_id, def.id, mode.as_str()],
    )
    .map_err(|e| format!("保存记忆表注入方式失败：{e}"))?;
    Ok(())
}

fn row_count(conn: &Connection, session_id: i64, table_id: &str) -> Result<i64, String> {
    conn.query_row(
        "SELECT COUNT(*) FROM memory_rows WHERE session_id = ?1 AND table_id = ?2",
        params![session_id, table_id],
        |row| row.get(0),
    )
    .map_err(|e| format!("统计记忆表行数失败：{e}"))
}

fn column_json(col: &ColumnDef) -> Value {
    let enum_values = match col.format {
        Some(Format::Emotion) => Some(EMOTIONS),
        Some(Format::DiaryEventType) => Some(DIARY_EVENT_TYPES),
        Some(Format::DiaryContent) => Some(DIARY_MARKERS),
        _ => None,
    };
    json!({
        "name": col.name,
        "type": col.kind.as_str(),
        "max_len": col.max_len,
        "required": col.required,
        "default": default_value_for(col),
        "format": col.format.map(|f| f.description()),
        "enum": enum_values,
        "min": col.min,
        "max": col.max,
    })
}

fn table_summary_json(
    conn: &Connection,
    session_id: i64,
    def: &MemoryTableDef,
) -> Result<Value, String> {
    let mode = effective_injection_mode(conn, session_id, def)?;
    Ok(json!({
        "id": def.id,
        "name": def.name,
        "single_row": def.single_row,
        "unique_key": def.unique_key.description(),
        "default_injection": def.default_injection.as_str(),
        "default_injection_label": def.default_injection.label(),
        "injection_mode": mode.as_str(),
        "injection_mode_label": mode.label(),
        "ai_normal_delete": def.ai_normal_delete,
        "row_count": row_count(conn, session_id, def.id)?,
        "columns": def.columns.iter().map(column_json).collect::<Vec<_>>(),
        "rules": def.rules,
    }))
}

pub fn list_tables_value(conn: &Connection, session_id: i64) -> Result<Value, String> {
    let order: Vec<String> = tables().iter().map(|def| def.id.to_string()).collect();
    list_tables_value_ordered(conn, session_id, &order)
}

pub fn list_tables_value_ordered(
    conn: &Connection,
    session_id: i64,
    order: &[String],
) -> Result<Value, String> {
    let mut tables_json = Vec::new();
    let mut seen = Vec::new();
    for id in order {
        if let Ok(def) = table_def(id) {
            tables_json.push(table_summary_json(conn, session_id, def)?);
            seen.push(def.id);
        }
    }
    for def in tables() {
        if !seen.contains(&def.id) {
            tables_json.push(table_summary_json(conn, session_id, def)?);
        }
    }
    Ok(json!({
        "ok": true,
        "session_id": session_id,
        "tables": tables_json,
        "injection_modes": ["full", "index_keyword", "tool_only"],
    }))
}

pub fn describe_table_value(
    conn: &Connection,
    session_id: i64,
    table_id: &str,
) -> Result<Value, String> {
    let def = table_def(table_id)?;
    let mode = effective_injection_mode(conn, session_id, def)?;
    Ok(json!({
        "ok": true,
        "session_id": session_id,
        "id": def.id,
        "name": def.name,
        "single_row": def.single_row,
        "unique_key": def.unique_key.description(),
        "default_injection": def.default_injection.as_str(),
        "default_injection_label": def.default_injection.label(),
        "injection_mode": mode.as_str(),
        "injection_mode_label": mode.label(),
        "index_columns": def.index_columns,
        "keyword_columns": def.keyword_columns,
        "ai_normal_delete": def.ai_normal_delete,
        "row_count": row_count(conn, session_id, def.id)?,
        "columns": def.columns.iter().map(column_json).collect::<Vec<_>>(),
        "rules": def.rules,
    }))
}

pub fn rows_value(
    conn: &Connection,
    session_id: i64,
    table_id: &str,
) -> Result<Value, String> {
    let def = table_def(table_id)?;
    let rows = load_rows_map(conn, session_id, def.id)?;
    let rows_json: Vec<Value> = rows.values().map(StoredRow::to_json).collect();
    Ok(json!({
        "ok": true,
        "session_id": session_id,
        "table": def.id,
        "table_name": def.name,
        "total_rows": rows_json.len(),
        "rows": rows_json,
    }))
}

fn ensure_delete_allowed(mode: MemoryWriteMode, def: &MemoryTableDef) -> Result<(), String> {
    match mode {
        MemoryWriteMode::User => Ok(()),
        MemoryWriteMode::AiNormal => {
            if def.ai_normal_delete {
                Ok(())
            } else {
                Err("本表禁止 AI 删除；仅在场角色表、即时生理反应表可按规则删除".into())
            }
        }
        MemoryWriteMode::Compression => {
            if matches!(def.id, "present_characters" | "instant_physiology" | "romance_diary" | "chronicle")
            {
                Ok(())
            } else {
                Err(format!(
                    "压缩模式下{}禁止删除，只能改写已有字段",
                    def.name
                ))
            }
        }
    }
}

fn chronicle_code_number(code: &str) -> i64 {
    if code.len() == 6 && code.starts_with("AM") {
        code[2..].parse::<i64>().unwrap_or(0)
    } else {
        0
    }
}

fn load_counter(
    conn: &Connection,
    session_id: i64,
    table_id: &str,
) -> Result<(i64, i64), String> {
    let existing: Option<(i64, i64)> = conn
        .query_row(
            "SELECT last_row_id, last_code FROM memory_counters
             WHERE session_id = ?1 AND table_id = ?2",
            params![session_id, table_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(|e| format!("读取记忆表计数器失败：{e}"))?;
    Ok(existing.unwrap_or((0, 0)))
}

fn store_counter(
    conn: &Connection,
    session_id: i64,
    table_id: &str,
    last_row_id: i64,
    last_code: i64,
) -> Result<(), String> {
    conn.execute(
        "INSERT INTO memory_counters (session_id, table_id, last_row_id, last_code)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(session_id, table_id) DO UPDATE SET
             last_row_id = excluded.last_row_id,
             last_code = excluded.last_code",
        params![session_id, table_id, last_row_id, last_code],
    )
    .map_err(|e| format!("保存记忆表计数器失败：{e}"))?;
    Ok(())
}

/// 批量原子 upsert；按 `row_id` 或唯一键匹配更新，不存在则插入。
pub fn upsert_rows(
    conn: &Connection,
    session_id: i64,
    table_id: &str,
    rows: &[Value],
    mode: MemoryWriteMode,
) -> Result<Value, String> {
    upsert_rows_inner(conn, session_id, table_id, rows, mode, WriteIntent::Upsert)
}

/// 仅插入新行；唯一键已存在或单行表已有行时返回错误，不更新已有行。
pub fn insert_rows(
    conn: &Connection,
    session_id: i64,
    table_id: &str,
    rows: &[Value],
    mode: MemoryWriteMode,
) -> Result<Value, String> {
    upsert_rows_inner(conn, session_id, table_id, rows, mode, WriteIntent::InsertOnly)
}

enum WriteIntent {
    Upsert,
    InsertOnly,
}

fn upsert_rows_inner(
    conn: &Connection,
    session_id: i64,
    table_id: &str,
    rows: &[Value],
    mode: MemoryWriteMode,
    intent: WriteIntent,
) -> Result<Value, String> {
    let def = table_def(table_id)?;
    if rows.is_empty() {
        return Err("rows 必须是非空数组".into());
    }
    let tx = conn
        .unchecked_transaction()
        .map_err(|e| format!("开始记忆表写入事务失败：{e}"))?;
    let mut existing = load_rows_map(&tx, session_id, def.id)?;
    let max_existing_row = existing.keys().next_back().copied().unwrap_or(0);
    let max_existing_code = existing
        .values()
        .map(|row| chronicle_code_number(&row.data_text("编码索引")))
        .max()
        .unwrap_or(0);
    let (mut last_row_id, mut last_code) = load_counter(&tx, session_id, def.id)?;
    last_row_id = last_row_id.max(max_existing_row);
    last_code = last_code.max(max_existing_code);
    let max_updated: i64 = existing
        .values()
        .map(|row| row.updated_at)
        .max()
        .unwrap_or(0);
    let timestamp = now_ms().max(max_updated + 1);

    let mut results = Vec::with_capacity(rows.len());
    for (index, raw) in rows.iter().enumerate() {
        let prefix = format!("第 {} 行：", index + 1);
        let outcome = (|| -> Result<(i64, bool, Map<String, Value>), String> {
            let (provided_row_id, input_fields) = parse_row_input(def, raw)?;
            let target = match def.unique_key {
                UniqueKey::Singleton => {
                    if existing.contains_key(&1) {
                        Some(1)
                    } else {
                        None
                    }
                }
                _ => {
                    let row_id_hit = provided_row_id.filter(|id| existing.contains_key(id));
                    let key_hit = find_unique_match(def, &input_fields, &existing);
                    if let (Some(a), Some(b)) = (row_id_hit, key_hit) {
                        if a != b {
                            let value = unique_key_value_desc(def, &input_fields);
                            return Err(format!(
                                "row_id={a} 与唯一键（{}）指向不同已有行（row_id={b}，唯一键值{value}已存在），请确认要更新的目标",
                                def.unique_key.description()
                            ));
                        }
                    }
                    row_id_hit.or(key_hit)
                }
            };
            if matches!(intent, WriteIntent::InsertOnly) {
                if let Some(existing_id) = target {
                    if def.single_row {
                        return Err(format!(
                            "{} 只允许单行，已存在 row_id={existing_id}",
                            def.name
                        ));
                    }
                    let value = unique_key_value_desc(def, &input_fields);
                    let detail = if value.is_empty() {
                        format!("row_id={existing_id}")
                    } else {
                        format!("唯一键值{value}已存在（row_id={existing_id}）")
                    };
                    return Err(format!("{} 不能新增重复行：{detail}", def.name));
                }
            }
            let is_update = target.is_some();
            match mode {
                MemoryWriteMode::AiNormal => {
                    if is_update && matches!(def.id, "romance_diary" | "chronicle") {
                        if def.id == "chronicle" {
                            if let Some(code) = field_string(&input_fields, "编码索引") {
                                if let Some(hit) = find_unique_match(def, &input_fields, &existing) {
                                    return Err(format!(
                                        "编码索引“{code}”已存在（row_id={hit}）；本表普通整理禁止更新，只能分配新的编码索引并插入新行"
                                    ));
                                }
                            }
                        }
                        return Err(format!(
                            "本表（{}）普通整理禁止更新已有行，只能插入新行",
                            def.name
                        ));
                    }
                }
                MemoryWriteMode::Compression => {
                    if !is_update && !matches!(def.id, "romance_diary" | "chronicle") {
                        return Err(format!(
                            "压缩模式下{}只允许改写已有行，不允许新增行",
                            def.name
                        ));
                    }
                }
                MemoryWriteMode::User => {}
            }

            let merged = complete_row_fields(def, target.and_then(|id| existing.get(&id).map(|r| &r.data)), &input_fields)?;
            validate_unique_in_rows(def, &merged, target, &existing)?;

            let (row_id, was_update) = if let Some(target_id) = target {
                (target_id, true)
            } else if def.single_row {
                if existing.is_empty() {
                    last_row_id = last_row_id.max(1);
                    (1, false)
                } else {
                    return Err(format!("{} 只允许单行，已存在 row_id=1", def.name));
                }
            } else {
                last_row_id += 1;
                (last_row_id, false)
            };

            if let Some(code) = merged.get("编码索引").and_then(Value::as_str) {
                last_code = last_code.max(chronicle_code_number(code));
            }

            let mut data = merged;
            data.insert("row_id".into(), json!(row_id));
            let data_text = Value::Object(data.clone()).to_string();
            if was_update {
                tx.execute(
                    "UPDATE memory_rows SET data = ?1, updated_at = ?2
                     WHERE session_id = ?3 AND table_id = ?4 AND row_id = ?5",
                    params![data_text, timestamp, session_id, def.id, row_id],
                )
                .map_err(|e| format!("更新记忆表行失败：{e}"))?;
            } else {
                tx.execute(
                    "INSERT INTO memory_rows (session_id, table_id, row_id, data, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![session_id, def.id, row_id, data_text, timestamp],
                )
                .map_err(|e| format!("插入记忆表行失败：{e}"))?;
            }
            Ok((row_id, was_update, data))
        })();

        match outcome {
            Ok((row_id, was_update, data)) => {
                existing.insert(
                    row_id,
                    StoredRow {
                        row_id,
                        updated_at: timestamp,
                        data: data.clone(),
                    },
                );
                let mut obj = data;
                obj.insert("row_id".into(), json!(row_id));
                obj.insert("updated_at".into(), json!(timestamp));
                obj.insert(
                    "action".into(),
                    Value::String(if was_update { "updated" } else { "inserted" }.into()),
                );
                results.push(Value::Object(obj));
            }
            Err(err) => {
                return Err(format!("{prefix}{err}"));
            }
        }
    }

    store_counter(&tx, session_id, def.id, last_row_id, last_code)?;
    tx.commit()
        .map_err(|e| format!("提交记忆表写入失败：{e}"))?;
    Ok(json!({
        "ok": true,
        "session_id": session_id,
        "table": def.id,
        "table_name": def.name,
        "upserted": results.len(),
        "rows": results,
    }))
}

/// 删除指定 row_id；权限先于执行，未找到的 id 在结果中列明。
pub fn delete_rows(
    conn: &Connection,
    session_id: i64,
    table_id: &str,
    row_ids: &[i64],
    mode: MemoryWriteMode,
) -> Result<Value, String> {
    let def = table_def(table_id)?;
    ensure_delete_allowed(mode, def)?;
    for id in row_ids {
        if *id <= 0 {
            return Err(format!("row_id 必须是正整数，实际为 {id}"));
        }
    }
    let tx = conn
        .unchecked_transaction()
        .map_err(|e| format!("开始记忆表删除事务失败：{e}"))?;
    let mut deleted = Vec::new();
    let mut not_found = Vec::new();
    let mut seen = HashSet::new();
    for id in row_ids {
        if !seen.insert(*id) {
            continue;
        }
        let changed = tx
            .execute(
                "DELETE FROM memory_rows WHERE session_id = ?1 AND table_id = ?2 AND row_id = ?3",
                params![session_id, def.id, id],
            )
            .map_err(|e| format!("删除记忆表行失败：{e}"))?;
        if changed > 0 {
            deleted.push(*id);
        } else {
            not_found.push(*id);
        }
    }
    tx.commit()
        .map_err(|e| format!("提交记忆表删除失败：{e}"))?;
    Ok(json!({
        "ok": true,
        "session_id": session_id,
        "table": def.id,
        "table_name": def.name,
        "deleted": deleted,
        "not_found": not_found,
    }))
}

// ---------------------------------------------------------------------------
// 注入选择与渲染
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InjectionSelection {
    None,
    FullRows(Vec<i64>),
    IndexAndKeyword {
        index_row_ids: Vec<i64>,
        keyword_row_ids: Vec<i64>,
    },
}

pub fn select_injection(
    def: &MemoryTableDef,
    rows: &[StoredRow],
    mode: InjectionMode,
    keyword_context: &str,
) -> InjectionSelection {
    match mode {
        InjectionMode::ToolOnly => InjectionSelection::None,
        InjectionMode::Full => {
            if rows.is_empty() {
                InjectionSelection::None
            } else {
                InjectionSelection::FullRows(rows.iter().map(|row| row.row_id).collect())
            }
        }
        InjectionMode::IndexKeyword => {
            if rows.is_empty() {
                return InjectionSelection::None;
            }
            let index_row_ids = if def.index_columns.is_empty() {
                Vec::new()
            } else {
                rows.iter().map(|row| row.row_id).collect()
            };
            let keyword_row_ids = rows
                .iter()
                .filter(|row| {
                    def.keyword_columns.iter().any(|col| {
                        let value = row.data_text(col);
                        if value.is_empty() {
                            false
                        } else {
                            keyword_context.contains(&value)
                        }
                    })
                })
                .map(|row| row.row_id)
                .collect::<Vec<_>>();
            if index_row_ids.is_empty() && keyword_row_ids.is_empty() {
                InjectionSelection::None
            } else {
                InjectionSelection::IndexAndKeyword {
                    index_row_ids,
                    keyword_row_ids,
                }
            }
        }
    }
}

fn format_field(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(flag)) => flag.to_string(),
        _ => String::new(),
    }
}

fn render_full_block(def: &MemoryTableDef, title: &str, rows: &[&StoredRow]) -> String {
    let mut out = String::new();
    out.push_str(title);
    out.push('\n');
    out.push_str("列名：");
    out.push_str(&def.column_names().join("、"));
    for row in rows {
        out.push_str(&format!("\n行（row_id={}）\n", row.row_id));
        for col in &def.columns {
            let value = format_field(row.data.get(col.name));
            let shown = if value.is_empty() { "（空）".to_string() } else { value };
            out.push_str(&format!("{}：{}\n", col.name, shown));
        }
    }
    out.trim_end().to_string()
}

fn render_index_block(def: &MemoryTableDef, rows: &[&StoredRow]) -> String {
    let mut out = String::new();
    out.push_str(&format!("【{}（{}）· 索引】", def.name, def.id));
    out.push('\n');
    out.push_str("索引列：");
    out.push_str(&def.index_columns.join("、"));
    for row in rows {
        out.push_str(&format!("\nrow_id={}：", row.row_id));
        let parts: Vec<String> = def
            .index_columns
            .iter()
            .map(|col| {
                let value = format_field(row.data.get(*col));
                let shown = if value.is_empty() { "（空）" } else { value.as_str() };
                format!("{}={}", col, shown)
            })
            .collect();
        out.push_str(&parts.join("；"));
    }
    out
}

/// 单表注入文本；无内容时返回空串。
pub fn injection_text_for_table(
    def: &MemoryTableDef,
    rows: &[StoredRow],
    mode: InjectionMode,
    keyword_context: &str,
) -> String {
    let selection = select_injection(def, rows, mode, keyword_context);
    match selection {
        InjectionSelection::None => String::new(),
        InjectionSelection::FullRows(ids) => {
            let wanted: HashSet<i64> = ids.into_iter().collect();
            let selected: Vec<&StoredRow> =
                rows.iter().filter(|row| wanted.contains(&row.row_id)).collect();
            render_full_block(
                def,
                &format!("【{}（{}）· 整表】", def.name, def.id),
                &selected,
            )
        }
        InjectionSelection::IndexAndKeyword {
            index_row_ids,
            keyword_row_ids,
        } => {
            let index_set: HashSet<i64> = index_row_ids.into_iter().collect();
            let keyword_set: HashSet<i64> = keyword_row_ids.into_iter().collect();
            let mut blocks = Vec::new();
            if !index_set.is_empty() {
                let index_rows: Vec<&StoredRow> = rows
                    .iter()
                    .filter(|row| index_set.contains(&row.row_id))
                    .collect();
                blocks.push(render_index_block(def, &index_rows));
            }
            if !keyword_set.is_empty() {
                let keyword_rows: Vec<&StoredRow> = rows
                    .iter()
                    .filter(|row| keyword_set.contains(&row.row_id))
                    .collect();
                blocks.push(render_full_block(
                    def,
                    &format!("【{}（{}）· 关键词命中行】", def.name, def.id),
                    &keyword_rows,
                ));
            }
            blocks.join("\n\n")
        }
    }
}

pub fn injection_text_for_session(
    conn: &Connection,
    session_id: i64,
    keyword_context: &str,
) -> Result<String, String> {
    let mut blocks = Vec::new();
    for def in tables() {
        let mode = effective_injection_mode(conn, session_id, def)?;
        if mode == InjectionMode::ToolOnly {
            continue;
        }
        let rows = load_rows_map(conn, session_id, def.id)?
            .into_values()
            .collect::<Vec<_>>();
        let text = injection_text_for_table(def, &rows, mode, keyword_context);
        if !text.trim().is_empty() {
            blocks.push(text);
        }
    }
    Ok(blocks.join("\n\n"))
}

// ---------------------------------------------------------------------------
// 主模型只读工具
// ---------------------------------------------------------------------------

pub const TOOL_TABLE_LIST: &str = "table_list";
pub const TOOL_TABLE_DESCRIBE: &str = "table_describe";
pub const TOOL_TABLE_READ: &str = "table_read";
pub const TOOL_TABLE_UPSERT: &str = "table_upsert";
pub const TOOL_TABLE_DELETE: &str = "table_delete";

pub fn is_memory_read_tool(name: &str) -> bool {
    matches!(name, TOOL_TABLE_LIST | TOOL_TABLE_DESCRIBE | TOOL_TABLE_READ)
}

pub fn is_memory_write_tool(name: &str) -> bool {
    matches!(name, TOOL_TABLE_UPSERT | TOOL_TABLE_DELETE)
}

/// 记忆模型写工具定义（table_upsert / table_delete）；主模型永远不携带这些工具。
pub fn memory_write_tool_definitions() -> Vec<Value> {
    vec![
        json!({
            "type": "function",
            "function": {
                "name": TOOL_TABLE_UPSERT,
                "description": "按 row_id 或唯一键批量原子更新/插入记忆表行。每行是 JSON 对象，可含 row_id 与任意业务中文列的子集；命中已有行时部分合并更新，未命中则插入并由存储层分配新 row_id（忽略调用方未知 row_id）。正常整理禁止更新恋爱日记表与纪要表已有行；未知列、类型/长度/格式/唯一键错误会返回可读错误，请修正后重试。",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "table": {
                            "type": "string",
                            "description": "记忆表 ID，例如 romance_targets、present_characters。"
                        },
                        "rows": {
                            "type": "array",
                            "items": { "type": "object" },
                            "description": "要写入的行对象数组（非空）；键必须是精确中文列名或 row_id。"
                        }
                    },
                    "required": ["table", "rows"],
                    "additionalProperties": false
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": TOOL_TABLE_DELETE,
                "description": "按 row_id 删除记忆表行。正常整理只允许删除在场角色表与即时生理反应表的行；其他表禁止 AI 删除。不存在的 row_id 会在结果 not_found 中列明。",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "table": {
                            "type": "string",
                            "description": "记忆表 ID。"
                        },
                        "row_ids": {
                            "type": "array",
                            "items": { "type": "integer" },
                            "description": "要删除的正整数 row_id 数组（非空）。"
                        }
                    },
                    "required": ["table", "row_ids"],
                    "additionalProperties": false
                }
            }
        }),
    ]
}

/// 记忆模型完整工具集：只读工具 + 写工具。
pub fn memory_all_tool_definitions() -> Vec<Value> {
    let mut defs = memory_tool_definitions();
    defs.extend(memory_write_tool_definitions());
    defs
}

/// 压缩任务的工具集：工具名与存储权限不变，仅把写工具说明改为压缩模式规则。
pub fn memory_compression_tool_definitions() -> Vec<Value> {
    let mut defs = memory_tool_definitions();
    defs.push(json!({
        "type": "function",
        "function": {
            "name": TOOL_TABLE_UPSERT,
            "description": "压缩模式批量原子更新/插入当前记忆表行。压缩模式权限：纪要表与恋爱日记表可插入、更新/合并旧行并删除被合并的旧行；在场角色表与即时生理反应表仅允许改写已有行（不允许新增）；其余表只允许改写已有行，不允许新增。按 row_id 或唯一键匹配更新，未命中时只有纪要/恋爱日记表允许插入；未知列、类型/长度/格式/唯一键/权限错误会返回可读错误，请修正后重试。",
            "parameters": {
                "type": "object",
                "properties": {
                    "table": {
                        "type": "string",
                        "description": "记忆表 ID，例如 chronicle、romance_diary。"
                    },
                    "rows": {
                        "type": "array",
                        "items": { "type": "object" },
                        "description": "要写入的行对象数组（非空）；键必须是精确中文列名或 row_id。"
                    }
                },
                "required": ["table", "rows"],
                "additionalProperties": false
            }
        }
    }));
    defs.push(json!({
        "type": "function",
        "function": {
            "name": TOOL_TABLE_DELETE,
            "description": "压缩模式按 row_id 删除记忆表行。压缩模式仅允许删除纪要表、恋爱日记表的旧行/被合并行，以及在场角色表、即时生理反应表中不在场的行；其他表禁止删除。不存在的 row_id 会在结果 not_found 中列明。",
            "parameters": {
                "type": "object",
                "properties": {
                    "table": {
                        "type": "string",
                        "description": "记忆表 ID。"
                    },
                    "row_ids": {
                        "type": "array",
                        "items": { "type": "integer" },
                        "description": "要删除的正整数 row_id 数组（非空）。"
                    }
                },
                "required": ["table", "row_ids"],
                "additionalProperties": false
            }
        }
    }));
    defs
}

pub fn memory_tool_definitions() -> Vec<Value> {
    vec![
        json!({
            "type": "function",
            "function": {
                "name": TOOL_TABLE_LIST,
                "description": "列出内置的 10 张核心记忆表（表 ID、中文名、列、唯一键、默认/当前注入方式、行数与清理后的完整规则）。只读。",
                "parameters": {
                    "type": "object",
                    "properties": {},
                    "additionalProperties": false
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": TOOL_TABLE_DESCRIBE,
                "description": "查看某张记忆表的完整定义：精确中文列名、类型/长度/格式约束、唯一键、默认/当前注入方式、索引列、关键词列与清理后的完整规则。只读。",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "table": {
                            "type": "string",
                            "description": "记忆表 ID，例如 protagonist_info、romance_targets、character_relations。"
                        }
                    },
                    "required": ["table"],
                    "additionalProperties": false
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": TOOL_TABLE_READ,
                "description": "读取记忆表行，默认返回最近更新的 20 行与总行数；可用 query 在任意字段做大小写敏感的包含匹配，limit 默认 20（上限 100）。只读。",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "table": {
                            "type": "string",
                            "description": "记忆表 ID。"
                        },
                        "query": {
                            "type": "string",
                            "description": "可选；在任意字段中做大小写敏感的包含匹配。"
                        },
                        "limit": {
                            "type": "integer",
                            "minimum": 1,
                            "maximum": 100,
                            "description": "返回行数上限，默认 20。"
                        }
                    },
                    "required": ["table"],
                    "additionalProperties": false
                }
            }
        }),
    ]
}

fn args_object<'a>(args: &'a Value, tool: &str) -> Result<&'a Map<String, Value>, String> {
    args.as_object()
        .ok_or_else(|| format!("{tool} 的工具参数必须是 JSON 对象"))
}

fn require_table_arg(obj: &Map<String, Value>) -> Result<&str, String> {
    match obj.get("table") {
        Some(Value::String(text)) if !text.trim().is_empty() => Ok(text.trim()),
        Some(Value::String(_)) | None => Err("缺少 table 参数（需为记忆表 ID）".into()),
        Some(other) => Err(format!(
            "table 参数必须是字符串记忆表 ID，实际为 {}",
            type_name(other)
        )),
    }
}

pub fn execute_memory_read_tool(
    conn: &Connection,
    session_id: i64,
    name: &str,
    args: &Value,
) -> Result<Value, String> {
    let obj = args_object(args, name)?;
    match name {
        TOOL_TABLE_LIST => {
            if let Some((key, _)) = obj.iter().next() {
                return Err(format!("table_list 不接受参数，收到未知参数“{key}”"));
            }
            list_tables_value(conn, session_id)
        }
        TOOL_TABLE_DESCRIBE => {
            let table = require_table_arg(obj)?;
            if let Some((key, _)) = obj.iter().find(|(key, _)| key.as_str() != "table") {
                return Err(format!("table_describe 不支持参数“{key}”"));
            }
            describe_table_value(conn, session_id, table)
        }
        TOOL_TABLE_READ => {
            let table = require_table_arg(obj)?;
            if let Some((key, _)) = obj
                .iter()
                .find(|(key, _)| !matches!(key.as_str(), "table" | "query" | "limit"))
            {
                return Err(format!("table_read 不支持参数“{key}”"));
            }
            let query = match obj.get("query") {
                None | Some(Value::Null) => None,
                Some(Value::String(text)) => Some(text.clone()),
                Some(other) => {
                    return Err(format!(
                        "query 参数必须是字符串，实际为 {}",
                        type_name(other)
                    ))
                }
            };
            let limit = match obj.get("limit") {
                None | Some(Value::Null) => 20usize,
                Some(Value::Number(n)) => {
                    let Some(value) = n.as_i64() else {
                        return Err("limit 必须是整数".into());
                    };
                    value.clamp(1, 100) as usize
                }
                Some(other) => {
                    return Err(format!(
                        "limit 必须是整数，实际为 {}",
                        type_name(other)
                    ))
                }
            };
            let def = table_def(table)?;
            let rows_map = load_rows_map(conn, session_id, def.id)?;
            let total_rows = rows_map.len();
            let mut rows: Vec<StoredRow> = rows_map.into_values().collect();
            if let Some(query) = query.as_deref().filter(|q| !q.is_empty()) {
                rows.retain(|row| {
                    def.columns.iter().any(|col| {
                        row.data
                            .get(col.name)
                            .map(|value| format_field(Some(value)).contains(query))
                            .unwrap_or(false)
                    })
                });
            }
            let matched_rows = rows.len();
            rows.sort_by(|a, b| {
                b.updated_at
                    .cmp(&a.updated_at)
                    .then_with(|| b.row_id.cmp(&a.row_id))
            });
            rows.truncate(limit);
            Ok(json!({
                "ok": true,
                "table": def.id,
                "table_name": def.name,
                "total_rows": total_rows,
                "matched_rows": matched_rows,
                "returned": rows.len(),
                "limit": limit,
                "query": query,
                "rows": rows.iter().map(StoredRow::to_json).collect::<Vec<_>>(),
            }))
        }
        other => Err(format!("未知工具：{other}")),
    }
}

/// 执行记忆模型写工具；`mode` 由管线内部传入，不能由模型参数决定。
pub fn execute_memory_write_tool(
    conn: &Connection,
    session_id: i64,
    name: &str,
    args: &Value,
    mode: MemoryWriteMode,
) -> Result<Value, String> {
    let obj = args_object(args, name)?;
    match name {
        TOOL_TABLE_UPSERT => {
            if let Some((key, _)) = obj
                .iter()
                .find(|(key, _)| !matches!(key.as_str(), "table" | "rows"))
            {
                return Err(format!("table_upsert 不支持参数“{key}”"));
            }
            let table = require_table_arg(obj)?;
            let rows = match obj.get("rows") {
                Some(Value::Array(items)) => items,
                Some(Value::Null) | None => {
                    return Err("缺少 rows 参数（需为行对象数组）".into())
                }
                Some(other) => {
                    return Err(format!(
                        "rows 参数必须是数组，实际为 {}",
                        type_name(other)
                    ))
                }
            };
            if rows.is_empty() {
                return Err("rows 必须是非空数组".into());
            }
            upsert_rows(conn, session_id, table, rows, mode)
        }
        TOOL_TABLE_DELETE => {
            if let Some((key, _)) = obj
                .iter()
                .find(|(key, _)| !matches!(key.as_str(), "table" | "row_ids"))
            {
                return Err(format!("table_delete 不支持参数“{key}”"));
            }
            let table = require_table_arg(obj)?;
            let items = match obj.get("row_ids") {
                Some(Value::Array(items)) => items,
                Some(Value::Null) | None => {
                    return Err("缺少 row_ids 参数（需为正整数数组）".into())
                }
                Some(other) => {
                    return Err(format!(
                        "row_ids 参数必须是整数数组，实际为 {}",
                        type_name(other)
                    ))
                }
            };
            if items.is_empty() {
                return Err("row_ids 必须是非空数组".into());
            }
            let mut row_ids = Vec::with_capacity(items.len());
            for item in items {
                let Some(id) = item
                    .as_number()
                    .filter(|_| item.is_i64())
                    .and_then(|_| item.as_i64())
                else {
                    return Err(format!("row_ids 只能包含整数，实际为 {item}"));
                };
                row_ids.push(id);
            }
            delete_rows(conn, session_id, table, &row_ids, mode)
        }
        other => Err(format!(
            "未知记忆模型工具：{other}；可用工具：table_list、table_describe、table_read、table_upsert、table_delete"
        )),
    }
}

// ---------------------------------------------------------------------------
// 固定提示词
// ---------------------------------------------------------------------------

/// 记忆模型固定规则：不由用户 Skill 编辑，普通整理只允许按权限矩阵改写。
pub const MEMORY_MODEL_FIXED_RULES: &str = "你是独立记忆整理模型，只负责按 10 张核心记忆表的规则增量整理本会话的记忆表。
1. 只能通过 table_list、table_describe、table_read、table_upsert、table_delete 工具读写记忆表；不要向用户输出对话回复。
2. 先依据【记忆表规则】与【当前记忆表快照】判断需要更新哪些表，再用 table_read 查询快照未包含的已有行。
3. 使用 table_upsert 按 row_id 或唯一键匹配更新，不存在则插入；更新只需提供变化列（部分合并），插入由存储层分配 row_id（主角信息表固定 row_id=1）。
4. 普通整理模式下，恋爱日记表与纪要表禁止更新已有行，只能插入新行（纪要表编码索引为 AMxxxx 且不得重复）。
5. 普通整理模式下，table_delete 只允许删除在场角色表与即时生理反应表的行；其他表禁止 AI 删除。
6. 遇到未知列、类型/长度/格式/唯一键/权限错误时，按错误文本修正参数后重试，不要放弃整个任务。
7. 一次整理最多 20 轮工具调用；完成后用简短中文总结本次新增、更新、删除了哪些行。
8. 所有字段只写纯文本，禁止 HTML 标签（如 <span>）、Markdown 标记或 CSS 类名；需要强调时用普通文字。";

// ---------------------------------------------------------------------------
// 测试
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn map_of(pairs: &[(&str, Value)]) -> Map<String, Value> {
        let mut map = Map::new();
        for (key, value) in pairs {
            map.insert((*key).to_string(), value.clone());
        }
        map
    }

    fn sample_row(_def: &MemoryTableDef, row_id: i64, pairs: &[(&str, Value)]) -> StoredRow {
        StoredRow::new(row_id, 1, map_of(pairs))
    }

    #[test]
    fn memory_values_strip_html_tags() {
        assert_eq!(
            strip_html_tags("<span class=\"emphasis\">谁要听他的感想啊。</span>可手指没停"),
            "谁要听他的感想啊。可手指没停"
        );
        assert_eq!(strip_html_tags("1 < 2 且 3 > 2"), "1 < 2 且 3 > 2");
    }

    #[test]
    fn documented_length_limits_match_column_constraints() {
        let cases = [
            ("romance_targets", "一句话介绍", 30),
            ("romance_targets", "过往经历", 1000),
            ("important_characters", "一句话介绍", 30),
            ("important_characters", "过往经历", 1000),
            ("chronicle", "概览", 40),
            ("chronicle", "纪要", 600),
        ];
        for (table_id, column, expected) in cases {
            let def = table_def(table_id).unwrap();
            let col = def.column(column).unwrap();
            assert_eq!(
                col.max_len,
                Some(expected),
                "{table_id}.{column} max_len should match documented rule"
            );
        }
    }

    #[test]
    fn core_tables_are_fixed_ordered_and_cleaned() {
        let defs = tables();
        assert_eq!(defs.len(), 10);
        let ids: Vec<&str> = defs.iter().map(|def| def.id).collect();
        assert_eq!(
            ids,
            vec![
                "global_data",
                "protagonist_info",
                "romance_targets",
                "important_characters",
                "character_relations",
                "present_characters",
                "instant_physiology",
                "nsfw_info",
                "romance_diary",
                "chronicle"
            ]
        );
        let names: Vec<&str> = defs.iter().map(|def| def.name).collect();
        assert_eq!(
            names,
            vec![
                "全局数据表",
                "主角信息表",
                "恋爱对象表",
                "重要角色表",
                "人物关系表",
                "在场角色表",
                "即时生理反应表",
                "NSFW信息表",
                "恋爱日记表",
                "纪要表"
            ]
        );
        let rules_all = memory_rules_prompt();
        // 文风/格式示例保留。
        assert!(rules_all.contains("好像不讨厌待在一起，但也说不好是习惯还是别的"));
        assert!(rules_all.contains("这段话是否可以被摄像头原样拍下来"));
        assert!(rules_all.contains("定制款银白色亮片吊带背心"));
        assert!(rules_all.contains("只写纯文本"));
        assert!(rules_all.contains("性行为事实清单"));
        assert!(rules_all.contains("肤色、发型、发色、瞳色"));
        // 不含 SQL 示例或 TavernDB 运行字段。
        let lower = rules_all.to_lowercase();
        for forbidden in [
            "sql示例",
            "select ",
            "insert ",
            "update ",
            "delete ",
            "create table",
            "exportconfig",
            "updateconfig",
            "row_id integer primary key",
            "ddl",
            "taverndb",
        ] {
            assert!(
                !lower.contains(forbidden),
                "rules must not contain forbidden marker {forbidden:?}"
            );
        }
        for def in defs {
            let rules = def.rules.to_lowercase();
            for forbidden in ["select ", "insert ", "update ", "delete ", "sql"] {
                assert!(
                    !rules.contains(forbidden),
                    "{} rules contain {forbidden:?}",
                    def.id
                );
            }
            assert!(!def.rules.contains("exportConfig"));
            assert!(!def.rules.contains("updateConfig"));
            assert!(!def.rules.contains("SQL示例"));
        }
    }

    #[test]
    fn default_injection_mapping_and_columns_match_spec() {
        let expected = [
            ("protagonist_info", InjectionMode::Full, vec!["姓名", "近况"], vec!["姓名"]),
            (
                "romance_targets",
                InjectionMode::IndexKeyword,
                vec!["姓名", "一句话介绍", "对主角态度"],
                vec!["姓名"],
            ),
            (
                "important_characters",
                InjectionMode::IndexKeyword,
                vec!["姓名", "一句话介绍"],
                vec!["姓名"],
            ),
            (
                "character_relations",
                InjectionMode::IndexKeyword,
                vec![],
                vec!["人物A", "人物B"],
            ),
            (
                "present_characters",
                InjectionMode::Full,
                vec!["姓名", "当前状态", "情绪"],
                vec!["姓名"],
            ),
            (
                "instant_physiology",
                InjectionMode::Full,
                vec!["姓名"],
                vec!["姓名"],
            ),
            ("nsfw_info", InjectionMode::IndexKeyword, vec![], vec!["姓名"]),
            (
                "romance_diary",
                InjectionMode::IndexKeyword,
                vec!["写作角色", "事件类型"],
                vec!["写作角色"],
            ),
            (
                "chronicle",
                InjectionMode::IndexKeyword,
                vec!["编码索引", "时间跨度", "概览"],
                vec!["编码索引"],
            ),
            (
                "global_data",
                InjectionMode::Full,
                vec!["当前详细地点", "当前时间"],
                vec!["当前详细地点"],
            ),
        ];
        for (id, mode, index, keywords) in expected {
            let def = table_def(id).unwrap();
            assert_eq!(def.default_injection, mode, "{id}");
            assert_eq!(def.index_columns, index, "{id}");
            assert_eq!(def.keyword_columns, keywords, "{id}");
        }
        // 列名精确中文，不含英文别名或模板 exportConfig 中的伪列。
        for def in tables() {
            for col in &def.columns {
                assert!(!col.name.is_ascii(), "{} has non-Chinese column {}", def.id, col.name);
                assert!(col.name != "与主角关系阶段");
                assert!(col.name != "对主角好感度");
            }
        }
    }

    #[test]
    fn validation_rejects_unknown_column_type_length_and_formats() {
        // 未知列与英文别名。
        let target = table_def("romance_targets").unwrap();
        let err = parse_row_input(
            target,
            &json!({"姓名": "Aria", "name": "Aria"}),
        )
        .unwrap_err();
        assert!(err.contains("未知列") && err.contains("name") && err.contains("可用列"), "{err}");
        // 类型严格 int。
        let nsfw = table_def("nsfw_info").unwrap();
        for bad in [json!("3"), json!(3.5), json!(true)] {
            let mut raw = valid_nsfw_fields();
            raw.insert("调教值".into(), bad);
            let err = parse_row_input(nsfw, &Value::Object(raw)).unwrap_err();
            assert!(err.contains("调教值") && err.contains("类型错误"), "{err}");
        }
        // 范围 0..1000。
        let mut raw = valid_nsfw_fields();
        raw.insert("调教值".into(), json!(1001));
        let err = parse_row_input(nsfw, &Value::Object(raw)).unwrap_err();
        assert!(err.contains("调教值") && err.contains("1000"), "{err}");
        let mut raw = valid_nsfw_fields();
        raw.insert("性爱次数".into(), json!(-1));
        let err = parse_row_input(nsfw, &Value::Object(raw)).unwrap_err();
        assert!(err.contains("性爱次数"), "{err}");
        // 长度按 Unicode 字符计数并先 trim。
        let protagonist = table_def("protagonist_info").unwrap();
        let mut raw = valid_protagonist_fields();
        raw.insert("外貌特征".into(), json!("字".repeat(61)));
        let err = parse_row_input(protagonist, &Value::Object(raw)).unwrap_err();
        assert!(err.contains("外貌特征") && err.contains("上限 60 字") && err.contains("61"), "{err}");
        let mut raw = valid_protagonist_fields();
        raw.insert("外貌特征".into(), json!(format!("  {}  ", "字".repeat(60))));
        assert!(parse_row_input(protagonist, &Value::Object(raw)).is_ok());
        // 生日格式与合法日历日期。
        for bad in ["2006-02-30", "2006-13-01", "06-05-01", "2006/05/01"] {
            let mut raw = valid_protagonist_fields();
            raw.insert("生日".into(), json!(bad));
            let err = parse_row_input(protagonist, &Value::Object(raw)).unwrap_err();
            assert!(err.contains("生日") && err.contains("YYYY-MM-DD"), "{err}");
        }
        let mut raw = valid_protagonist_fields();
        raw.insert("生日".into(), json!("2004-02-29"));
        assert!(parse_row_input(protagonist, &Value::Object(raw)).is_ok());
        // 对主角态度固定两段格式。
        let mut raw = valid_romance_fields();
        raw.insert("对主角态度".into(), json!("恋人，态度很好"));
        let err = parse_row_input(target, &Value::Object(raw)).unwrap_err();
        assert!(err.contains("对主角态度"), "{err}");
        let mut raw = valid_romance_fields();
        raw.insert("对主角态度".into(), json!("关系：恋人；态度：很好；多余"));
        assert!(parse_row_input(target, &Value::Object(raw)).is_err());
        let mut raw = valid_romance_fields();
        raw.insert(
            "对主角态度".into(),
            json!("关系：恋人；态度：好像不讨厌待在一起，但也说不好是习惯还是别的。"),
        );
        assert!(parse_row_input(target, &Value::Object(raw)).is_ok());
        // 情绪枚举。
        let present = table_def("present_characters").unwrap();
        let mut raw = valid_present_fields();
        raw.insert("情绪".into(), json!("很生气"));
        let err = parse_row_input(present, &Value::Object(raw)).unwrap_err();
        assert!(err.contains("情绪") && err.contains("开心"), "{err}");
        // 日记事件类型、时间、特殊标记白名单与可见字数。
        let diary = table_def("romance_diary").unwrap();
        let mut raw = valid_diary_fields();
        raw.insert("事件类型".into(), json!("随便写"));
        let err = parse_row_input(diary, &Value::Object(raw)).unwrap_err();
        assert!(err.contains("事件类型") && err.contains("初次相遇"), "{err}");
        let mut raw = valid_diary_fields();
        raw.insert("发生时间".into(), json!("2024/04/01 12:30"));
        let err = parse_row_input(diary, &Value::Object(raw)).unwrap_err();
        assert!(err.contains("发生时间") && err.contains("YYYY-MM-DD HH:MM"), "{err}");
        let mut raw = valid_diary_fields();
        raw.insert("日记内容".into(), json!("<script>alert(1)</script>"));
        let err = parse_row_input(diary, &Value::Object(raw)).unwrap_err();
        assert!(err.contains("日记内容") && err.contains("标签"), "{err}");
        let mut raw = valid_diary_fields();
        raw.insert(
            "日记内容".into(),
            json!("<span class=\"unknown\">内容</span>"),
        );
        let err = parse_row_input(diary, &Value::Object(raw)).unwrap_err();
        assert!(err.contains("不支持的特殊标记"), "{err}");
        let mut raw = valid_diary_fields();
        raw.insert("日记内容".into(), json!("普通内容<span class=\"censored\">单</span>"));
        let err = parse_row_input(diary, &Value::Object(raw)).unwrap_err();
        assert!(err.contains("censored") && err.contains("2-5"), "{err}");
        let mut raw = valid_diary_fields();
        raw.insert("日记内容".into(), json!("前<span class=\"highlight\">重点</span>后"));
        assert!(parse_row_input(diary, &Value::Object(raw)).is_ok());
        let mut raw = valid_diary_fields();
        raw.insert("日记内容".into(), json!("字".repeat(401)));
        let err = parse_row_input(diary, &Value::Object(raw)).unwrap_err();
        assert!(err.contains("可见上限 400"), "{err}");
        // 纪要编码索引与时间跨度。
        let chronicle = table_def("chronicle").unwrap();
        for bad in ["AM1", "am0001", "AM0000", "AB0001"] {
            let mut raw = valid_chronicle_fields();
            raw.insert("编码索引".into(), json!(bad));
            let err = parse_row_input(chronicle, &Value::Object(raw)).unwrap_err();
            assert!(err.contains("编码索引") && err.contains("AM"), "{err}");
        }
        let mut raw = valid_chronicle_fields();
        raw.insert("编码索引".into(), json!("AM0001"));
        assert!(parse_row_input(chronicle, &Value::Object(raw)).is_ok());
        let mut raw = valid_chronicle_fields();
        raw.insert("时间跨度".into(), json!("2026-02-04 08:00 - 2026-02-04 08:30"));
        let err = parse_row_input(chronicle, &Value::Object(raw)).unwrap_err();
        assert!(err.contains("时间跨度"), "{err}");
        let mut raw = valid_chronicle_fields();
        raw.insert("时间跨度".into(), json!("2026-02-04 08:00 ~ 2026-02-04 08:30"));
        assert!(parse_row_input(chronicle, &Value::Object(raw)).is_ok());
        // 唯一键列不能为空。
        let mut raw = valid_romance_fields();
        raw.insert("姓名".into(), json!("   "));
        let err = parse_row_input(target, &Value::Object(raw)).unwrap_err();
        assert!(err.contains("姓名") && err.contains("不能为空"), "{err}");
    }

    fn valid_protagonist_fields() -> Map<String, Value> {
        map_of(&[
            ("姓名", json!("林夏")),
            ("性别", json!("女")),
            ("生日", json!("2004-05-01")),
            ("外貌特征", json!("黑长直发，红色眼眸，校服外套")),
            ("身份背景", json!("学生，擅长射箭")),
            ("近况", json!("一切如常")),
            ("瑟瑟能量", json!(0)),
        ])
    }

    fn valid_romance_fields() -> Map<String, Value> {
        map_of(&[
            ("姓名", json!("Aria")),
            ("性别", json!("女")),
            ("生日", json!("2006-08-12")),
            ("一句话介绍", json!("转校生")),
            ("外貌特征", json!("冷白肤色，黑色长直发，灰蓝色眼眸，五官清冷")),
            ("身份", json!("学生")),
            ("语言风格和口癖", json!("说话轻柔")),
            ("对主角态度", json!("关系：恋人；态度：好像不讨厌待在一起，但也说不好是习惯还是别的。")),
            ("过往经历", json!("刚刚转学过来")),
            ("最近亲密互动", json!("无")),
        ])
    }

    fn valid_present_fields() -> Map<String, Value> {
        map_of(&[
            ("姓名", json!("Aria")),
            ("当前状态", json!("靠在窗边看书")),
            ("内心想法", json!("有点在意他")),
            ("下一步打算", json!("等他先开口")),
            ("当前穿搭", json!("校服搭配针织开衫")),
            ("上装", json!("奶白色薄针织开衫，布料柔软贴肤")),
            ("下装", json!("深蓝色百褶裙，裙摆随动作轻晃")),
            ("内衣/内裤", json!("浅色棉质内衣与配套内裤")),
            ("袜子", json!("白色及膝袜")),
            ("鞋子", json!("棕色乐福鞋")),
            ("饰品", json!("红色发绳")),
            ("情绪", json!("害羞")),
        ])
    }

    fn valid_nsfw_fields() -> Map<String, Value> {
        map_of(&[
            ("姓名", json!("Aria")),
            ("身高/体重", json!("162cm / 48kg,纤细轻盈")),
            ("三围/罩杯", json!("B82(B杯)-W58-H84,腰线明显")),
            ("身材与特异性征", json!("纤细匀称")),
            ("性爱接受度和XP倾向", json!("被动接受，易被温柔引导")),
            ("性经验程度", json!("缺乏经验")),
            ("下体状态", json!("分泌基线正常")),
            ("后庭状态", json!("未开发")),
            ("泌乳/体液状态", json!("正常")),
            ("床上淫语风格", json!("声音轻，容易脸红")),
            ("羞耻点/心理防线", json!("被直视时容易崩溃")),
            ("调教值", json!(0)),
            ("性爱次数", json!(0)),
            ("最近性行为", json!("无")),
            ("对主角的称呼", json!("学长")),
        ])
    }

    fn valid_diary_fields() -> Map<String, Value> {
        map_of(&[
            ("写作角色", json!("Aria")),
            ("关联角色", json!("主角")),
            ("日记内容", json!("今天在食堂拼桌，他帮我插了吸管。")),
            ("发生时间", json!("2024-04-01 12:30")),
            ("事件类型", json!("初次相遇")),
        ])
    }

    fn valid_chronicle_fields() -> Map<String, Value> {
        map_of(&[
            ("编码索引", json!("AM0001")),
            ("时间跨度", json!("2026-02-04 08:00 ~ 2026-02-04 08:30")),
            ("概览", json!("白瑾在食堂与主角初次交谈")),
            ("纪要", json!("白瑾在食堂与主角拼桌，双方简单交谈。")),
            ("重要对话", json!("Aria：你也在这里吃饭啊。")),
        ])
    }

    #[test]
    fn injection_selection_respects_modes_index_keywords_and_both_relation_fields() {
        let target = table_def("romance_targets").unwrap();
        let row1 = sample_row(
            target,
            1,
            &[
                ("姓名", json!("测试角色甲")),
                ("一句话介绍", json!("转校生")),
                ("外貌特征", json!("冷白肤色")),
            ],
        );
        let row2 = sample_row(
            target,
            2,
            &[
                ("姓名", json!("测试角色乙")),
                ("一句话介绍", json!("交换生")),
                ("外貌特征", json!("黑色短发")),
            ],
        );
        let rows = vec![row1, row2];
        // 默认索引+关键词：索引始终注入，关键词命中行注入整行。
        let selection = select_injection(
            target,
            &rows,
            InjectionMode::IndexKeyword,
            "测试角色甲走过来",
        );
        assert_eq!(
            selection,
            InjectionSelection::IndexAndKeyword {
                index_row_ids: vec![1, 2],
                keyword_row_ids: vec![1],
            }
        );
        let text = injection_text_for_table(target, &rows, InjectionMode::IndexKeyword, "测试角色甲走过来");
        assert!(text.contains("· 索引"), "{text}");
        assert!(text.contains("姓名=测试角色甲") && text.contains("姓名=测试角色乙"), "{text}");
        // 未命中行的非索引字段只应出现于索引（索引不含外貌特征），命中行整行注入。
        assert!(text.contains("· 关键词命中行"), "{text}");
        assert!(text.contains("冷白肤色"), "{text}");
        assert!(!text.contains("黑色短发"), "{text}");
        // 无任何命中时索引仍注入，不注入整行。
        let text = injection_text_for_table(target, &rows, InjectionMode::IndexKeyword, "无关内容");
        assert!(text.contains("· 索引"), "{text}");
        assert!(!text.contains("· 关键词命中行"), "{text}");
        assert!(!text.contains("冷白肤色"), "{text}");
        // 整表注入全部列。
        let text = injection_text_for_table(target, &rows, InjectionMode::Full, "");
        assert!(text.contains("· 整表") && text.contains("测试角色乙") && text.contains("黑色短发"));
        // 仅工具读取不注入。
        assert_eq!(
            injection_text_for_table(target, &rows, InjectionMode::ToolOnly, "测试角色甲"),
            ""
        );

        // 人物关系同时匹配人物A与人物B，且无索引块。
        let relations = table_def("character_relations").unwrap();
        let rel = sample_row(
            relations,
            1,
            &[
                ("人物A", json!("测试角色甲")),
                ("人物B", json!("校长")),
                ("关系类型", json!("师徒")),
                ("相互看法", json!("测试角色甲敬佩校长；校长视她为可造之才")),
            ],
        );
        let rel_rows = vec![rel];
        for context in ["测试角色甲今天来上课", "校长在走廊出现"] {
            let text = injection_text_for_table(
                relations,
                &rel_rows,
                InjectionMode::IndexKeyword,
                context,
            );
            assert!(text.contains("· 关键词命中行"), "{context}: {text}");
            assert!(text.contains("相互看法"), "{text}");
            assert!(!text.contains("· 索引"), "{text}");
        }
        assert_eq!(
            injection_text_for_table(relations, &rel_rows, InjectionMode::IndexKeyword, "无关"),
            ""
        );

        // NSFW 表关键词为姓名，无索引。
        let nsfw = table_def("nsfw_info").unwrap();
        let nsfw_row = sample_row(nsfw, 1, &[("姓名", json!("测试角色甲"))]);
        let nsfw_rows = vec![nsfw_row];
        let text = injection_text_for_table(nsfw, &nsfw_rows, InjectionMode::IndexKeyword, "测试角色甲笑了");
        assert!(text.contains("· 关键词命中行") && !text.contains("· 索引"), "{text}");
        assert_eq!(
            injection_text_for_table(nsfw, &nsfw_rows, InjectionMode::IndexKeyword, "别人"),
            ""
        );
    }
}
