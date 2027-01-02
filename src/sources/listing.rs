use super::Invoice;
use crate::reason::{Code, Reason};
use chrono::NaiveDate;
use std::collections::{HashMap, HashSet};

#[derive(Debug)]
pub(super) enum Issue {
    Missing(NaiveDate),
    Conflict(NaiveDate),
}

#[derive(Default)]
pub struct Listing {
    pub(super) invoices: Vec<Invoice>,
    pub(super) issues: Vec<Issue>,
}

impl Listing {
    #[cfg(test)]
    pub(crate) fn fixture(invoices: Vec<Invoice>) -> Self {
        Self {
            invoices,
            issues: Vec::new(),
        }
    }

    pub fn into_parts(self) -> (Vec<Invoice>, Vec<Reason>) {
        let describe = |issue| match issue {
            Issue::Missing(date) => Reason::new(
                Code::DocumentMissing,
                format!("Invoice dated {date} has no usable document"),
            ),
            Issue::Conflict(date) => Reason::new(
                Code::DocumentConflict,
                format!("Conflicting document references for invoice dated {date}, skipping it"),
            ),
        };
        let issues = self.issues.into_iter().map(describe).collect();
        (self.invoices, issues)
    }
}

pub(super) struct Candidates<D> {
    since: Option<NaiveDate>,
    listing: Listing,
    documents: HashMap<String, D>,
    conflicts: HashSet<String>,
}

impl<D: PartialEq> Candidates<D> {
    pub fn new(since: Option<NaiveDate>) -> Self {
        Self {
            since,
            listing: Listing::default(),
            documents: HashMap::new(),
            conflicts: HashSet::new(),
        }
    }

    pub fn add(&mut self, date: NaiveDate, candidate: Option<(String, D)>) {
        if self.since.is_some_and(|start| date < start) {
            return;
        }
        let Some((number, document)) = candidate.filter(|(n, _)| !n.trim().is_empty()) else {
            self.listing.issues.push(Issue::Missing(date));
            return;
        };
        if let Some(previous) = self.documents.get(&number) {
            if previous != &document && self.conflicts.insert(number) {
                self.listing.issues.push(Issue::Conflict(date));
            }
            return;
        }
        self.documents.insert(number.clone(), document);
        self.listing.invoices.push(Invoice {
            external_id: number.clone(),
            invoice_number: number,
            issued_on: date,
        });
    }

    pub fn finish(mut self, lookup: &mut HashMap<String, D>) -> Listing {
        self.listing
            .invoices
            .retain(|i| !self.conflicts.contains(&i.external_id));
        for id in self.conflicts {
            self.documents.remove(&id);
        }
        *lookup = self.documents;
        self.listing
    }
}
