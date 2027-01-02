//! Forwards requests to the identity provider, with path, query, headers and body as they came.
//! One answer gets a header: after the passkey of a new account, its page goes to sign in. And
//! the page of a set up link that lets nobody join is replaced by one of Dusk's own.

use std::time::Duration;

use axum::{
    body::Body,
    extract::{Request, State},
    response::{IntoResponse, Response},
};
use hyper::{
    header::{self, HeaderValue},
    http::uri::{Authority, Scheme},
    HeaderMap, Method, StatusCode, Uri, Version,
};
use hyper_util::{
    client::legacy::{connect::HttpConnector, Client},
    rt::{TokioExecutor, TokioTimer},
};

use crate::invitation_link::{self, Links};

#[derive(Clone)]
pub struct IdentityProvider {
    client: Client<HttpConnector, Body>,
    authority: Authority,
    links: Links,
}

impl IdentityProvider {
    pub fn new(authority: Authority, links: Links) -> Self {
        // Drop idle connections before the identity provider closes them.
        let client = Client::builder(TokioExecutor::new())
            .pool_timer(TokioTimer::new())
            .pool_idle_timeout(Duration::from_secs(2))
            .build_http();
        Self {
            client,
            authority,
            links,
        }
    }
}

pub async fn forward(State(provider): State<IdentityProvider>, mut request: Request) -> Response {
    let mut uri = request.uri().clone().into_parts();
    uri.scheme = Some(Scheme::HTTP);
    uri.authority = Some(provider.authority.clone());
    let Ok(uri) = Uri::from_parts(uri) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    *request.uri_mut() = uri;
    *request.version_mut() = Version::HTTP_11;
    remove_hop_by_hop(request.headers_mut());
    let set_up = registers_first_passkey(&request);
    let link = (request.method() == Method::GET)
        .then(|| invitation_link::account_of(request.uri().path()))
        .flatten()
        .map(str::to_string);

    match provider.client.request(request).await {
        Ok(response) => {
            if let Some(account) = link {
                if let Some(page) = provider.links.page(&account, response.status()).await {
                    return page;
                }
            }
            let (mut parts, body) = response.into_parts();
            remove_hop_by_hop(&mut parts.headers);
            // The set up page goes where this says. Left out, it goes to the account page of the
            // identity provider, from which nothing leads on to Dusk.
            if set_up && parts.status == StatusCode::CREATED {
                parts
                    .headers
                    .entry(header::LOCATION)
                    .or_insert(HeaderValue::from_static("/api/sign-in"));
            }
            Response::from_parts(parts, Body::new(body))
        }
        Err(error) => {
            tracing::error!("the identity provider did not answer: {error}");
            (
                StatusCode::BAD_GATEWAY,
                "The identity provider is not reachable.\n",
            )
                .into_response()
        }
    }
}

/// Whether this is the set up page of a new account finishing its passkey. That page has a link
/// instead of a session, and a token of its own for it.
fn registers_first_passkey(request: &Request) -> bool {
    let path = request.uri().path();
    request.method() == Method::POST
        && path.starts_with("/auth/v1/users/")
        && path.ends_with("/webauthn/register/finish")
        && request.headers().contains_key("x-pwd-csrf-token")
}

/// Removes the headers that belong to one connection and are not passed on (RFC 9110, 7.6.1).
fn remove_hop_by_hop(headers: &mut HeaderMap) {
    let named: Vec<String> = headers
        .get_all(header::CONNECTION)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .map(|name| name.trim().to_ascii_lowercase())
        .collect();
    for name in named {
        headers.remove(name.as_str());
    }
    for name in [
        "connection",
        "keep-alive",
        "proxy-authenticate",
        "proxy-authorization",
        "proxy-connection",
        "te",
        "trailer",
        "transfer-encoding",
        "upgrade",
    ] {
        headers.remove(name);
    }
}
