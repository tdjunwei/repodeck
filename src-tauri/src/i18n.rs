//! The app's languages, and the words of the macOS menu bar in each.
//!
//! Everything else the user reads is translated in the page (src/lib/i18n),
//! including this backend's own messages: they are written in English here and
//! recognised there, so keep src/lib/i18n/en.ts ("backend.…") in step with them.

// only macOS has the menu bar
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

/// Languages with a translation, as in src/lib/i18n/locale.ts.
pub const LANGUAGES: [&str; 5] = ["en", "zh-Hans", "zh-Hant", "ja", "ko"];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Menu {
    pub about: &'static str,
    pub updates: &'static str,
    pub settings: &'static str,
    pub services: &'static str,
    pub hide: &'static str,
    pub hide_others: &'static str,
    pub show_all: &'static str,
    pub quit: &'static str,
    pub edit: &'static str,
    pub undo: &'static str,
    pub redo: &'static str,
    pub cut: &'static str,
    pub copy: &'static str,
    pub paste: &'static str,
    pub select_all: &'static str,
    pub find: &'static str,
    pub view: &'static str,
    pub refresh: &'static str,
    pub fullscreen: &'static str,
    pub window: &'static str,
    pub minimize: &'static str,
    pub zoom: &'static str,
    pub close: &'static str,
}

const EN: Menu = Menu {
    about: "About RepoDeck",
    updates: "Check for Updates…",
    settings: "Settings…",
    services: "Services",
    hide: "Hide RepoDeck",
    hide_others: "Hide Others",
    show_all: "Show All",
    quit: "Quit RepoDeck",
    edit: "Edit",
    undo: "Undo",
    redo: "Redo",
    cut: "Cut",
    copy: "Copy",
    paste: "Paste",
    select_all: "Select All",
    find: "Find in History…",
    view: "View",
    refresh: "Refresh",
    fullscreen: "Toggle Full Screen",
    window: "Window",
    minimize: "Minimize",
    zoom: "Zoom",
    close: "Close Window",
};

const ZH_HANS: Menu = Menu {
    about: "关于 RepoDeck",
    updates: "检查更新…",
    settings: "设置…",
    services: "服务",
    hide: "隐藏 RepoDeck",
    hide_others: "隐藏其他",
    show_all: "全部显示",
    quit: "退出 RepoDeck",
    edit: "编辑",
    undo: "撤销",
    redo: "重做",
    cut: "剪切",
    copy: "拷贝",
    paste: "粘贴",
    select_all: "全选",
    find: "在历史中查找…",
    view: "显示",
    refresh: "刷新",
    fullscreen: "切换全屏幕",
    window: "窗口",
    minimize: "最小化",
    zoom: "缩放",
    close: "关闭窗口",
};

const ZH_HANT: Menu = Menu {
    about: "關於 RepoDeck",
    updates: "檢查更新項目…",
    settings: "設定…",
    services: "服務",
    hide: "隱藏 RepoDeck",
    hide_others: "隱藏其他",
    show_all: "顯示全部",
    quit: "結束 RepoDeck",
    edit: "編輯",
    undo: "還原",
    redo: "重做",
    cut: "剪下",
    copy: "拷貝",
    paste: "貼上",
    select_all: "全選",
    find: "在歷史中尋找…",
    view: "顯示方式",
    refresh: "重新整理",
    fullscreen: "切換全螢幕",
    window: "視窗",
    minimize: "縮到最小",
    zoom: "縮放",
    close: "關閉視窗",
};

const JA: Menu = Menu {
    about: "RepoDeckについて",
    updates: "アップデートを確認…",
    settings: "設定…",
    services: "サービス",
    hide: "RepoDeckを非表示",
    hide_others: "ほかを非表示",
    show_all: "すべてを表示",
    quit: "RepoDeckを終了",
    edit: "編集",
    undo: "取り消す",
    redo: "やり直す",
    cut: "カット",
    copy: "コピー",
    paste: "ペースト",
    select_all: "すべてを選択",
    find: "履歴を検索…",
    view: "表示",
    refresh: "更新",
    fullscreen: "フルスクリーンの切り替え",
    window: "ウインドウ",
    minimize: "しまう",
    zoom: "拡大/縮小",
    close: "ウインドウを閉じる",
};

const KO: Menu = Menu {
    about: "RepoDeck에 관하여",
    updates: "업데이트 확인…",
    settings: "설정…",
    services: "서비스",
    hide: "RepoDeck 가리기",
    hide_others: "기타 가리기",
    show_all: "모두 보기",
    quit: "RepoDeck 종료",
    edit: "편집",
    undo: "실행 취소",
    redo: "실행 복귀",
    cut: "오려두기",
    copy: "복사하기",
    paste: "붙여넣기",
    select_all: "전체 선택",
    find: "기록에서 찾기…",
    view: "보기",
    refresh: "새로 고침",
    fullscreen: "전체 화면 전환",
    window: "윈도우",
    minimize: "최소화",
    zoom: "확대/축소",
    close: "윈도우 닫기",
};

/// The menu's words in a language; English for "system" (the page finds out
/// which one that is, and tells) and for anything unknown.
pub fn menu(language: &str) -> &'static Menu {
    match language {
        "zh-Hans" => &ZH_HANS,
        "zh-Hant" => &ZH_HANT,
        "ja" => &JA,
        "ko" => &KO,
        _ => &EN,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_has_its_own_menu_and_the_rest_get_english() {
        for l in LANGUAGES.iter().filter(|l| **l != "en") {
            assert_ne!(menu(l), &EN, "{l}");
        }
        assert_eq!(menu("en"), &EN);
        assert_eq!(menu("system"), &EN);
        assert_eq!(menu("fr"), &EN);
    }
}
