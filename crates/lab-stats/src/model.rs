//! The most that an improvement can give, and the most that a service lets through.
//!
//! These are models, and not measurements: they say what is worth trying, and the runs say what happened.

use crate::{Error, input};
use serde::{Deserialize, Serialize};

/// What Amdahl's law says.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Speedup {
    /// How many times faster the whole is.
    pub whole: f64,
    /// How many times faster it could be at most, if what is made faster took no time at all.
    pub limit: f64,
}

fn share(name: &str, value: f64) -> Result<f64, Error> {
    if (0.0..=1.0).contains(&value) {
        Ok(value)
    } else {
        Err(input(format!("{name} goes from 0 to 1, and it is {value}")))
    }
}

fn factor(name: &str, value: f64) -> Result<f64, Error> {
    if value.is_finite() && value > 0.0 {
        Ok(value)
    } else {
        Err(input(format!("{name} has to be more than 0, and it is {value}")))
    }
}

/// Amdahl's law: a part of the critical path is made so many times faster. S = 1 / ((1 − f) + f / s), and at most
/// 1 / (1 − f).
///
/// The part has to be of the critical path. When agents work at the same time, what they add up to is longer than the
/// clock, and a part of that sum says nothing.
///
/// ```
/// // What is local takes 20% of the critical path, and goes 10 times faster.
/// let speedup = lab_stats::model::amdahl(0.2, 10.0).unwrap();
/// assert_eq!(format!("{:.2} of {:.2}", speedup.whole, speedup.limit), "1.22 of 1.25");
/// ```
pub fn amdahl(part: f64, times: f64) -> Result<Speedup, Error> {
    let (part, times) = (share("the part", part)?, factor("how many times faster", times)?);
    Ok(Speedup { whole: 1.0 / ((1.0 - part) + part / times), limit: 1.0 / (1.0 - part) })
}

/// The same for several parts at once, each with how many times faster it is. The limit is what is left when all of
/// them take no time.
///
/// ```
/// let both = lab_stats::model::amdahl_of(&[(0.5, 2.0), (0.25, 5.0)]).unwrap();
/// assert_eq!(format!("{:.2} of {:.2}", both.whole, both.limit), "1.82 of 4.00");
/// ```
pub fn amdahl_of(parts: &[(f64, f64)]) -> Result<Speedup, Error> {
    let (mut all, mut left) = (0.0, 0.0);
    for &(part, times) in parts {
        all += share("a part", part)?;
        left += part / factor("how many times faster", times)?;
    }
    if all > 1.0 + 1e-9 {
        return Err(input(format!("the parts add up to {all}, and all of them are at most 1")));
    }
    let rest = (1.0 - all).max(0.0);
    Ok(Speedup { whole: 1.0 / (rest + left), limit: 1.0 / rest })
}

/// Amdahl's law for a task with a model in it: inference is a part `inference` of the critical path, a part
/// `redundant` of that inference goes away, and everything else goes `rest` times faster.
/// S = 1 / (f (1 − r) + (1 − f) / k), and at most 1 / (f (1 − r)), because nobody here makes the model faster.
///
/// ```
/// let speedup = lab_stats::model::amdahl_with_inference(0.5, 0.2, 5.0).unwrap();
/// assert!((speedup.whole - 2.0).abs() < 1e-12 && speedup.limit == 2.5);
/// ```
pub fn amdahl_with_inference(inference: f64, redundant: f64, rest: f64) -> Result<Speedup, Error> {
    let inference = share("the part of inference", inference)?;
    let redundant = share("the redundant part", redundant)?;
    let rest = factor("how many times faster the rest is", rest)?;
    let left = inference * (1.0 - redundant);
    Ok(Speedup { whole: 1.0 / (left + (1.0 - inference) / rest), limit: 1.0 / left })
}

/// A typical call to the model, and what an agent does around it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Call {
    /// Tokens that the model has to read, because the cache does not have them.
    pub uncached_tokens: f64,
    /// Tokens that the cache has.
    pub cached_tokens: f64,
    /// Tokens that it writes.
    pub output_tokens: f64,
    /// What tools take between this call and the next one.
    pub tools_ms: f64,
    /// What it waits in queues, ours or of others.
    pub queue_ms: f64,
}

/// How fast a service is, as somebody measured it from here.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Service {
    /// Tokens that it reads in a second.
    pub prefill_tps: f64,
    /// Tokens that it takes from the cache in a second. Nothing: they take no time.
    #[serde(default)]
    pub cached_tps: Option<f64>,
    /// Tokens that it writes in a second, for one call.
    pub decode_tps: f64,
    /// Everything that does not depend on the tokens: the network, and starting.
    pub latency_ms: f64,
}

