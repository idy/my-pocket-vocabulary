//! My Pocket Vocabulary's text in English and Simplified Chinese, chosen from `GIZLET_LANG`.

use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    En,
    Zh,
}

static LANG: OnceLock<Lang> = OnceLock::new();

pub fn lang_from(value: Option<&str>) -> Lang {
    match value {
        Some(v) if v.to_ascii_lowercase().starts_with("zh") => Lang::Zh,
        Some(v) if !v.is_empty() => Lang::En,
        _ => {
            let system = std::env::var("LANG").unwrap_or_default();
            if system.to_ascii_lowercase().starts_with("zh") {
                Lang::Zh
            } else {
                Lang::En
            }
        }
    }
}

pub fn lang() -> Lang {
    *LANG.get_or_init(|| lang_from(std::env::var("GIZLET_LANG").ok().as_deref()))
}

/// Key, English, Chinese.
pub const TEXTS: &[(&str, &str, &str)] = &[
    ("app", "My Pocket Vocabulary", "我的口袋单词本"),
    ("enter", "Open", "进入"),
    ("open", "Open", "打开"),
    ("choose", "Choose", "选择"),
    ("back", "Back", "返回"),
    ("quit", "Quit", "退出"),
    ("ok", "OK", "确定"),
    ("page", "Page", "翻页"),
    ("continue", "Continue", "继续"),
    ("mastered_total", "{} mastered", "记牢 {} 个"),
    ("mastered_of", "Mastered {} / {}", "记牢 {} / {}"),
    ("n_textbooks", "{} textbooks", "{} 套教材"),
    ("n_books", "{} books", "{} 册"),
    ("n_units", "{} units", "{} 个单元"),
    ("n_lessons", "{} lessons", "{} 课"),
    ("n_words", "{} words", "{} 个词"),
    ("n_chars", "{} characters", "{} 个字"),
    ("syncing", "Getting the textbooks…", "正在获取教材目录…"),
    ("not_synced", "Connect to the internet to get the textbooks", "连上网络，获取教材目录"),
    ("try_again", "Try again", "再试一次"),
    ("no_textbooks", "No textbooks yet", "还没有教材"),
    ("download_book", "Download the whole book", "下载整册"),
    ("downloading", "Downloading…", "正在下载…"),
    ("downloading_units", "Downloading {} units…", "正在下载 {} 个单元…"),
    ("downloading_lessons", "Downloading {} lessons…", "正在下载 {} 课…"),
    ("waiting", "Waiting", "等待中"),
    ("download", "Download", "下载"),
    ("learn_unit", "Learn this unit", "学这个单元"),
    ("now", "Now", "在学"),
    ("downloaded_mark", "Downloaded", "已下载"),
    ("updating", "Updating", "更新中"),
    ("start_mode", "Start", "开始"),
    ("listen", "Listen", "熏听"),
    ("learn", "Learn", "学习"),
    ("practice", "Practice", "练习"),
    ("seen_of", "Seen {} / {}", "看过 {} / {}"),
    ("not_seen", "Not seen yet", "还没看过"),
    ("new_left", "{} new left", "还有 {} 个新词"),
    ("no_new_left", "All new words spelled", "新词都拼对过"),
    ("unit_done", "Done", "练完了"),
    ("unit_done_next", "Done · R next unit", "练完了 · R 下一单元"),
    // Word levels
    ("lv_new", "New", "新词"),
    ("lv_learning", "Learning", "在记"),
    ("lv_mistake", "Mistakes", "错题"),
    ("lv_mastered", "Mastered", "记牢"),
    ("prev_unit", "Previous", "上一单元"),
    ("next_unit", "Next", "下一单元"),
    ("pick_textbook", "Textbooks", "选教材"),
    ("unit_missing", "This unit is not downloaded yet", "这个单元还没下载"),
    ("pause", "Pause", "暂停"),
    ("play", "Play", "播放"),
    ("other_word", "Word", "换词"),
    ("hear_again", "Hear again", "再听"),
    ("settings", "Settings", "设置"),
    ("listen_settings", "Listen settings", "熏听设置"),
    ("reps", "Rounds per word", "每词轮数"),
    ("read_example", "Read the example", "读例句"),
    ("yes_read", "Read", "读"),
    ("no_read", "Skip", "不读"),
    ("timer", "Stop after", "定时关闭"),
    ("timer_off", "Off", "关"),
    ("timer_n", "{} min", "{} 分钟"),
    ("adjust", "Change", "调整"),
    ("unlock_hint", "Hold A to unlock", "按住 A 解锁"),
    ("locked", "The screen is off and the words go on", "屏幕已关，声音继续播放"),
    ("timer_done", "Time is up", "定时到了"),
    ("no_power", "The screen cannot be turned off here", "这台掌机关不了屏幕，屏幕会一直亮着"),
    ("read_word", "Word", "读单词"),
    ("read_sentence", "Example", "读例句"),
    ("learn_done", "All seen!", "学完了！"),
    ("all_seen", "You have seen all {} words", "{} 个词都看过了"),
    ("go_practice", "Practice", "去练习"),
    ("see_again", "See again", "再看一遍"),
    ("press", "Press", "按下"),
    ("move", "Move", "移动"),
    ("hint", "Hint", "提示"),
    ("result_3", "Brilliant!", "太棒了！"),
    ("result_2", "Well done!", "不错哦！"),
    ("result_1", "Keep practising!", "再练练！"),
    ("first_right", "Right the first time: {} / {}", "一次拼对 {} / {}"),
    ("to_practise", "Practise these again", "要多练的"),
    ("to_review_today", "{} added to Review today", "这 {} 个已排进今日复习"),
    ("practise_again", "Again", "再练一次"),
    ("nothing_to_practise", "This unit has nothing to spell", "这个单元没有可以拼的词"),
    ("offline", "No connection", "连不上网络"),
    ("no_space", "The card needs {} MB more", "存储卡空间不够，还差 {} MB"),
    ("broken", "A download went wrong; try again", "下载出错了，请再试一次"),
    ("volume", "Volume", "音量"),
    ("no_player", "Recordings need GStreamer", "播放发音需要 GStreamer"),
    // Phonics & Learn
    ("phonics_toggle", "Phonics", "拼读"),
    ("phonics_whole", "Whole word (A for phonics)", "整词模式（按 A 开启自然拼读）"),
    ("learn_phonics", "Learn · Phonics", "学习 · 自然拼读"),
    ("learn_mistakes", "Mistakes · Cards", "错题 · 卡片"),
    ("learn_phonics_sub", "Phonics", "自然拼读"),
    // Start tiles
    ("review_today", "Review today", "今日复习"),
    ("n_due", "{} due", "{} 个词到期"),
    ("by_boxes", "Mistakes first", "错题优先"),
    ("review_done", "Done", "复习完了"),
    ("n_tomorrow", "{} tomorrow", "明天 {} 个"),
    ("mistakes_book", "Mistakes", "错题本"),
    ("n_to_fix", "{} to fix", "{} 个待攻克"),
    ("mistakes_clear", "All clear", "清空了"),
    ("cards_or_print", "Cards · Print", "拼读卡 · 打印"),
    ("print_sheet", "Print", "打印默写单"),
    ("switch_unit", "Unit", "换单元"),
    // Review & Mistakes
    ("review_title", "Review today", "今日复习"),
    ("mistakes_title", "Mistakes", "错题本"),
    ("all_books", "All books", "全部教材"),
    ("miss_count", "×{}", "错 {} 次"),
    ("clear_two", "Right today and on a later day to clear", "今天拼对 1 次、隔天再对 1 次就移出"),
    ("clear_one", "Right at the next review to clear", "下次复习拼对就移出"),
    ("spell_in_review", "Spell them in Review today", "错词在「今日复习」里拼"),
    ("back_to_mistakes", "Mistakes", "回错题本"),
    ("back_home", "Home", "返回首页"),
    ("phonics_cards", "Phonics", "拼读卡"),
    ("word_cards", "Cards", "生字卡"),
    ("print_mistakes", "Print", "打印错题单"),
    ("browse", "Browse", "浏览"),
    ("scope", "Scope", "切换范围"),
    ("no_due", "All done for today!", "今天复习完了！"),
    ("no_mistakes", "No mistakes left! Great job!", "错题本已清空！太棒了！"),
    ("box_n", "Box {} / 5", "记忆盒 {} / 5"),
    ("cleared_count", "Cleared {} mistake(s)", "移出错题本 {} 个"),
    ("review_again", "Review again", "再复习一轮"),
    // Print worksheet modal
    ("print_unit_title", "Print worksheet · Unit", "打印默写单 · 普通打印"),
    ("print_mistakes_title", "Print worksheet · Mistakes", "打印默写单 · 错题本打印"),
    ("print_source", "Source", "来源"),
    ("print_template", "Template", "模板"),
    ("print_order", "Order", "顺序"),
    ("print_key", "Answer key", "核对条"),
    ("print_paper", "Paper", "纸张"),
    ("print_badge", "Miss badge", "错次角标"),
    ("src_unit_all", "All {} words", "本单元全部 {} 词"),
    ("src_unit_mistakes", "Unit mistakes ({})", "本单元易错词（{} 词）"),
    ("src_zh_dictation", "Dictation ({})", "仅会写字（{} 个）"),
    ("src_zh_all", "All characters ({})", "本课全部生字（{} 个）"),
    ("src_mistakes_all", "All {} mistakes", "错题本全部 {} 词"),
    ("src_mistakes_2plus", "Missed 2+ ({})", "仅错 ≥ 2 次（{} 词）"),
    ("tpl_en_dictation", "Picture dictation (no CN)", "看图默写（无中文）"),
    ("tpl_en_trace", "Phonics tracing (no CN)", "描红拼读（无中文）"),
    ("tpl_zh_dictation", "Picture grid", "看图田字格"),
    ("tpl_zh_trace", "Tracing grid", "描红田字格"),
    ("order_shuffle", "Shuffled", "乱序"),
    ("order_unit", "Unit order", "按单元顺序"),
    ("order_lapses", "Most missed first", "按错次从高到低"),
    ("key_on", "Footer tear-off key", "页脚附答案"),
    ("key_off", "No answer key", "不附答案"),
    ("badge_on", "Show miss count", "显示错次"),
    ("badge_off", "Hide miss count", "隐藏错次"),
    ("paper_a4", "Portrait A4 (210×297)", "竖版 A4（210×297）"),
    ("printer_checking", "Checking printers…", "正在检测打印机…"),
    ("printer_ready", "{} ready", "{} 就绪"),
    ("printer_busy", "{} printing", "{} 打印中"),
    ("printer_offline", "{} offline", "{} 离线"),
    ("printer_out_of_paper", "{} out of paper", "{} 缺纸"),
    ("printer_jam", "{} paper jam", "{} 卡纸"),
    ("printer_door_open", "{} cover open", "{} 盖板打开"),
    ("printer_out_of_ink", "{} out of ink", "{} 缺墨"),
    ("printer_stopped", "{} paused: {}", "{} 已暂停：{}"),
    ("printer_none", "No printer", "未添加打印机"),
    (
        "printer_none_hint",
        "Add a printer in Settings → Printers, or press A to save PDF",
        "未添加打印机，请在系统设置 → 打印机中添加；按 A 可保存 PDF",
    ),
    ("printer_desktop", "Save as PDF", "导出 PDF"),
    (
        "printer_desktop_hint",
        "Press A to save a Portrait A4 PDF into worksheets/ for printing",
        "按 A 生成竖版 A4 默写单 PDF 到 worksheets/，可直接打印",
    ),
    ("print_cta", "Press A to print (A4 · {} p.)", "按 A 开始打印（竖版 A4 · {} 页）"),
    ("print_save_cta", "Press A to save PDF (A4 · {} p.)", "按 A 保存 PDF（竖版 A4 · {} 页）"),
    ("print_submitting", "Submitting print job…", "正在发送打印任务…"),
    ("print_pending", "Waiting for printer…", "等待打印机响应…"),
    ("print_printing", "Printing…", "正在打印…"),
    ("print_printing_pages", "Printing page {} / {}…", "正在打印第 {} / {} 页…"),
    ("print_done", "Printed! Copy saved in worksheets/", "打印完成！已同步保存至 worksheets/"),
    ("print_saved", "Saved PDF: {}", "已保存 PDF：{}"),
    ("print_canceling", "Canceling print job…", "正在取消打印…"),
    ("print_canceled", "Print job canceled", "已取消打印"),
    ("print_failed", "Print failed: {}", "打印失败：{}"),
    ("print_action", "Print", "打印"),
    ("save_pdf", "Save PDF", "保存 PDF"),
    ("cancel_print", "Cancel", "取消打印"),
    ("options", "Option", "选项"),
    ("switch", "Switch", "切换"),
    ("nothing_to_print", "No words selected to print", "没有可打印的词"),
];

