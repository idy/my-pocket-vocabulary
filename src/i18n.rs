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
    ("tab_badges", "Achievements", "成就"),
    ("tab_learn", "Learn", "学习"),
    ("tab_now", "Studying", "正在背"),
    ("days", "days", "天"),
    ("streak_sub", "Words every day for {} days", "连续 {} 天每天背单词"),
    ("streak_none", "Learn today to start a streak", "今天学一课，开始连续打卡"),
    ("stat_mastered", "Mastered", "已掌握"),
    ("stat_badges", "Badges", "枚徽章"),
    ("stat_combo", "Best combo", "最高连击"),
    ("all_badges", "All badges", "全部徽章"),
    ("start", "Start", "开始"),
    ("choose", "Choose", "选择"),
    ("swipe", "Swipe", "滑动"),
    ("change", "Change", "更换"),
    ("move", "Move", "移动"),
    ("quit", "Quit", "退出"),
    ("back", "Back", "返回"),
    ("done", "Done", "完成"),
    ("review_title", "Review {} words", "复习 {} 个词"),
    ("review_sub", "Due today on your memory curve · about {} min", "记忆曲线安排今天到期 · 约 {} 分钟"),
    ("review_none", "Review done for today", "今天的复习完成了"),
    ("review_none_sub", "Come back tomorrow to remember them longer", "明天再来，记得更牢"),
    ("new_n", "{} new words", "新词 {} 个"),
    ("practice", "Practice", "巩固练习"),
    ("lesson_sub", "{} · about {} min", "{} · 约 {} 分钟"),
    ("mistakes_title", "Mistakes · {} words", "错题本 · {} 个词"),
    ("all_title", "All words · {}", "全部单词 · {} 个"),
    ("no_unit", "No word lists yet", "还没有词库"),
    ("no_unit_sub", "Copy lesson folders onto the TF card", "把词库的单元文件夹拷到 TF 卡上"),
    ("content", "Practice", "默写内容"),
    ("memory_curve", "Memory curve", "记忆曲线"),
    ("new_per_day", "New words a day", "每天新词"),
    ("n_words", "{}", "{} 个"),
    ("scope_unit", "This unit", "本单元单词"),
    ("scope_mistakes", "Mistakes", "错题本"),
    ("scope_all", "All words", "全部单词"),
    ("scope_unit_sub", "The {} words of {}", "{1} 的 {0} 个词"),
    ("scope_mistakes_sub", "{} words missed and not yet put right", "答错还没改对的 {} 个词"),
    ("scope_all_sub", "{} words from every unit, by the memory curve", "所有单元的 {} 个词，按记忆曲线排"),
    ("choose_unit", "Change unit", "换单元"),
    ("choose_content", "What to practise", "默写什么"),
    ("choose_new", "New words a day", "每天学几个新词"),
    ("recommended", "Recommended, about {} min", "推荐，约 {} 分钟"),
    ("minutes", "About {} min", "约 {} 分钟"),
    ("curve_ebbinghaus", "Ebbinghaus", "艾宾浩斯"),
    ("curve_leitner", "Leitner boxes", "莱特纳盒子"),
    ("curve_sm2", "SM-2", "SM-2"),
    ("curve_cram", "Cram", "考前冲刺"),
    ("about_ebbinghaus", "After the forgetting curve; a miss starts over", "按遗忘曲线安排，答错从头再来"),
    ("about_leitner", "Five boxes: right moves up, wrong goes back", "五个盒子，答对升一格，答错回第一格"),
    ("about_sm2", "Gaps grow with how easy each word is", "按每个词答得多轻松，自动拉长间隔"),
    ("about_cram", "Short gaps, for a test coming soon", "间隔很短，适合考前几天集中复习"),
    ("days_gaps", "{} days", "{} 天"),
    ("quit_title", "Leave this lesson?", "要退出这一课吗？"),
    ("keep_going", "Keep learning", "继续学习"),
    ("quit_sub", "Answers so far are kept", "已经答过的题会保存"),
    ("my_badges", "My badges", "我的徽章"),
    ("show_off", "Full screen", "全屏展示"),
    ("earned_on", "Earned {}", "{}获得"),
    ("new_badge", "NEW BADGE", "新 徽 章"),
    ("badge_label", "MY BADGE", "我 的 徽 章"),
    ("keep_it", "Keep it", "收下"),
    ("locked", "Not yet earned", "还没获得"),
    ("badge_streak3", "Keeping going", "坚持小达人"),
    ("about_streak3", "Learn 3 days in a row", "连续 3 天每天背单词"),
    ("badge_combo15", "Combo king", "连击王"),
    ("about_combo15", "15 right answers in a row", "连续答对 15 题"),
    ("badge_heard50", "Sharp ears", "顺风耳"),
    ("about_heard50", "50 listening questions right", "听音题答对 50 次"),
    ("badge_fast", "Speed star", "速度之星"),
    ("about_fast", "A lesson at under 4 seconds a question", "一课里平均每题不到 4 秒"),
    ("badge_cleared", "All put right", "错题清零"),
    ("about_cleared", "Put every missed word right", "把错题本全部改对"),
    ("badge_streak7", "A whole week", "全勤一周"),
    ("about_streak7", "Learn 7 days in a row", "连续 7 天每天背单词"),
    ("badge_first", "First lesson", "初次登场"),
    ("about_first", "Finish your first lesson", "完成第一课"),
    ("badge_unit", "Unit champion", "单元通关"),
    ("about_unit", "Master every word of a unit", "掌握一个单元的全部单词"),
    ("badge_spelled50", "Spelling ace", "拼写高手"),
    ("about_spelled50", "50 spelling questions right", "拼写题答对 50 次"),
    ("badge_mastered50", "Word collector", "五十词达人"),
    ("about_mastered50", "Master 50 words", "掌握 50 个单词"),
    ("badge_perfect", "Perfect lesson", "完美一课"),
    ("about_perfect", "Every word right the first time", "一课里每题都一次答对"),
    ("badge_streak30", "A whole month", "月度坚持"),
    ("about_streak30", "Learn 30 days in a row", "连续 30 天每天背单词"),
    ("prompt_to_word", "What is this?", "这是什么？"),
    ("prompt_listen", "Listen and pick the picture", "听一听，选出图片"),
    ("prompt_listen_word", "Listen and pick the word", "听一听，选出单词"),
    ("prompt_to_meaning", "Pick the meaning", "选出它的意思"),
    ("prompt_cloze", "Fill the gap", "选词填空"),
    ("prompt_spell", "Spell this word", "拼出这个单词"),
    ("praise1", "Great!", "太棒了！"),
    ("praise2", "Right!", "答对了！"),
    ("praise3", "Well done!", "真厉害！"),
    ("praise4", "Perfect!", "完全正确！"),
    ("combo_n", "{} in a row!", "{} 连对！"),
    ("answer_is", "The answer", "正确答案"),
    ("next", "Next", "继续"),
    ("got_it", "Got it", "知道了"),
    ("new_word", "New word", "新词"),
    ("learn_n", "New word {}/{}", "新词 {}/{}"),
    ("turn_page", "Page", "翻页"),
    ("next_card", "Next", "下一个"),
    ("start_test", "Start the test", "开始测一测"),
    ("learned_title", "All learned!", "新词学完了！"),
    ("learned_sub", "{} new words learned. Now test all {} words", "学了 {} 个新词，下面把 {} 个词都测一测"),
    ("remember", "Got it", "记住了"),
    ("listen", "Listen", "再听"),
    ("sound", "Sound", "发音"),
    ("place", "Place", "放字母"),
    ("delete", "Delete", "删除"),
    ("letters", "Letters", "选字母"),
    ("hint", "Hint", "提示"),
    ("today_review", "Today's review", "今日复习"),
    ("lesson_done", "Lesson complete!", "本课完成！"),
    ("result_sub", "{} · {} words", "{} · {} 个词"),
    ("xp", "XP", "经验"),
    ("first_try", "First try", "一次答对"),
    ("time", "Time", "用时"),
    ("streak_up", "{}-day streak!", "连续 {} 天！"),
    ("nothing_review", "Nothing to review today. Well done!", "今天没有要复习的词，真棒！"),
    ("nothing_mistakes", "No mistakes. Great!", "错题本是空的，真棒！"),
    ("nothing_here", "No words here yet", "这里还没有单词"),
    ("volume", "Volume", "音量"),
    ("no_player", "Recordings need GStreamer", "播放发音需要 GStreamer"),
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

