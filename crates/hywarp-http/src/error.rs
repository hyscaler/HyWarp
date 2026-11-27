// SPDX-License-Identifier: AGPL-3.0-or-later

//! RFC 7807 problem details, the only error shape the API answers with
//! (docs/API.md).

use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use hywarp_setup::FieldErrors;

/// An error answer. `detail` is shown to users, so it never carries
/// internal messages; those go to the log.
#[derive(Debug, PartialEq, Eq)]
pub struct ApiError {
    /// The HTTP status.
    pub status: StatusCode,
    /// A short, user-facing explanation.
    pub detail: String,
    /// Per-field messages for `422`.
    pub errors: Option<FieldErrors>,
    /// Seconds for `Retry-After`, for `429`.
    pub retry_after: Option<u64>,
}

impl ApiError {
    /// An error with `status` and `detail`.
    pub fn new(status: StatusCode, detail: impl Into<String>) -> ApiError {
        ApiError {
            status,
            detail: detail.into(),
            errors: None,
            retry_after: None,
        }
    }

    /// `401`: not signed in.
    pub fn unauthorized() -> ApiError {
        ApiError::new(StatusCode::UNAUTHORIZED, "Sign in to continue.")
    }

    /// `403`.
    pub fn forbidden(detail: &str) -> ApiError {
        ApiError::new(StatusCode::FORBIDDEN, detail)
    }

    /// `404`.
    pub fn not_found() -> ApiError {
        ApiError::new(StatusCode::NOT_FOUND, "Not found.")
    }

    /// `409`.
    pub fn conflict(detail: &str) -> ApiError {
        ApiError::new(StatusCode::CONFLICT, detail)
    }

    /// `422` with per-field messages.
    pub fn invalid(errors: FieldErrors) -> ApiError {
        ApiError {
            errors: Some(errors),
            ..ApiError::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "Some fields need attention.",
            )
        }
    }

    /// `422` for one field.
    pub fn field(field: &'static str, message: impl Into<String>) -> ApiError {
        ApiError::invalid(FieldErrors::from([(field, message.into())]))
    }

    /// `429`, retry after `seconds`.
    pub fn too_many(seconds: u64) -> ApiError {
        ApiError {
            retry_after: Some(seconds),
            ..ApiError::new(
                StatusCode::TOO_MANY_REQUESTS,
                "Too many attempts. Try again later.",
            )
        }
    }

    /// `500`, logging the internal reason.
    pub fn internal(reason: impl std::fmt::Display) -> ApiError {
        tracing::error!(%reason, "internal error");
        ApiError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Something went wrong on our side.",
        )
    }
}

impl From<hywarp_db::DbError> for ApiError {
    fn from(err: hywarp_db::DbError) -> ApiError {
        ApiError::internal(err)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let title = self.status.canonical_reason().unwrap_or("Error");
        let mut body = serde_json::json!({
            "type": "about:blank",
            "title": title,
            "status": self.status.as_u16(),
            "detail": self.detail,
        });
        if let (Some(errors), Some(object)) = (&self.errors, body.as_object_mut()) {
            object.insert("errors".into(), serde_json::json!(errors));
        }
        let mut response = (self.status, body.to_string()).into_response();
        let headers = response.headers_mut();
        headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/problem+json"),
        );
        if let Some(seconds) = self.retry_after {
            headers.insert(header::RETRY_AFTER, HeaderValue::from(seconds));
        }
        response
    }
}