/// What an account may do in a minute. What nobody knows is not there, and limits nothing here.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Limits {
    /// Requests in a minute.
    pub rpm: Option<f64>,
    /// Input tokens in a minute.
    pub itpm: Option<f64>,
    /// Output tokens in a minute.
    pub otpm: Option<f64>,
    /// Whether what comes from the cache counts as input for the limit. It depends on the model and on the account.
    pub cached_counts: bool,
}

/// What does not let more through.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Binds {
    /// The agents: with more of them, more would go through.
    Agents,
    /// Requests in a minute.
    Rpm,
    /// Input tokens in a minute.
    Itpm,
    /// Output tokens in a minute.
    Otpm,
}

/// What so many agents can do with a service.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Capacity {
    /// What one call takes: what it reads, what it writes, and the latency.
    pub call_ms: f64,
    /// From one call of an agent to its next one: the call, its tools and its queues.
    pub cycle_ms: f64,
    /// Calls in a minute, of all the agents.
    pub calls_per_minute: f64,
    /// Tokens written in a second, by all the agents.
    pub output_tps: f64,
    /// What does not let more through.
    pub binds: Binds,
    /// With how many agents the limit is reached. More of them only wait. Nothing if no limit is known.
    pub agents_at_limit: Option<f64>,
}

/// How long one call takes: tokens that are not in the cache / prefill + output / decode + latency.
pub fn call_ms(call: &Call, service: &Service) -> Result<f64, Error> {
    let prefill = factor("prefill", service.prefill_tps)?;
    let decode = factor("decode", service.decode_tps)?;
    let cached = match service.cached_tps {
        Some(speed) => call.cached_tokens / factor("the speed of the cache", speed)?,
        None => 0.0,
    };
    let sizes = [
        call.uncached_tokens,
        call.cached_tokens,
        call.output_tokens,
        call.tools_ms,
        call.queue_ms,
        service.latency_ms,
    ];
    if sizes.iter().any(|one| !(one.is_finite() && *one >= 0.0)) {
        return Err(input("tokens and times are 0 or more"));
    }
    Ok(1000.0 * (call.uncached_tokens / prefill + cached + call.output_tokens / decode) + service.latency_ms)
}

