use crate::settings;
use cxx_qt_lib::QString;

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    unsafe extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(i32, appearance)]
        #[qproperty(QString, theme_name)]
        type ThemeView = super::ThemeViewRust;
    }

    unsafe extern "RustQt" {
        #[qinvokable]
        fn choose_appearance(self: Pin<&mut ThemeView>, appearance: i32);
        #[qinvokable]
        fn choose_theme(self: Pin<&mut ThemeView>, name: &QString);
    }
}

use core::pin::Pin;

pub struct ThemeViewRust {
    appearance: i32,
    theme_name: QString,
}

impl Default for ThemeViewRust {
    fn default() -> Self {
        Self {
            appearance: i32::try_from(settings::integer_at(
                settings::APPEARANCE,
                settings::APPEARANCE_DEFAULT,
            ))
            .unwrap_or(0),
            theme_name: QString::from(&settings::text_at(settings::THEME, settings::THEME_DEFAULT)),
        }
    }
}

impl qobject::ThemeView {
    fn choose_appearance(mut self: Pin<&mut Self>, appearance: i32) {
        settings::put_integer(settings::APPEARANCE, i64::from(appearance));
        self.as_mut().set_appearance(appearance);
    }

    fn choose_theme(mut self: Pin<&mut Self>, name: &QString) {
        let name = name.to_string();
        settings::put_text(settings::THEME, &name);
        self.as_mut().set_theme_name(QString::from(&name));
    }
}