/// The text for `key` in the current language; the key itself when unknown.
pub fn t(key: &'static str) -> &'static str {
    text(lang(), key)
}

pub fn text(lang: Lang, key: &'static str) -> &'static str {
    match TEXTS.iter().find(|(k, ..)| *k == key) {
        Some((_, en, zh)) => match lang {
            Lang::En => en,
            Lang::Zh => zh,
        },
        None => key,
    }
}

/// Every fixed text in both languages, so the fonts hold their characters
/// from the start.
pub fn all() -> String {
    TEXTS.iter().map(|(_, en, zh)| format!("{en}{zh}")).collect()
}

/// The text for `key` with its `{}` filled from `args` in turn, or `{0}`,
/// `{1}` by place.
pub fn fill(key: &'static str, args: &[&dyn std::fmt::Display]) -> String {
    fill_in(t(key), args)
}

pub fn fill_in(pattern: &str, args: &[&dyn std::fmt::Display]) -> String {
    let mut out = String::new();
    let mut next = 0;
    let mut rest = pattern;
    while let Some(open) = rest.find('{') {
        let Some(close) = rest[open..].find('}').map(|c| open + c) else { break };
        out.push_str(&rest[..open]);
        let inner = &rest[open + 1..close];
        let at = if inner.is_empty() {
            next += 1;
            next - 1
        } else {
            inner.parse().unwrap_or(usize::MAX)
        };
        match args.get(at) {
            Some(a) => out.push_str(&a.to_string()),
            None => out.push_str(&rest[open..=close]),
        }
        rest = &rest[close + 1..];
    }
    out.push_str(rest);
    out
}

/// A size in bytes as `840 KB` or `2.2 MB`.
pub fn size(bytes: u64) -> String {
    if bytes >= 1_000_000 {
        format!("{:.1} MB", bytes as f64 / 1e6)
    } else {
        format!("{} KB", (bytes / 1000).max(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chooses_text() {
        assert_eq!(lang_from(Some("zh-CN")), Lang::Zh);
        assert_eq!(lang_from(Some("en")), Lang::En);
        assert_eq!(text(Lang::Zh, "listen"), "熏听");
        assert_eq!(text(Lang::En, "nope"), "nope");
        let mut keys: Vec<&str> = TEXTS.iter().map(|(k, ..)| *k).collect();
        let n = keys.len();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), n);
    }

    #[test]
    fn fills_and_sizes() {
        assert_eq!(fill_in("{1} 的 {0} 个词", &[&12, &"Unit 4"]), "Unit 4 的 12 个词");
        assert_eq!(fill_in("{} / {}", &[&6, &10]), "6 / 10");
        assert_eq!(fill_in("{x} {}", &[]), "{x} {}");
        assert_eq!(size(2_191_667), "2.2 MB");
        assert_eq!(size(242_096), "242 KB");
        assert_eq!(size(12), "1 KB");
    }
}
