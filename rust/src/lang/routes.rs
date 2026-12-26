//! The `routes` capability (see caps.rs): the routes of an HTTP API a file
//! registers, and what each handler written in the registration does with
//! the request body (`http-api`, #202). The pack knows its frameworks'
//! shapes; the check judges the method, the path and the body.
use tree_sitter::Tree;

/// What a handler does with the request body.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Body {
    /// Not touched, or the handler is written elsewhere and nothing is known.
    Unread,
    /// Fields of it are read, or it is logged or echoed.
    Read,
    /// The whole of it is handed to other code.
    Passed,
}

/// One registration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Route {
    /// In capitals: `GET`, `POST`.
    pub method: String,
    /// As written, the framework's parameters in it (`/items/:id`).
    pub path: String,
    /// 0-based.
    pub row: usize,
    pub body: Body,
    /// The registration or the handler checks the body against a schema.
    pub checked: bool,
    /// The handler renders a page or redirects: a site's route, not an API's.
    pub page: bool,
}

/// What a file says of the API it is part of.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Served {
    /// In source order. Empty for a file that mocks someone else's API.
    pub routes: Vec<Route>,
    /// It loads a package that generates or serves an OpenAPI description.
    pub describes: bool,
    /// It loads a package that checks every request against a description.
    pub enforces: bool,
}

pub struct Routes {
    pub served: fn(&Tree, &str) -> Served,
}

/// The methods a route is registered under, as a framework names them. Not
/// `options`: a preflight's answer is the browser's protocol, not the API's design.
pub fn method_of(name: &str) -> Option<&'static str> {
    Some(match name {
        "get" => "GET",
        "post" => "POST",
        "put" => "PUT",
        "patch" => "PATCH",
        "delete" => "DELETE",
        "head" => "HEAD",
        _ => return None,
    })
}
