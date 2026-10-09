use proc_macro::TokenStream;
use quote::{format_ident, quote};
use std::time::Duration;
use syn::{parse_macro_input, Expr, ExprLit, ItemFn, Lit, LitStr, Meta, ReturnType, Token, Type};

/// Timing requested through the attribute.
enum Timing {
    FixedRate(Duration),
    FixedDelay(Duration),
    /// A cron expression, kept as the literal it was written as.
    Cron(LitStr),
}

/// Expands `#[scheduled]` on an async free function.
///
/// Exactly one of `fixed_rate` / `fixed_delay` is required; `initial_delay` and
/// `name` are optional. Durations are string literals (`"30s"`, `"250ms"`,
/// `"2m"`, `"1h"`, `"1d"`) validated while expanding, so a typo is a compile
/// error rather than a silent no-op at runtime.
pub(super) fn expand(attributes: TokenStream, item: TokenStream) -> TokenStream {
    let function = parse_macro_input!(item as ItemFn);
    let name = &function.sig.ident;
    let registrar = format_ident!("register_{}", name);

    if function.sig.asyncness.is_none() {
        return syn::Error::new_spanned(
            &function.sig,
            "scheduled jobs must be async functions, even when the body is synchronous",
        )
        .to_compile_error()
        .into();
    }
    if !function.sig.generics.params.is_empty() {
        return syn::Error::new_spanned(
            &function.sig.generics,
            "scheduled jobs cannot be generic: capture dependencies in a closure instead",
        )
        .to_compile_error()
        .into();
    }
    if !function.sig.inputs.is_empty() {
        return syn::Error::new_spanned(
            &function.sig.inputs,
            "scheduled jobs take no arguments; register a closure with JobScheduler::schedule \
             to capture dependencies",
        )
        .to_compile_error()
        .into();
    }

    let options = match parse_options(attributes) {
        Ok(options) => options,
        Err(error) => return error.to_compile_error().into(),
    };
    let timing = &options.timing;
    let job_name = options
        .name
        .map(|name| name.value())
        .unwrap_or_else(|| name.to_string());
    let initial_delay = options.initial_delay.unwrap_or(Duration::ZERO);
    // The policy travels to the scheduler as a value the core reads, so there is
    // one retry engine and the macro only validates what it can see while
    // expanding.
    let timeout_chain = match options.timeout {
        None => quote! {},
        Some(timeout) => {
            let millis = timeout.as_millis() as u64;
            quote! {
                .with_timeout(::std::time::Duration::from_millis(#millis))
            }
        }
    };
    // Only a job registered parked needs a call: `paused = false` is refused while
    // expanding, so `None` here is «not parked».
    let paused_chain = match options.paused {
        Some(true) => quote! { .with_paused(true) },
        _ => quote! {},
    };
    let retry_chain = match options.retry {
        None => quote! {},
        Some(attempts) => {
            let mut policy = quote! {
                ::linda::core::RetryPolicy::attempts(#attempts)
            };
            if let Some(backoff) = options.backoff {
                let millis = backoff.as_millis() as u64;
                policy = quote! {
                    #policy.with_backoff(::std::time::Duration::from_millis(#millis))
                };
            }
            if let Some(multiplier) = options.backoff_multiplier {
                policy = quote! { #policy.with_multiplier(#multiplier) };
            }
            quote! { .with_retry(#policy) }
        }
    };
    let timing_expression = match timing {
        Timing::FixedRate(_) => {
            let rate_millis = timing.period().as_millis() as u64;
            quote! {
                ::linda::core::JobTiming::FixedRate(
                    ::std::time::Duration::from_millis(#rate_millis),
                )
            }
        }
        Timing::FixedDelay(_) => {
            let rate_millis = timing.period().as_millis() as u64;
            quote! {
                ::linda::core::JobTiming::FixedDelay(
                    ::std::time::Duration::from_millis(#rate_millis),
                )
            }
        }
        // The expression is read when the job is registered, not when it runs:
        // there is one cron parser and it lives in `linda-core`, so the literal
        // travels to it unchanged and a typo fails the startup with the field that
        // broke — instead of a second parser here that could disagree with it.
        // The same holds for `zone`: the literal travels to the core's zone parser.
        Timing::Cron(expression) => {
            let literal = expression.value();
            let read = match &options.zone {
                Some(zone) => {
                    let zone = zone.value();
                    quote! {
                        ::linda::core::JobTiming::cron_in(#literal, #zone)
                    }
                }
                None => quote! { ::linda::core::JobTiming::cron(#literal) },
            };
            quote! {
                match #read {
                    ::std::result::Result::Ok(timing) => timing,
                    ::std::result::Result::Err(
                        ::linda::core::CronError::InvalidZone { zone, reason },
                    ) => {
                        return ::std::result::Result::Err(
                            ::linda::core::ScheduleError::InvalidZone { zone, reason },
                        )
                    }
                    ::std::result::Result::Err(error) => {
                        return ::std::result::Result::Err(
                            ::linda::core::ScheduleError::InvalidCron {
                                expression: ::std::string::String::from(#literal),
                                reason: ::std::string::ToString::to_string(&error),
                            },
                        )
                    }
                }
            }
        }
    };
    let initial_delay_millis = initial_delay.as_millis() as u64;
    let body = match job_body(&function) {
        Ok(body) => body,
        Err(error) => return error.to_compile_error().into(),
    };
    // A job that cannot fail has nothing to try again: `retry` on one would be read
    // as a policy and never used, so it is refused where it is written. The check
    // is the same `is_result` the body used a line above, so a return type the
    // macro accepts as fallible is also the one it accepts a retry for.
    let can_fail = match &function.sig.output {
        ReturnType::Default => false,
        ReturnType::Type(_, ty) => is_result(ty.as_ref()),
    };
    if !can_fail && options.retry.is_some() {
        return syn::Error::new_spanned(
            &function.sig,
            "`retry` needs a job that can fail: return `Result<(), E>` so there is \
             something to try again",
        )
        .to_compile_error()
        .into();
    }

    let retries = match options.retry {
        Some(attempts) => match (options.backoff, options.backoff_multiplier) {
            (Some(backoff), multiplier) => format!(
                "; {attempts} attempts, backoff {} x{}",
                describe_duration(backoff),
                multiplier.unwrap_or(1)
            ),
            (None, _) => format!("; {attempts} attempts"),
        },
        None => String::new(),
    };
    let limit = match options.timeout {
        Some(timeout) => format!("; timeout {}", describe_duration(timeout)),
        None => String::new(),
    };
    let parked = if options.paused == Some(true) {
        "; parked at registration"
    } else {
        ""
    };
    let cadence = match timing {
        Timing::Cron(expression) => match &options.zone {
            Some(zone) => format!("cron `{}` at {}", expression.value(), zone.value()),
            None => format!("cron `{}`", expression.value()),
        },
        _ => format!("{} every {}", timing.kind(), format_duration(timing)),
    };
    let documentation = format!(
        "Registers `{name}` as the `{job_name}` job ({cadence}{limit}{retries}{parked}).\n\n\
         The job starts when the scheduler starts, which happens with \
         `ApplicationContext::start`.",
    );
    let visibility = &function.vis;
    let allow_dead_code = quote!(#[allow(dead_code)]);

    quote! {
        #allow_dead_code
        #function

        #[doc = #documentation]
        #[allow(dead_code)]
        #visibility fn #registrar(
            scheduler: &::linda::core::JobScheduler,
        ) -> ::std::result::Result<(), ::linda::core::ScheduleError> {
            scheduler.schedule_with_settings(
                #job_name,
                #timing_expression,
                ::linda::core::JobSettings::default()
                    .with_initial_delay(::std::time::Duration::from_millis(
                        #initial_delay_millis,
                    ))
                    #timeout_chain
                    #retry_chain
                    #paused_chain,
                || async {
                    #body
                },
            )
        }
    }
    .into()
}

struct Options {
    timing: Timing,
    initial_delay: Option<Duration>,
    name: Option<LitStr>,
    /// A fixed offset from UTC for a `cron` timing (`zone = "+02:00"`).
    zone: Option<LitStr>,
    /// How long one attempt may take (`timeout = "30s"`); `None` means no limit.
    timeout: Option<Duration>,
    /// Whether the job is registered parked (`paused = true`); `None` is «no».
    paused: Option<bool>,
    /// Attempts per cycle (`retry = 3`); `None` keeps the default of one.
    retry: Option<u32>,
    /// Wait before the second attempt (`backoff = "500ms"`).
    backoff: Option<Duration>,
    /// Factor the backoff grows by (`backoff_multiplier = 2`).
    backoff_multiplier: Option<u32>,
}

fn parse_options(attributes: TokenStream) -> syn::Result<Options> {
    if attributes.is_empty() {
        return Err(syn::Error::new(
            proc_macro2::Span::call_site(),
            "scheduled jobs need a timing, e.g. #[scheduled(fixed_rate = \"30s\")]",
        ));
    }
    let parser = syn::punctuated::Punctuated::<Meta, Token![,]>::parse_terminated;
    let entries = syn::parse::Parser::parse2(parser, attributes.into())?;

    let mut fixed_rate = None;
    let mut fixed_delay = None;
    let mut cron = None;
    let mut initial_delay = None;
    let mut name = None;
    let mut zone = None;
    let mut timeout = None;
    let mut paused = None;
    let mut retry = None;
    let mut backoff = None;
    let mut backoff_multiplier = None;
    for entry in entries {
        let Meta::NameValue(entry) = entry else {
            return Err(syn::Error::new_spanned(
                entry,
                "scheduled options use the form `fixed_rate = \"30s\"`",
            ));
        };
        if entry.path.is_ident("fixed_rate") {
            fixed_rate = Some(duration_of(&entry.value, "fixed_rate")?);
        } else if entry.path.is_ident("fixed_delay") {
            fixed_delay = Some(duration_of(&entry.value, "fixed_delay")?);
        } else if entry.path.is_ident("cron") {
            match &entry.value {
                Expr::Lit(ExprLit {
                    lit: Lit::Str(literal),
                    ..
                }) => cron = Some(literal.clone()),
                other => {
                    return Err(syn::Error::new_spanned(
                        other,
                        "`cron` expects a string literal such as \"0 0 3 * * *\"",
                    ))
                }
            }
        } else if entry.path.is_ident("zone") {
            match &entry.value {
                Expr::Lit(ExprLit {
                    lit: Lit::Str(literal),
                    ..
                }) => zone = Some(literal.clone()),
                other => {
                    return Err(syn::Error::new_spanned(
                        other,
                        "`zone` expects a string literal such as \"+02:00\"",
                    ))
                }
            }
        } else if entry.path.is_ident("paused") {
            match &entry.value {
                Expr::Lit(ExprLit {
                    lit: Lit::Bool(literal),
                    ..
                }) => paused = Some(literal.value()),
                other => {
                    return Err(syn::Error::new_spanned(
                        other,
                        "`paused` expects `true` or `false`",
                    ))
                }
            }
        } else if entry.path.is_ident("timeout") {
            timeout = Some(duration_of(&entry.value, "timeout")?);
        } else if entry.path.is_ident("retry") {
            retry = Some(count_of(&entry.value, "retry")?);
        } else if entry.path.is_ident("backoff") {
            backoff = Some(duration_of(&entry.value, "backoff")?);
        } else if entry.path.is_ident("backoff_multiplier") {
            backoff_multiplier = Some(count_of(&entry.value, "backoff_multiplier")?);
        } else if entry.path.is_ident("initial_delay") {
            initial_delay = Some(duration_of(&entry.value, "initial_delay")?);
        } else if entry.path.is_ident("name") {
            match &entry.value {
                Expr::Lit(ExprLit {
                    lit: Lit::Str(literal),
                    ..
                }) => name = Some(literal.clone()),
                other => {
                    return Err(syn::Error::new_spanned(
                        other,
                        "`name` expects a string literal",
                    ))
                }
            }
        } else {
            return Err(syn::Error::new_spanned(
                entry.path,
                "unknown scheduled option; use fixed_rate, fixed_delay, cron, zone, \
                 initial_delay, name, paused, timeout, retry, backoff, or backoff_multiplier",
            ));
        }
    }

    let chosen = [fixed_rate.is_some(), fixed_delay.is_some(), cron.is_some()]
        .iter()
        .filter(|chosen| **chosen)
        .count();
    if chosen > 1 {
        return Err(syn::Error::new(
            proc_macro2::Span::call_site(),
            "choose one of `fixed_rate`, `fixed_delay`, or `cron`",
        ));
    }
    let timing =
        match (fixed_rate, fixed_delay, cron) {
            (Some(rate), None, None) => Timing::FixedRate(rate),
            (None, Some(delay), None) => Timing::FixedDelay(delay),
            (None, None, Some(expression)) => Timing::Cron(expression),
            _ => return Err(syn::Error::new(
                proc_macro2::Span::call_site(),
                "scheduled jobs need a timing: `fixed_rate = \"30s\"`, `fixed_delay = \"30s\"`, \
                 or `cron = \"0 0 3 * * *\"`",
            )),
        };
    if matches!(timing, Timing::FixedRate(period) | Timing::FixedDelay(period) if period.is_zero())
    {
        return Err(syn::Error::new(
            proc_macro2::Span::call_site(),
            "the period must be greater than zero",
        ));
    }
    if zone.is_some() && !matches!(timing, Timing::Cron(_)) {
        return Err(syn::Error::new(
            proc_macro2::Span::call_site(),
            "`zone` applies to `cron`; a fixed period has no calendar to read",
        ));
    }
    // A limit of zero would cut every attempt before it ran, which is not a
    // configuration but a trap.
    if timeout.is_some_and(|timeout| timeout.is_zero()) {
        return Err(syn::Error::new(
            proc_macro2::Span::call_site(),
            "the timeout must be greater than zero",
        ));
    }
    // `paused = false` is what a job does without the option, so writing it down is
    // refused instead of being read as a decision it does not make.
    if paused == Some(false) {
        return Err(syn::Error::new(
            proc_macro2::Span::call_site(),
            "`paused = false` is what a job does without the option",
        ));
    }
    // `retry = 1` says "one attempt", which is what a job does without the option;
    // a backoff written for it would never be waited, so it is refused rather than
    // read as something it is not.
    if retry.unwrap_or(1) == 1 && (backoff.is_some() || backoff_multiplier.is_some()) {
        return Err(syn::Error::new(
            proc_macro2::Span::call_site(),
            "`backoff` and `backoff_multiplier` need `retry` above one",
        ));
    }
    Ok(Options {
        timing,
        initial_delay,
        name,
        zone,
        timeout,
        paused,
        retry,
        backoff,
        backoff_multiplier,
    })
}

/// Reads a whole number such as `retry = 3`, refusing zero.
fn count_of(expression: &Expr, option: &str) -> syn::Result<u32> {
    let Expr::Lit(ExprLit {
        lit: Lit::Int(literal),
        ..
    }) = expression
    else {
        return Err(syn::Error::new_spanned(
            expression,
            format!("`{option}` expects a whole number such as `{option} = 3`"),
        ));
    };
    let value = literal.base10_parse::<u32>()?;
    if value == 0 {
        return Err(syn::Error::new_spanned(
            expression,
            format!("`{option}` starts at one"),
        ));
    }
    Ok(value)
}

fn duration_of(expression: &Expr, option: &str) -> syn::Result<Duration> {
    let Expr::Lit(ExprLit {
        lit: Lit::Str(literal),
        ..
    }) = expression
    else {
        return Err(syn::Error::new_spanned(
            expression,
            format!("`{option}` expects a string literal such as \"30s\""),
        ));
    };
    parse_duration(&literal.value()).map_err(|error| syn::Error::new_spanned(literal, error))
}

/// Builds the closure body, mapping `Result<(), E: Display>` onto the `String`
/// error the scheduler records.
fn job_body(function: &ItemFn) -> syn::Result<proc_macro2::TokenStream> {
    let name = &function.sig.ident;
    match &function.sig.output {
        ReturnType::Default => Ok(quote! {
            #name().await;
            ::std::result::Result::Ok(())
        }),
        ReturnType::Type(_, ty) => {
            if !is_result(ty.as_ref()) {
                return Err(syn::Error::new_spanned(
                    ty,
                    "scheduled jobs return `()` or `Result<(), E: Display>`",
                ));
            }
            Ok(quote! {
                #name().await.map_err(|error| error.to_string())
            })
        }
    }
}

fn is_result(ty: &Type) -> bool {
    let Type::Path(path) = ty else {
        return false;
    };
    path.path
        .segments
        .last()
        .is_some_and(|segment| segment.ident == "Result")
}

/// Renders the period for the generated documentation.
/// The largest unit a duration has, the way the core reads it back: `2s`, not
/// `2s 500ms`.
fn describe_duration(duration: Duration) -> String {
    let millis = duration.as_millis() as u64;
    if millis.is_multiple_of(86_400_000) {
        format!("{}d", millis / 86_400_000)
    } else if millis.is_multiple_of(3_600_000) {
        format!("{}h", millis / 3_600_000)
    } else if millis.is_multiple_of(60_000) {
        format!("{}m", millis / 60_000)
    } else if millis.is_multiple_of(1_000) {
        format!("{}s", millis / 1_000)
    } else {
        format!("{millis}ms")
    }
}

fn format_duration(timing: &Timing) -> String {
    let millis = timing.period().as_millis() as u64;
    if millis.is_multiple_of(86_400_000) {
        format!("{}d", millis / 86_400_000)
    } else if millis.is_multiple_of(3_600_000) {
        format!("{}h", millis / 3_600_000)
    } else if millis.is_multiple_of(60_000) {
        format!("{}m", millis / 60_000)
    } else if millis.is_multiple_of(1_000) {
        format!("{}s", millis / 1_000)
    } else {
        format!("{millis}ms")
    }
}

impl Timing {
    /// The period of the fixed timings; a cron timing has none.
    fn period(&self) -> Duration {
        match self {
            Self::FixedRate(period) | Self::FixedDelay(period) => *period,
            Self::Cron(_) => Duration::ZERO,
        }
    }

    fn kind(&self) -> &'static str {
        match self {
            Self::FixedRate(_) => "fixed rate",
            Self::FixedDelay(_) => "fixed delay",
            Self::Cron(_) => "cron",
        }
    }
}

/// Compile-time counterpart of `linda_core::parse_duration`.
///
/// Kept in sync with the runtime parser on purpose: the macro rejects a bad
/// literal, and the runtime function documents the same spellings.
fn parse_duration(text: &str) -> Result<Duration, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("duration cannot be empty".to_owned());
    }
    let split = text.find(|character: char| !character.is_ascii_digit() && character != '.');
    let (number, unit) = match split {
        Some(index) => text.split_at(index),
        None => (text, "s"),
    };
    let number = number.trim();
    let unit = unit.trim().to_ascii_lowercase();
    if number.is_empty() {
        return Err(format!("`{text}` is missing a numeric value"));
    }
    let value = number
        .parse::<f64>()
        .map_err(|_| format!("`{number}` is not a number"))?;
    if !value.is_finite() || value < 0.0 {
        return Err(format!("`{value}` must be a non-negative number"));
    }
    let millis = match unit.as_str() {
        "" | "s" => value * 1_000.0,
        "ms" => value,
        "m" => value * 60_000.0,
        "h" => value * 3_600_000.0,
        "d" => value * 86_400_000.0,
        other => return Err(format!("unknown unit `{other}`; use ms, s, m, h, or d")),
    };
    Ok(Duration::from_millis(millis.round() as u64))
}