/// What so many agents can do, all making calls like this one, one after another.
pub fn capacity(call: &Call, service: &Service, limits: &Limits, agents: f64) -> Result<Capacity, Error> {
    let agents = factor("how many agents", agents)?;
    let call_ms = call_ms(call, service)?;
    let cycle_ms = factor("what a call takes", call_ms + call.tools_ms + call.queue_ms)?;
    let each = 60_000.0 / cycle_ms;

    let counted = call.uncached_tokens + if limits.cached_counts { call.cached_tokens } else { 0.0 };
    let mut tightest: Option<(f64, Binds)> = None;
    for (limit, size, binds) in [
        (limits.rpm, 1.0, Binds::Rpm),
        (limits.itpm, counted, Binds::Itpm),
        (limits.otpm, call.output_tokens, Binds::Otpm),
    ] {
        let Some(limit) = limit else { continue };
        let calls = factor("a limit", limit)? / size;
        if calls.is_finite() && tightest.is_none_or(|(least, _)| calls < least) {
            tightest = Some((calls, binds));
        }
    }
    let wanted = agents * each;
    let (calls_per_minute, binds) = tightest.filter(|(least, _)| *least < wanted).unwrap_or((wanted, Binds::Agents));
    Ok(Capacity {
        call_ms,
        cycle_ms,
        calls_per_minute,
        output_tps: calls_per_minute * call.output_tokens / 60.0,
        binds,
        agents_at_limit: tightest.map(|(least, _)| least / each),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn the_examples_of_the_plan() {
        let whole = amdahl_with_inference(0.5, 0.2, 5.0).unwrap();
        assert!((whole.whole - 2.0).abs() < 1e-12);
        assert_eq!(whole.limit, 2.5);
        let local = amdahl(0.2, 10.0).unwrap();
        assert!((local.whole - 1.0 / 0.82).abs() < 1e-12);
        assert_eq!(local.limit, 1.25);
    }

    #[test]
    fn the_ends_make_sense() {
        assert_eq!(amdahl(0.0, 10.0).unwrap(), Speedup { whole: 1.0, limit: 1.0 });
        assert_eq!(amdahl(1.0, 10.0).unwrap(), Speedup { whole: 10.0, limit: f64::INFINITY });
        assert_eq!(amdahl_with_inference(1.0, 0.5, 9.0).unwrap(), Speedup { whole: 2.0, limit: 2.0 });
        for wrong in [amdahl(1.1, 2.0), amdahl(f64::NAN, 2.0), amdahl(0.5, 0.0), amdahl_with_inference(0.5, -0.1, 2.0)]
        {
            assert!(wrong.is_err());
        }
    }

    #[test]
    fn one_part_at_once_is_the_law_and_the_order_does_not_matter() {
        assert_eq!(amdahl_of(&[(0.2, 10.0)]).unwrap(), amdahl(0.2, 10.0).unwrap());
        assert_eq!(amdahl_of(&[]).unwrap(), Speedup { whole: 1.0, limit: 1.0 });
        let (one, other) = (amdahl_of(&[(0.5, 2.0), (0.25, 5.0)]), amdahl_of(&[(0.25, 5.0), (0.5, 2.0)]));
        assert_eq!(one, other);
        assert!(amdahl_of(&[(0.7, 2.0), (0.7, 2.0)]).is_err());
        assert!(amdahl_of(&[(0.7, 0.0)]).is_err());
    }

    const CALL: Call = Call {
        uncached_tokens: 2000.0,
        cached_tokens: 50_000.0,
        output_tokens: 500.0,
        tools_ms: 4000.0,
        queue_ms: 0.0,
    };
    const SERVICE: Service = Service { prefill_tps: 4000.0, cached_tps: None, decode_tps: 100.0, latency_ms: 500.0 };

    #[test]
    fn a_call_by_hand() {
        // 2000 / 4000 + 500 / 100 seconds, and half a second of latency.
        assert_eq!(call_ms(&CALL, &SERVICE), Ok(6000.0));
        assert_eq!(call_ms(&CALL, &Service { cached_tps: Some(100_000.0), ..SERVICE }), Ok(6500.0));
        assert!(call_ms(&CALL, &Service { decode_tps: 0.0, ..SERVICE }).is_err());
        assert!(call_ms(&Call { output_tokens: -1.0, ..CALL }, &SERVICE).is_err());
    }

    #[test]
    fn the_tightest_limit_binds() {
        let limits = Limits { rpm: Some(1000.0), itpm: Some(400_000.0), otpm: Some(80_000.0), cached_counts: false };
        // Each agent makes 6 calls in a minute. The limits let through 1000, 200 and 160.
        let few = capacity(&CALL, &SERVICE, &limits, 10.0).unwrap();
        assert_eq!((few.cycle_ms, few.calls_per_minute, few.binds), (10_000.0, 60.0, Binds::Agents));
        assert_eq!(few.output_tps, 500.0);
        let many = capacity(&CALL, &SERVICE, &limits, 64.0).unwrap();
        assert_eq!((many.calls_per_minute, many.binds), (160.0, Binds::Otpm));
        assert!((many.agents_at_limit.unwrap() - 160.0 / 6.0).abs() < 1e-9);
        // If what comes from the cache counts, the input is what binds: 400,000 / 52,000.
        let strict = capacity(&CALL, &SERVICE, &Limits { cached_counts: true, ..limits }, 64.0).unwrap();
        assert_eq!(strict.binds, Binds::Itpm);
        assert!((strict.calls_per_minute - 400.0 / 52.0).abs() < 1e-9);
        let free = capacity(&CALL, &SERVICE, &Limits::default(), 64.0).unwrap();
        assert_eq!((free.binds, free.agents_at_limit), (Binds::Agents, None));
    }

    proptest! {
        #[test]
        fn nobody_goes_over_the_limit(part in 0.0..0.999_f64, times in 1.0..1e6_f64) {
            let speedup = amdahl(part, times).unwrap();
            prop_assert!(speedup.whole >= 1.0 - 1e-12 && speedup.whole <= speedup.limit + 1e-9);
        }

        #[test]
        fn more_agents_never_do_less(agents in 1.0..500.0_f64, more in 1.0..10.0_f64, otpm in 1e3..1e6_f64) {
            let limits = Limits { otpm: Some(otpm), ..Limits::default() };
            let few = capacity(&CALL, &SERVICE, &limits, agents).unwrap();
            let many = capacity(&CALL, &SERVICE, &limits, agents * more).unwrap();
            prop_assert!(many.calls_per_minute >= few.calls_per_minute - 1e-9);
        }
    }
}
