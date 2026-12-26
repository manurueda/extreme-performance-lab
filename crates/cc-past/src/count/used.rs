//! Requests added up, with what they cost.

use crate::answer::{Money, Tokens};
use crate::prices::Prices;
use crate::read::transcript::Request;
use std::collections::BTreeMap;
use std::sync::Arc;

/// What some requests used.
#[derive(Debug, Default)]
pub struct Used {
    pub requests: u64,
    pub tokens: Tokens,
    /// By model, because each one has its price. Some do not say theirs.
    models: BTreeMap<Option<Arc<str>>, Tokens>,
}

impl Used {
    /// What all of these used.
    pub fn of<'a>(requests: impl IntoIterator<Item = &'a Request>) -> Self {
        let mut used = Self::default();
        requests.into_iter().for_each(|request| used.add(request));
        used
    }

    /// Adds one more.
    pub fn add(&mut self, request: &Request) {
        self.requests += 1;
        self.tokens.add(&request.tokens);
        if let Some(tokens) = self.models.get_mut(&request.model) {
            tokens.add(&request.tokens);
        } else {
            self.models.insert(request.model.clone(), request.tokens);
        }
    }

    /// What they cost, and which part of it nobody knows.
    pub fn money(&self, prices: &Prices) -> Money {
        let mut money = Money::default();
        let mut whole = true;
        for (model, tokens) in &self.models {
            let cost = match model {
                Some(model) => prices.of(model, tokens),
                None => (tokens.total() == 0).then_some(0.0),
            };
            money.cost_known_usd += cost.unwrap_or(0.0);
            if cost.is_none() {
                whole = false;
                money.no_price.extend(model.as_deref().map(str::to_owned));
            }
        }
        money.cost_usd = whole.then_some(money.cost_known_usd);
        money
    }
}
