//! Keputusan murni fokus search di tab kosong baru (upstream 12181bad01).
//!
//! Tab kosong baru di desktop mengambil tombol di kolom search seperti
//! address bar browser, tanpa membuka saran di atas halaman. Ganti tab
//! melepas fokus, dan shortcut Ctrl, Cmd, dan tombol fungsi tetap jalan
//! di kolom teks. Web yang menjalankan fokus/blur DOM-nya.

/// Nasib penanda tab baru yang menunggu fokus search.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NewTabFocusDecision {
    /// Tab yang ditandai belum tampil; penanda disimpan.
    KeepPending,
    /// Tab tampil tapi fokus ditahan; penanda dibuang.
    DropPending,
    /// Fokuskan search tanpa membuka saran; penanda dibuang.
    FocusWithoutOptions,
}

/// Cermin `focusSearchOfNewTab` TopNav: penanda hanya berlaku untuk tab
/// yang sedang ditampilkan, dan gugur begitu tab itu tampil, apa pun
/// hasilnya. Layout HP membuka search-nya sendiri di atas halaman,
/// tombol Vim bekerja di halaman, dan jendela Settings yang terbuka
/// (tidak diminimalkan) menahan fokus.
pub fn new_tab_focus_decision<T: PartialEq>(
    pending_tab: Option<&T>,
    presented_tab: Option<&T>,
    phone_layout: bool,
    vim_navigation: bool,
    settings_window_open: bool,
    settings_window_minimized: bool,
) -> NewTabFocusDecision {
    match pending_tab {
        None => NewTabFocusDecision::KeepPending,
        Some(pending) if Some(pending) != presented_tab => NewTabFocusDecision::KeepPending,
        Some(_)
            if phone_layout
                || vim_navigation
                || (settings_window_open && !settings_window_minimized) =>
        {
            NewTabFocusDecision::DropPending
        }
        Some(_) => NewTabFocusDecision::FocusWithoutOptions,
    }
}

/// Hasil ganti tab aktif: penanda baru dan apakah search di-blur.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActiveTabChange<T> {
    pub pending_tab: Option<T>,
    pub blur_search: bool,
}

/// Cermin watcher tab aktif TopNav: tab lain bisa terpilih sebelum tab
/// baru tampil, jadi penanda yang bukan tab aktif dibuang. Semua tab
/// berbagi kolom search, jadi fokusnya dilepas agar tombol tab berikutnya
/// tidak tertahan di sana, dan saran yang di-hover ikut tertutup.
pub fn active_tab_change<T: PartialEq + Copy>(
    pending_tab: Option<T>,
    active_tab: T,
    previous_tab: Option<T>,
) -> ActiveTabChange<T> {
    ActiveTabChange {
        pending_tab: pending_tab.filter(|pending| *pending == active_tab),
        blur_search: previous_tab.is_some(),
    }
}

/// Gerbang saran search (cermin `focusedWithoutOptions` FtInput): saran
/// tetap tertutup sampai pengguna mengetik, mengklik kolom, atau menekan
/// tombol panah, juga saat fokus kembali bersama jendela.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SearchSuggestionsGate {
    focused_without_options: bool,
    show_options: bool,
}

impl SearchSuggestionsGate {
    pub fn show_options(&self) -> bool {
        self.show_options
    }

    fn open_options(&mut self) {
        self.focused_without_options = false;
        self.show_options = true;
    }

    /// Fokuskan kolom tanpa saran. Mengembalikan `true` bila pemanggil
    /// harus memanggil `focus()` DOM; kolom yang sudah berfokus dibiarkan.
    pub fn focus_without_options(&mut self, already_focused: bool) -> bool {
        if already_focused {
            return false;
        }
        self.focused_without_options = true;
        true
    }

    /// Event focus kolom: hanya membuka saran bila fokusnya bukan dari
    /// tab baru.
    pub fn on_focus(&mut self) {
        if !self.focused_without_options {
            self.open_options();
        }
    }

    /// Mengetik selalu membuka saran.
    pub fn on_input(&mut self) {
        self.open_options();
    }

