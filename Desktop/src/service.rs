use crate::model::*;
use anyhow::Result;
mod recording;
pub(crate) use recording::import;

pub(crate) use recording::import_note;
use reqwest::blocking::Client;
use std::time::Duration;

fn client() -> Result<Client> {
    Ok(Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(150))
        .build()?)
}