/// The year, month and day of a day counted from 1970-01-01.
pub fn civil(day: i64) -> (i64, u32, u32) {
    let z = day + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + (m <= 2) as i64, m, d)
}

/// A day as `11 月 30 日` or `Nov 30`.
pub fn date(day: i64) -> String {
    let (_, m, d) = civil(day);
    match lang() {
        Lang::Zh => format!("{m} 月 {d} 日"),
        Lang::En => {
            const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
            format!("{} {d}", MONTHS[(m as usize - 1) % 12])
        }
    }
}

/// A unit's short name from its lesson ID: `.../u04` is `Unit 4`.
pub fn unit_label(id: &str) -> Option<String> {
    let last = id.rsplit('/').next()?;
    let n: u32 = last.strip_prefix('u').or_else(|| last.strip_prefix("unit"))?.parse().ok()?;
    Some(format!("Unit {n}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chooses_text() {
        assert_eq!(lang_from(Some("zh-CN")), Lang::Zh);
        assert_eq!(lang_from(Some("en")), Lang::En);
        assert_eq!(text(Lang::Zh, "tab_learn"), "学习");
        assert_eq!(text(Lang::En, "nope"), "nope");
        let mut keys: Vec<&str> = TEXTS.iter().map(|(k, ..)| *k).collect();
        let n = keys.len();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), n);
    }

    #[test]
    fn fills_and_dates() {
        assert_eq!(fill_in("{1} 的 {0} 个词", &[&12, &"Unit 4"]), "Unit 4 的 12 个词");
        assert_eq!(fill_in("{} · about {} min", &[&"We", &4]), "We · about 4 min");
        assert_eq!(fill_in("{x} {}", &[]), "{x} {}");
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(20_788), (2026, 12, 1));
        assert_eq!(unit_label("cn-pep-english-3a-2012/u04").as_deref(), Some("Unit 4"));
        assert_eq!(unit_label("nce1/lesson-3"), None);
    }
}
