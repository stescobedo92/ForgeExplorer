//! Local diagnostics for the MIT WarpUI call sites. Only code location is
//! emitted. Never format error payloads, paths, URLs, assets or extra fields.

pub trait ErrorExt: std::error::Error {
    fn is_actionable(&self) -> bool;
}

pub enum ReportErrorLogMode {
    OncePerRun,
}

/// Statically check the error contract without a dynamic crash registry.
#[macro_export]
macro_rules! register_error {
    ($ty:ty) => {
        const _: fn(&$ty) -> bool = <$ty as $crate::ErrorExt>::is_actionable;
    };
}

#[doc(hidden)]
pub fn record(module: &'static str, line: u32) {
    tracing::error!(component = module, line, "WarpUI reported a local error");
}

#[macro_export]
macro_rules! report_if_error {
    ($result:expr $(,)?) => {
        if let Err(cause) = $result {
            $crate::report_error!(cause);
        }
    };
}

/// O(1) redacted reporting. Metadata tokens are discarded before evaluation.
#[macro_export]
macro_rules! report_error {
    ($cause:expr, extra: { $($extra:tt)* }, $mode:expr $(,)?) => {{
        let _ = &$cause;
        let $crate::ReportErrorLogMode::OncePerRun = $mode;
        static ONCE: ::std::sync::Once = ::std::sync::Once::new();
        ONCE.call_once(|| $crate::record(module_path!(), line!()));
    }};
    ($cause:expr $(, extra: { $($extra:tt)* })? $(,)?) => {{
        let _ = &$cause;
        $crate::record(module_path!(), line!());
    }};
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reporting_neither_formats_data_nor_evaluates_metadata() {
        struct Private;
        let called = std::cell::Cell::new(false);
        let value = Private;
        report_error!(value, extra: { "path" => ?called.set(true) });
        report_error!(value, extra: { "url" => %called.set(true) }, ReportErrorLogMode::OncePerRun);
        assert!(!called.get());
    }
}