    /// Keydown membuka saran, kecuali fokus tab baru yang hanya dibuka
    /// tombol panah atas/bawah (Shift dan kawan-kawannya tidak).
    pub fn on_key_down(&mut self, key: &str) {
        if !self.focused_without_options || key == "ArrowUp" || key == "ArrowDown" {
            self.open_options();
        }
    }

    /// Klik tombol tengah/kanan di kolom membuka saran yang ditahan.
    pub fn on_aux_click(&mut self) {
        if self.focused_without_options {
            self.open_options();
        }
    }

    /// Blur kolom: kolom tetap elemen aktif bila hanya jendela yang
    /// kehilangan fokus, dan penanda tanpa saran bertahan; blur sungguhan
    /// membuangnya.
    pub fn on_blur(&mut self, still_active_element: bool) {
        if !still_active_element {
            self.focused_without_options = false;
        }
    }

    /// Blur yang diminta aplikasi (ganti tab): saran ditutup dulu, karena
    /// di bawah pointer daftarnya akan tetap terbuka.
    pub fn close_and_blur(&mut self) {
        self.show_options = false;
    }
}

/// Apakah penekanan tombol milik kolom teks tujuannya. Shortcut Ctrl atau
/// Cmd dan tombol fungsi juga bekerja di sana, seperti di browser. Dengan
/// Alt, yang digabung AltGr dengan Ctrl, tombol bisa mengetik karakter.
pub fn is_typing_key(
    target_is_typing: bool,
    alt_key: bool,
    ctrl_key: bool,
    meta_key: bool,
    key: &str,
) -> bool {
    target_is_typing && (alt_key || !(ctrl_key || meta_key)) && !is_function_key(key)
}

fn is_function_key(key: &str) -> bool {
    key.strip_prefix('F')
        .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
}

/// Fokus video pertama halaman sesudah modul navigasi dimuat: fokus bisa
/// pindah ke kolom teks selagi modul dimuat, kecuali fokus itu memang
/// sudah di sana sebelum pemuatan. Menu/dialog terbuka dan video layar
/// penuh menutupi halaman (root navigasi bukan dokumen).
pub fn may_focus_first_video(
    focus_unchanged_since_load: bool,
    active_element_is_typing: bool,
    navigation_root_is_document: bool,
) -> bool {
    (focus_unchanged_since_load || !active_element_is_typing) && navigation_root_is_document
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decide(
        pending: Option<u64>,
        presented: Option<u64>,
        phone: bool,
        vim: bool,
        settings_open: bool,
        settings_minimized: bool,
    ) -> NewTabFocusDecision {
        new_tab_focus_decision(
            pending.as_ref(),
            presented.as_ref(),
            phone,
            vim,
            settings_open,
            settings_minimized,
        )
    }

    #[test]
    fn blank_new_tab_focuses_search_once_it_shows() {
        // Tab kosong baru yang tampil mengambil fokus tanpa saran.
        assert_eq!(
            decide(Some(2), Some(2), false, false, false, false),
            NewTabFocusDecision::FocusWithoutOptions
        );
        // Belum tampil atau tab lain yang tampil: penanda disimpan.
        assert_eq!(
            decide(Some(2), Some(1), false, false, false, false),
            NewTabFocusDecision::KeepPending
        );
        assert_eq!(
            decide(Some(2), None, false, false, false, false),
            NewTabFocusDecision::KeepPending
        );
        assert_eq!(
            decide(None, Some(2), false, false, false, false),
            NewTabFocusDecision::KeepPending
        );
    }

    #[test]
    fn phone_vim_and_open_settings_hold_the_focus_and_drop_the_marker() {
        for (phone, vim, open, minimized) in [
            (true, false, false, false),
            (false, true, false, false),
            (false, false, true, false),
        ] {
            assert_eq!(
                decide(Some(2), Some(2), phone, vim, open, minimized),
                NewTabFocusDecision::DropPending
            );
        }
        // Settings diminimalkan tidak menahan fokus.
        assert_eq!(
            decide(Some(2), Some(2), false, false, true, true),
            NewTabFocusDecision::FocusWithoutOptions
        );
    }

    #[test]
    fn switching_tabs_blurs_search_and_drops_a_stale_marker() {
        // Pindah ke tab lama: fokus dilepas, penanda tab lain dibuang.
        assert_eq!(
            active_tab_change(Some(2), 1, Some(2)),
            ActiveTabChange {
                pending_tab: None,
                blur_search: true
            }
        );
        // Tab baru terpilih: penandanya bertahan sampai tampil.
        assert_eq!(
            active_tab_change(Some(2), 2, Some(1)),
            ActiveTabChange {
                pending_tab: Some(2),
                blur_search: true
            }
        );
        // Tab pertama tanpa pendahulu: tidak ada yang di-blur.
        assert_eq!(
            active_tab_change(Some(1), 1, None),
            ActiveTabChange {
                pending_tab: Some(1),
                blur_search: false
            }
        );
    }

    #[test]
    fn suggestions_stay_closed_until_typing_click_or_arrow() {
        let mut gate = SearchSuggestionsGate::default();
        assert!(gate.focus_without_options(false));
        gate.on_focus();
        assert!(!gate.show_options());
        // Fokus kembali bersama jendela tidak membuka saran.
        gate.on_blur(true);
        gate.on_focus();
        assert!(!gate.show_options());
        gate.on_key_down("Shift");
        assert!(!gate.show_options());
        gate.on_key_down("ArrowDown");
        assert!(gate.show_options());

        // Mengetik membuka saran tab baru.
        let mut gate = SearchSuggestionsGate::default();
        assert!(gate.focus_without_options(false));
        gate.on_focus();
        gate.on_input();
        assert!(gate.show_options());

        // Klik aux membuka saran yang ditahan.
        let mut gate = SearchSuggestionsGate::default();
        assert!(gate.focus_without_options(false));
        gate.on_aux_click();
        assert!(gate.show_options());

        // Fokus biasa (bukan tab baru) membuka saran seperti semula,
        // dan kolom yang sudah berfokus tidak difokuskan ulang.
        let mut gate = SearchSuggestionsGate::default();
        gate.on_focus();
        assert!(gate.show_options());
        assert!(!gate.focus_without_options(true));

        // Blur sungguhan membuang penanda; fokus berikutnya membuka saran.
        let mut gate = SearchSuggestionsGate::default();
        assert!(gate.focus_without_options(false));
        gate.on_blur(false);
        gate.on_focus();
        assert!(gate.show_options());

        // Blur karena ganti tab menutup saran di bawah pointer.
        gate.close_and_blur();
        assert!(!gate.show_options());
    }

    #[test]
    fn ctrl_cmd_and_function_keys_keep_working_in_text_fields() {
        // Tombol biasa di kolom teks milik kolom itu.
        assert!(is_typing_key(true, false, false, false, "a"));
        assert!(is_typing_key(true, false, false, false, "1"));
        // Ctrl/Cmd+angka dan tombol fungsi tetap shortcut aplikasi.
        assert!(!is_typing_key(true, false, true, false, "1"));
        assert!(!is_typing_key(true, false, false, true, "1"));
        assert!(!is_typing_key(true, false, false, false, "F5"));
        assert!(!is_typing_key(true, false, true, false, "F12"));
        // Alt dan AltGr (Ctrl+Alt) bisa mengetik karakter.
        assert!(is_typing_key(true, true, false, false, "e"));
        assert!(is_typing_key(true, true, true, false, "e"));
        // Di luar kolom teks tidak ada tombol mengetik; "F" saja bukan
        // tombol fungsi.
        assert!(!is_typing_key(false, false, false, false, "a"));
        assert!(is_typing_key(true, false, false, false, "F"));
        assert!(is_typing_key(true, false, false, false, "Fx"));
    }

    #[test]
    fn first_video_focus_respects_a_field_focused_while_loading() {
        assert!(may_focus_first_video(true, true, true));
        assert!(may_focus_first_video(false, false, true));
        assert!(!may_focus_first_video(false, true, true));
        assert!(!may_focus_first_video(true, false, false));
    }
}
